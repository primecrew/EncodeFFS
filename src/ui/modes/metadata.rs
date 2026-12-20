//! "Edit metadata (no re-encode)": strip, edit or add container metadata of one or more files.
//! Every stream is copied, so nothing is re-encoded.

use std::path::{Path, PathBuf};

use eframe::egui::{self, RichText};
use serde::{Deserialize, Serialize};

use super::{restore, Ctx, Mode, Plan};
use crate::ui::common::*;
use crate::ui::intake::{self, FileList};
use ffenc::cmd::metadata::{self, MetadataMode, MetadataParams, COMMON};
use ffenc::ffmpeg::probe::{self, MediaInfo};
use ffenc::ffmpeg::runner::JobSpec;
use ffenc::settings::Settings;
use ffenc::util::{ext_lower, fmt_hms, is_video_accept, stem, ANY_VIDEO_EXTS};

/// One "Other / custom tags" row.
#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq)]
#[serde(default)]
struct TagRow {
    key: String,
    value: String,
    /// The tag was read from a file (so emptying it, or removing the row, removes the tag).
    from_file: bool,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct State {
    /// The files, in list order. One job per file.
    files: Vec<String>,
    out_dir: String,
    /// Output file name, used only when there is exactly one file.
    out_name: String,
    last_auto: String,
    #[serde(default = "sfx")]
    suffix: String,
    mode: MetadataModeSer,
    clear_track_titles: bool,
    remove_chapters: bool,
    clear_others: bool,
    /// The six common fields, in `COMMON` order.
    common: [String; 6],
    /// Common fields that were read from a file (emptying them removes the tag).
    common_from_file: [bool; 6],
    extra: Vec<TagRow>,
    /// Custom tags read from a file and then removed with ✖.
    removed_extra: Vec<String>,
    /// The file the fields were read from (empty = never read).
    loaded_from: String,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
#[serde(rename_all = "snake_case")]
enum MetadataModeSer {
    #[default]
    Strip,
    Edit,
}

impl From<MetadataModeSer> for MetadataMode {
    fn from(m: MetadataModeSer) -> Self {
        match m {
            MetadataModeSer::Strip => MetadataMode::Strip,
            MetadataModeSer::Edit => MetadataMode::Edit,
        }
    }
}

impl Default for State {
    fn default() -> Self {
        State {
            files: vec![],
            out_dir: String::new(),
            out_name: String::new(),
            last_auto: String::new(),
            suffix: sfx(),
            mode: MetadataModeSer::Strip,
            clear_track_titles: false,
            remove_chapters: false,
            clear_others: false,
            common: Default::default(),
            common_from_file: Default::default(),
            extra: vec![],
            removed_extra: vec![],
            loaded_from: String::new(),
        }
    }
}

#[derive(Default)]
pub struct MetadataModeUi {
    st: State,
    probes: crate::ui::common::ProbeMap<MediaInfo>,
}

fn sfx() -> String {
    "_meta".into()
}

fn is_video(p: &Path) -> bool {
    is_video_accept(p)
}

/// A grey note that wraps onto more lines when needed (plain `hint` inside a wrapping row stays on one line).
fn note(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.add(egui::Label::new(RichText::new(text.into()).small().weak()).wrap());
}

fn file_label(f: &str) -> String {
    Path::new(f).file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// Characters a file name can't hold (the suffix goes into one).
const BAD_NAME_CHARS: [char; 9] = ['/', '\\', ':', '*', '?', '"', '<', '>', '|'];

/// Case-insensitive path key (Windows file names ignore case).
fn key(p: &Path) -> String {
    p.to_string_lossy().to_lowercase()
}

/// Give an output a free name: if another output of this list already uses it, add _2, _3 …
fn free_name(want: PathBuf, taken: &[PathBuf]) -> (PathBuf, Option<String>) {
    let used = |p: &Path| taken.iter().any(|t| key(t) == key(p));
    if !used(&want) {
        return (want, None);
    }
    let dir = want.parent().map(Path::to_path_buf).unwrap_or_default();
    let base = stem(&want);
    let ext = want.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    for k in 2..1000 {
        let c = dir.join(format!("{base}_{k}{ext}"));
        if !used(&c) {
            let note = format!(
                "Another file in this list is also saved as {}, so this one is saved as {}.",
                want.file_name().unwrap_or_default().to_string_lossy(),
                c.file_name().unwrap_or_default().to_string_lossy()
            );
            return (c, Some(note));
        }
    }
    (want, None)
}

/// `<name><suffix>.<same extension as the input>`.
fn output_name_for(input: &Path, suffix: &str) -> String {
    let ext = input.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    format!("{}{}{}", stem(input), suffix, ext)
}

fn describe(i: &MediaInfo) -> String {
    let n = metadata::user_tags(&i.format_tags).len();
    let tags = match n {
        0 => "no metadata tags".to_string(),
        1 => "1 metadata tag".to_string(),
        n => format!("{n} metadata tags"),
    };
    let mut s = format!("{} · {tags}", i.any_duration().map(fmt_hms).unwrap_or_else(|| "?".into()));
    if let Some(t) = i.format_tag("title") {
        s.push_str(&format!(" · Title: {t}"));
    }
    s
}

/// The spelling a file uses for a tag (Matroska: TITLE), or `fallback`.
fn spelling(info: &MediaInfo, want: &str, fallback: &str) -> String {
    info.format_tags.keys().find(|k| k.eq_ignore_ascii_case(want)).cloned().unwrap_or_else(|| fallback.to_string())
}

impl State {
    fn regen_name(&mut self) {
        if self.files.len() == 1 {
            let p = PathBuf::from(self.files[0].trim());
            auto_name(&mut self.out_name, &mut self.last_auto, output_name_for(&p, &self.suffix));
        }
    }

    /// Fill the fields from a file's container tags.
    fn load_tags(&mut self, from: &str, info: &MediaInfo) {
        self.common = Default::default();
        self.common_from_file = Default::default();
        self.extra.clear();
        self.removed_extra.clear();
        let dk = metadata::date_key(&info.format_tags);
        for (k, v) in metadata::user_tags(&info.format_tags) {
            match metadata::common_field(&k) {
                Some(field) => {
                    let idx = COMMON.iter().position(|(c, _)| *c == field).unwrap_or(0);
                    // Year / Date: prefer the key this file uses
                    if field == "date" && !k.eq_ignore_ascii_case(dk) && self.common_from_file[idx] {
                        continue;
                    }
                    self.common[idx] = v;
                    self.common_from_file[idx] = true;
                }
                None => self.extra.push(TagRow { key: k, value: v, from_file: true }),
            }
        }
        self.loaded_from = from.to_string();
    }

    fn clear_fields(&mut self) {
        for i in 0..6 {
            self.common[i].clear();
        }
        for r in &self.extra {
            if r.from_file && !self.removed_extra.iter().any(|k| k.eq_ignore_ascii_case(&r.key)) {
                self.removed_extra.push(r.key.clone());
            }
        }
        self.extra.clear();
    }

    /// The tag changes for one file: (set, remove).
    fn changes_for(&self, info: &MediaInfo) -> (Vec<(String, String)>, Vec<String>) {
        let mut set = vec![];
        let mut remove = vec![];
        let dk = metadata::date_key(&info.format_tags);
        for (i, (field, _)) in COMMON.iter().enumerate() {
            let want = if *field == "date" { dk } else { field };
            let value = self.common[i].trim();
            let k = spelling(info, want, want);
            if !value.is_empty() {
                set.push((k, value.to_string()));
            } else if self.common_from_file[i] && !self.clear_others {
                remove.push(k);
                // a Matroska file may carry both DATE and YEAR
                if *field == "date" {
                    for other in ["date", "year"] {
                        if info.format_tags.keys().any(|t| t.eq_ignore_ascii_case(other)) && !remove.iter().any(|r| r.eq_ignore_ascii_case(other)) {
                            remove.push(spelling(info, other, other));
                        }
                    }
                }
            }
        }
        for r in &self.extra {
            let k = r.key.trim();
            if k.is_empty() {
                continue;
            }
            let k = spelling(info, k, k);
            if r.value.trim().is_empty() {
                if r.from_file && !self.clear_others {
                    remove.push(k);
                }
            } else {
                set.push((k, r.value.clone()));
            }
        }
        if !self.clear_others {
            for k in &self.removed_extra {
                if !set.iter().any(|(s, _)| s.eq_ignore_ascii_case(k)) {
                    remove.push(spelling(info, k, k));
                }
            }
        }
        (set, remove)
    }
}

impl MetadataModeUi {
    fn poll(&mut self, cx: &Ctx) {
        self.probes.poll(cx, &self.st.files, probe::probe);
    }

    fn probed(&self, f: &str) -> Option<&Result<MediaInfo, String>> {
        self.probes.done(f)
    }

    /// One file: read its tags into the fields when it is new (and the fields were not edited
    /// for another file by hand… simply: whenever the single file differs from the loaded one).
    fn auto_load(&mut self) {
        if self.st.files.len() != 1 || self.st.mode != MetadataModeSer::Edit {
            return;
        }
        let f = self.st.files[0].clone();
        if self.st.loaded_from == f {
            return;
        }
        if let Some(Ok(i)) = self.probed(&f) {
            let i = i.clone();
            self.st.load_tags(&f, &i);
        }
    }

    fn params(&self, input: &Path, output: &Path, info: &MediaInfo) -> MetadataParams {
        let mut pr = MetadataParams {
            input: input.to_path_buf(),
            output: output.to_path_buf(),
            mode: self.st.mode.into(),
            clear_track_titles: self.st.clear_track_titles,
            remove_chapters: self.st.remove_chapters,
            clear_others: self.st.clear_others,
            source_tags: info.format_tags.clone(),
            ..Default::default()
        };
        if pr.mode == MetadataMode::Edit {
            let (set, remove) = self.st.changes_for(info);
            pr.set = set;
            pr.remove = remove;
        }
        pr
    }

    fn job(&self, input: &Path, info: &MediaInfo, output: PathBuf) -> Result<JobSpec, String> {
        let cmd = metadata::build(&self.params(input, &output, info))?;
        let out_name = output.file_name().unwrap_or_default().to_string_lossy().into_owned();
        Ok(JobSpec::new(format!("Edit metadata -> {out_name}"), cmd, output.clone(), log_path_for(&output), info.any_duration()))
    }
}

impl Mode for MetadataModeUi {
    fn key(&self) -> &'static str {
        "metadata"
    }
    fn title(&self) -> &'static str {
        "Edit metadata (no re-encode)"
    }
    fn description(&self) -> &'static str {
        "Strip, edit, or add file metadata (Title, Description, Year, custom tags) without re-encoding."
    }
    fn needs_encoders(&self) -> bool {
        false
    }
    fn run_fields(&self) -> &'static [&'static str] {
        &["files", "out_name", "last_auto", "loaded_from"]
    }
    fn ui(&mut self, ui: &mut egui::Ui, cx: &Ctx) {
        self.poll(cx);
        self.auto_load();
        let list = FileList::new("metadatafiles", "Files to edit", "Video files", ANY_VIDEO_EXTS, is_video)
            .empty(
                "Drop one or more videos or a folder here, or use Add files…",
                "Any mix of MP4, MKV, MOV and other videos. Each file is saved as a new copy with the same picture and sound.",
            )
            .start_dir(&cx.settings.input_folder)
            .compact();
        let probes = &self.probes;
        let changed = list.show(ui, &mut self.st.files, |ui, f| {
            match probes.done(f) {
                Some(Ok(i)) => {
                    ui.label(RichText::new(i.any_duration().map(fmt_hms).unwrap_or_else(|| "?:??".into())).monospace().color(crate::ui::theme::c().ok));
                }
                Some(Err(e)) => {
                    ui.label(RichText::new("error").color(crate::ui::theme::c().err)).on_hover_text(e);
                }
                _ => {
                    ui.spinner();
                }
            }
            intake::file_name(ui, f);
            match probes.done(f) {
                Some(Ok(i)) => hint(ui, describe(i)),
                Some(Err(e)) => hint(ui, e.clone()),
                _ => {}
            }
        });
        if changed {
            self.st.regen_name();
        }
        self.auto_load();
        let single = self.st.files.len() == 1;
        let many = self.st.files.len() > 1;
        if many {
            ui.label(format!("{} files. Each one is saved as its own new file (name{} plus the same file type).", self.st.files.len(), self.st.suffix));
        }

        section(ui, "Output");
        let st = &mut self.st;
        egui::Grid::new("md_out").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            if single {
                if output_rows_sfx(ui, "md_out_dir", &mut st.out_dir, &mut st.out_name, &mut st.suffix, &cx.settings.output_folder, &cx.settings.recent_folders) {
                    let p = PathBuf::from(st.files[0].trim());
                    auto_name(&mut st.out_name, &mut st.last_auto, output_name_for(&p, &st.suffix));
                }
            } else {
                batch_output_folder_row(ui, "md_out_dir", &mut st.out_dir, &cx.settings.output_folder, &cx.settings.recent_folders);
                batch_suffix_row(ui, &mut st.suffix, Some("Added to each file's name, for example _meta."), Some("added to each file's name"));
            }
        });
        note(ui, "The new file keeps the same file type as the original. The original is never changed.");

        section(ui, "Metadata");
        ui.horizontal_wrapped(|ui| {
            ui.radio_value(&mut st.mode, MetadataModeSer::Strip, "Strip all metadata")
                .on_hover_text("Remove the file's Title, Description, Comment and other file tags.");
            ui.radio_value(&mut st.mode, MetadataModeSer::Edit, "Edit / add metadata")
                .on_hover_text("Change or add tags such as Title, Description, Year or your own tags.");
        });
        match st.mode {
            MetadataModeSer::Strip => {
                note(ui, "Removes the file's Title, Description, Comment, Year and any other file tags.");
                note(ui, "The picture, sound, subtitles, track languages and chapters are kept, and nothing is re-encoded.");
                ui.checkbox(&mut st.clear_track_titles, "Also clear track titles")
                    .on_hover_text("Also removes the names of the video, audio and subtitle tracks. Their languages are kept.");
                ui.checkbox(&mut st.remove_chapters, "Also remove chapters");
            }
            MetadataModeSer::Edit => {
                let first = self.st.files.first().cloned();
                let first_info = first.as_ref().and_then(|f| self.probed(f)).and_then(|r| r.as_ref().ok()).cloned();
                let loaded = self.st.loaded_from.clone();
                ui.horizontal_wrapped(|ui| {
                    if many {
                        let can = first_info.is_some();
                        if ui.add_enabled(can, egui::Button::new("Load tags from first file")).clicked() {
                            if let (Some(f), Some(i)) = (&first, &first_info) {
                                self.st.load_tags(f, i);
                            }
                        }
                    }
                    if ui.button("Clear all fields").clicked() {
                        self.st.clear_fields();
                    }
                });
                if many {
                    note(ui, "These tag values are written to every file in the list.");
                }
                if !loaded.is_empty() && self.st.files.iter().any(|f| *f == loaded) {
                    note(ui, format!("Showing the tags of {}.", file_label(&loaded)));
                }
                let st = &mut self.st;
                egui::Grid::new("md_fields").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    for (i, (_, label)) in COMMON.iter().enumerate() {
                        row_label(ui, *label);
                        ui.add(egui::TextEdit::singleline(&mut st.common[i]).desired_width(f32::INFINITY));
                        ui.end_row();
                    }
                });
                ui.add_space(4.0);
                ui.label(RichText::new("Other / custom tags").strong());
                let mut remove_row: Option<usize> = None;
                egui::Grid::new("md_extra").num_columns(3).spacing([8.0, 4.0]).show(ui, |ui| {
                    for (i, r) in st.extra.iter_mut().enumerate() {
                        if r.from_file {
                            ui.label(&r.key);
                        } else {
                            ui.add(egui::TextEdit::singleline(&mut r.key).desired_width(160.0).hint_text("Tag name"));
                        }
                        ui.add(egui::TextEdit::singleline(&mut r.value).desired_width(320.0));
                        if ui.small_button("✖").on_hover_text("Remove this tag").clicked() {
                            remove_row = Some(i);
                        }
                        ui.end_row();
                    }
                });
                if let Some(i) = remove_row {
                    let r = st.extra.remove(i);
                    if r.from_file {
                        st.removed_extra.push(r.key);
                    }
                }
                if st.extra.is_empty() {
                    note(ui, "No other tags.");
                }
                if ui.button("+ Add tag").clicked() {
                    st.extra.push(TagRow::default());
                }
                if !st.removed_extra.is_empty() {
                    note(ui, format!("Removed: {}", st.removed_extra.join(", ")));
                }
                ui.add_space(4.0);
                ui.checkbox(&mut st.clear_others, "Clear all other existing tags first")
                    .on_hover_text("Start with no file tags, then write only the fields filled in above. Track languages and titles are kept.");
                ui.checkbox(&mut st.remove_chapters, "Also remove chapters");
                note(ui, "Leave a field empty to remove that tag (when it was read from the file). Empty fields that were never in the file change nothing.");
                let mp4_custom = st.extra.iter().any(|r| !r.key.trim().is_empty() && !r.value.trim().is_empty())
                    && self.st.files.iter().any(|f| metadata::is_mp4_family(&ext_lower(Path::new(f))));
                if mp4_custom {
                    note(ui, "MP4 and MOV files store custom tags in their own way; some players and media libraries only show the standard tags.");
                }
            }
        }
    }

    fn build(&mut self, cx: &Ctx) -> Result<Plan, String> {
        let _ = cx;
        let st = &self.st;
        if st.files.is_empty() {
            return Err("Add at least one file to edit.".into());
        }
        if st.mode == MetadataModeSer::Edit {
            for r in &st.extra {
                if r.key.trim().is_empty() && !r.value.trim().is_empty() {
                    return Err("A custom tag has a value but no name.".into());
                }
                if r.key.contains('=') {
                    return Err(format!("A tag name can't contain “=”: {}", r.key));
                }
            }
        }
        if st.files.len() == 1 {
            let f = &st.files[0];
            let input = check_video_input(f, "input file")?;
            let info = match self.probed(f) {
                Some(Ok(i)) => i.clone(),
                Some(Err(e)) => return Err(format!("Input file: {e}")),
                None if self.probes.contains(f) => return Err("Input file: still reading, try again in a moment".into()),
                None => return Err("Input file: choose an existing file".into()),
            };
            let out_dir = output_dir_or_source(&st.out_dir, f);
            let mut name = st.out_name.trim().to_string();
            if name.is_empty() {
                name = output_name_for(&input, &st.suffix);
            }
            let in_ext = input.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
            if !ext_lower(Path::new(&name)).eq_ignore_ascii_case(&in_ext) {
                // keep the same file type as the input
                name = format!("{}{}", stem(Path::new(&name)), if in_ext.is_empty() { String::new() } else { format!(".{in_ext}") });
            }
            let output = check_output(&out_dir, &name)?;
            if same_file(&input, &output) {
                return Err("The output file must be different from the input file. Change the output name or the name suffix.".into());
            }
            let job = self.job(&input, &info, output)?;
            return Ok(Plan { jobs: vec![job], ..Default::default() });
        }
        if let Some(c) = st.suffix.chars().find(|c| BAD_NAME_CHARS.contains(c)) {
            return Err(format!("The name suffix can't contain “{c}”."));
        }
        let mut infos: Vec<(PathBuf, Result<MediaInfo, String>)> = vec![];
        for f in &st.files {
            let input = check_video_input(f, "input file")?;
            match self.probed(f) {
                Some(r) => infos.push((input, r.clone())),
                None => return Err(format!("{}: still reading, try again in a moment", file_label(f))),
            }
        }
        let mut jobs = vec![];
        let mut notes = vec![];
        let mut taken: Vec<PathBuf> = vec![];
        for (input, info) in &infos {
            let info = match info {
                Ok(i) => i,
                Err(e) => {
                    notes.push(format!("Skipped {}: {e}", file_label(&input.to_string_lossy())));
                    continue;
                }
            };
            let out_dir = output_dir_or_source(&st.out_dir, &input.to_string_lossy());
            let want = PathBuf::from(&out_dir).join(output_name_for(input, &st.suffix));
            let (output, dup) = free_name(want, &taken);
            if same_file(input, &output) {
                notes.push(format!("Skipped {}: the output would overwrite the input (use a name suffix)", file_label(&input.to_string_lossy())));
                continue;
            }
            let mut job = self.job(input, info, output.clone())?;
            if let Some(n) = dup {
                job.warnings.push(n);
            }
            taken.push(output);
            jobs.push(job);
        }
        if jobs.is_empty() {
            return Err(format!("Nothing to do.\n{}", notes.join("\n")));
        }
        let skipped = notes.len();
        let n = jobs.len();
        Ok(Plan { jobs, group: (n > 1 || skipped > 0).then(|| ("Edit metadata".into(), false, skipped)), notes, ..Default::default() })
    }

    fn on_drop(&mut self, paths: &[PathBuf], _cx: &Ctx) {
        if intake::add_dropped(&mut self.st.files, paths, is_video) {
            self.st.regen_name();
        }
    }
    fn save(&self) -> serde_json::Value {
        serde_json::to_value(&self.st).unwrap_or_default()
    }
    fn load(&mut self, v: &serde_json::Value, _s: &Settings) {
        self.st = restore(v, State { suffix: sfx(), ..Default::default() });
        if self.st.suffix.is_empty() && v.get("suffix").is_none() {
            self.st.suffix = sfx();
        }
        self.probes.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx<'a>(settings: &'a Settings, egui_ctx: &'a egui::Context, ffprobe: Option<&'a Path>) -> Ctx<'a> {
        Ctx { settings, ffprobe, egui: egui_ctx, has_xfade: None, encoders: None, ff: None, managed_encoders: None, switch_to_managed: None, get_managed: None }
    }

    fn chapters() -> PathBuf {
        let p = std::env::temp_dir().join("ffenc_md_chapters.ffmeta");
        std::fs::write(&p, ";FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=1000\ntitle=Intro\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=1000\nEND=2000\ntitle=Part two\n").unwrap();
        p
    }

    /// A short tagged video: title, description, comment, two audio tracks (eng, spa), chapters.
    fn make(dir: &Path, name: &str) -> PathBuf {
        let p = dir.join(name);
        let ch = chapters();
        let st = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=64x48:rate=10", "-f", "lavfi", "-i", "sine=frequency=440", "-f", "lavfi", "-i", "sine=frequency=880", "-i"])
            .arg(&ch)
            .args([
                "-t", "2", "-map", "0", "-map", "1", "-map", "2", "-map_chapters", "3", "-c:v", "mpeg4", "-c:a", "aac",
                "-metadata", "title=Junk Title", "-metadata", "description=Junk description", "-metadata", "comment=Junk comment",
                "-metadata", "synopsis=Some synopsis", "-metadata:s:a:0", "language=eng", "-metadata:s:a:0", "title=English", "-metadata:s:a:1", "language=spa",
            ])
            .arg(&p)
            .status()
            .unwrap();
        assert!(st.success(), "make {name}");
        p
    }

    fn run(job: &JobSpec) {
        let out = std::process::Command::new("ffmpeg").args(&job.args).output().unwrap();
        assert!(out.status.success(), "ffmpeg failed: {}\n{}", job.args.join(" "), String::from_utf8_lossy(&out.stderr));
    }

    fn info(p: &Path) -> MediaInfo {
        probe::probe(Path::new("ffprobe"), p).unwrap()
    }

    fn lang(i: &MediaInfo, audio_idx: usize) -> Option<String> {
        i.audio_at(audio_idx).and_then(|a| a.language.clone())
    }

    fn stream_md5(p: &Path) -> String {
        let out = std::process::Command::new("ffmpeg").args(["-v", "error", "-i"]).arg(p).args(["-map", "0:v", "-map", "0:a", "-c", "copy", "-f", "md5", "-"]).output().unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn load_probes(m: &mut MetadataModeUi) {
        for f in m.st.files.clone() {
            let r = probe::probe(Path::new("ffprobe"), Path::new(&f));
            m.probes.insert_done(PathBuf::from(&f), r);
        }
    }

    fn have_ffmpeg() -> bool {
        std::process::Command::new("ffmpeg").arg("-version").output().is_ok()
    }

    #[test]
    fn strip_round_trip_mkv_and_mp4_keeps_languages_and_chapters() {
        if !have_ffmpeg() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("ffenc_md_strip_{}", ffenc::util::unique_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (egui_ctx, settings) = (egui::Context::default(), Settings::default());
        let fp = PathBuf::from("ffprobe");
        let cx = ctx(&settings, &egui_ctx, Some(&fp));
        for ext in ["mkv", "mp4"] {
            let src = make(&dir, &format!("holiday.{ext}"));
            let before = info(&src);
            assert!(before.format_tag("title").is_some() && before.format_tag("description").is_some(), "{ext}: {:?}", before.format_tags);
            assert_eq!(lang(&before, 0).as_deref(), Some("eng"));
            assert_eq!(before.chapters.len(), 2);

            let mut m = MetadataModeUi::default();
            m.on_drop(std::slice::from_ref(&src), &cx);
            load_probes(&mut m);
            assert_eq!(m.st.out_name, format!("holiday_meta.{ext}"));
            let plan = m.build(&cx).unwrap();
            assert_eq!(plan.jobs.len(), 1);
            run(&plan.jobs[0]);
            let out = dir.join(format!("holiday_meta.{ext}"));
            let after = info(&out);
            for t in ["title", "description", "comment", "synopsis"] {
                assert!(after.format_tag(t).is_none(), "{ext}: {t} still there: {:?}", after.format_tags);
            }
            assert_eq!(lang(&after, 0).as_deref(), Some("eng"), "{ext}: track language kept");
            assert_eq!(lang(&after, 1).as_deref(), Some("spa"), "{ext}: track language kept");
            assert_eq!(after.chapters.len(), 2, "{ext}: chapters kept");
            assert_eq!(stream_md5(&src), stream_md5(&out), "{ext}: streams copied, not re-encoded");
            if ext == "mkv" {
                assert_eq!(after.audio_at(0).and_then(|a| a.title.clone()).as_deref(), Some("English"), "track titles kept by default");
            }

            // also clear track titles + remove chapters
            m.st.clear_track_titles = true;
            m.st.remove_chapters = true;
            m.st.out_name = format!("holiday_bare.{ext}");
            let plan = m.build(&cx).unwrap();
            run(&plan.jobs[0]);
            let bare = info(&dir.join(format!("holiday_bare.{ext}")));
            assert!(bare.chapters.is_empty(), "{ext}: chapters removed");
            assert_eq!(lang(&bare, 0).as_deref(), Some("eng"), "{ext}: language kept when titles cleared");
            assert!(bare.streams.iter().all(|s| s.title.is_none()), "{ext}: track titles cleared");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mov_and_m4v_with_chapters_round_trip() {
        if !have_ffmpeg() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("ffenc_md_mov_{}", ffenc::util::unique_id()));
        std::fs::create_dir_all(&dir).unwrap();
        make(&dir, "clip.mkv");
        let (egui_ctx, settings) = (egui::Context::default(), Settings::default());
        let fp = PathBuf::from("ffprobe");
        let cx = ctx(&settings, &egui_ctx, Some(&fp));
        for ext in ["mov", "m4v"] {
            let src = dir.join(format!("clip.{ext}"));
            let mkv = dir.join("clip.mkv");
            let ok = std::process::Command::new("ffmpeg").args(["-v", "error", "-y", "-i"]).arg(&mkv).args(["-map", "0", "-map_chapters", "0", "-c", "copy"]).arg(&src).status().unwrap();
            assert!(ok.success());
            let mut m = MetadataModeUi::default();
            m.on_drop(std::slice::from_ref(&src), &cx);
            load_probes(&mut m);
            let plan = m.build(&cx).unwrap();
            run(&plan.jobs[0]);
            let after = info(&dir.join(format!("clip_meta.{ext}")));
            assert!(after.format_tag("title").is_none(), "{ext}: {:?}", after.format_tags);
            assert_eq!(after.chapters.len(), 2, "{ext}: chapters kept");
            assert_eq!(lang(&after, 0).as_deref(), Some("eng"), "{ext}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn edit_updates_title_removes_description_adds_custom_tag() {
        if !have_ffmpeg() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("ffenc_md_edit_{}", ffenc::util::unique_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (egui_ctx, settings) = (egui::Context::default(), Settings::default());
        let fp = PathBuf::from("ffprobe");
        let cx = ctx(&settings, &egui_ctx, Some(&fp));
        for ext in ["mkv", "mp4"] {
            let src = make(&dir, &format!("trip.{ext}"));
            let mut m = MetadataModeUi::default();
            m.on_drop(std::slice::from_ref(&src), &cx);
            load_probes(&mut m);
            m.st.mode = MetadataModeSer::Edit;
            m.auto_load();
            assert_eq!(m.st.common[0], "Junk Title", "{ext}: fields read from the file");
            assert_eq!(m.st.common[1], "Junk description");
            assert!(m.st.extra.iter().any(|r| r.key.eq_ignore_ascii_case("synopsis")), "{ext}: {:?}", m.st.extra);
            m.st.common[0] = "Holiday trip".into();
            m.st.common[1].clear();
            m.st.extra.push(TagRow { key: "mycustom".into(), value: "Hello".into(), from_file: false });
            let plan = m.build(&cx).unwrap();
            run(&plan.jobs[0]);
            let out = dir.join(format!("trip_meta.{ext}"));
            let after = info(&out);
            assert_eq!(after.format_tag("title"), Some("Holiday trip"), "{ext}");
            assert!(after.format_tag("description").is_none(), "{ext}: cleared description removed: {:?}", after.format_tags);
            assert_eq!(after.format_tag("comment"), Some("Junk comment"), "{ext}: untouched tag kept");
            assert_eq!(after.format_tag("mycustom"), Some("Hello"), "{ext}: custom tag added: {:?}", after.format_tags);
            assert_eq!(lang(&after, 0).as_deref(), Some("eng"));
            assert_eq!(after.chapters.len(), 2);
            assert_eq!(stream_md5(&src), stream_md5(&out), "{ext}: not re-encoded");

            // remove the synopsis row with ✖, and clear all other tags first
            let mut m2 = MetadataModeUi::default();
            m2.on_drop(std::slice::from_ref(&src), &cx);
            load_probes(&mut m2);
            m2.st.mode = MetadataModeSer::Edit;
            m2.auto_load();
            let syn = m2.st.extra.iter().position(|r| r.key.eq_ignore_ascii_case("synopsis")).unwrap();
            let r = m2.st.extra.remove(syn);
            m2.st.removed_extra.push(r.key);
            m2.st.out_name = format!("trip_nosyn.{ext}");
            run(&m2.build(&cx).unwrap().jobs[0]);
            let a2 = info(&dir.join(format!("trip_nosyn.{ext}")));
            assert!(a2.format_tag("synopsis").is_none(), "{ext}: {:?}", a2.format_tags);
            assert_eq!(a2.format_tag("title"), Some("Junk Title"));

            let mut m3 = MetadataModeUi::default();
            m3.on_drop(std::slice::from_ref(&src), &cx);
            load_probes(&mut m3);
            m3.st.mode = MetadataModeSer::Edit;
            m3.st.clear_others = true;
            m3.st.common[0] = "Only title".into();
            m3.st.out_name = format!("trip_only.{ext}");
            run(&m3.build(&cx).unwrap().jobs[0]);
            let a3 = info(&dir.join(format!("trip_only.{ext}")));
            let tags3 = metadata::user_tags(&a3.format_tags);
            assert_eq!(tags3.len(), 1, "{ext}: {:?}", a3.format_tags);
            assert!(tags3[0].0.eq_ignore_ascii_case("title") && tags3[0].1 == "Only title", "{ext}: {tags3:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn batch_drop_dedupe_and_name_clash_gets_2() {
        if !have_ffmpeg() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("ffenc_md_batch_{}", ffenc::util::unique_id()));
        std::fs::create_dir_all(dir.join("b")).unwrap();
        std::fs::create_dir_all(dir.join("more")).unwrap();
        let a = make(&dir, "a.mkv");
        let b = make(&dir, "b.mp4");
        let same = make(&dir.join("b"), "a.mkv");
        std::fs::write(dir.join("more").join("notes.txt"), b"x").unwrap();
        let c = make(&dir.join("more"), "c.mov");
        let (egui_ctx, settings) = (egui::Context::default(), Settings::default());
        let fp = PathBuf::from("ffprobe");
        let cx = ctx(&settings, &egui_ctx, Some(&fp));
        let mut m = MetadataModeUi::default();
        m.on_drop(&[b.clone(), a.clone()], &cx);
        m.on_drop(&ffenc::util::expand_dropped(&[dir.join("more")]), &cx);
        m.on_drop(std::slice::from_ref(&same), &cx);
        m.on_drop(&[b.clone(), a.clone()], &cx);
        let names: Vec<String> = m.st.files.iter().map(|f| file_label(f)).collect();
        // like the other video lists, a file with an unknown extension (notes.txt) is accepted too
        assert_eq!(names, ["a.mkv", "b.mp4", "c.mov", "notes.txt", "a.mkv"]);
        m.st.out_dir = dir.to_string_lossy().into_owned();
        load_probes(&mut m);
        let plan = m.build(&cx).unwrap();
        let outs: Vec<String> = plan.jobs.iter().map(|j| j.output.as_ref().unwrap().file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(outs, ["a_meta.mkv", "b_meta.mp4", "c_meta.mov", "a_meta_2.mkv"]);
        assert!(plan.notes.iter().any(|n| n.starts_with("Skipped notes.txt")), "{:?}", plan.notes);
        assert!(plan.jobs[3].warnings.iter().any(|w| w.contains("a_meta_2.mkv")));
        assert!(plan.group.is_some());
        for j in &plan.jobs {
            run(j);
            let o = info(j.output.as_ref().unwrap());
            assert!(o.format_tag("title").is_none());
        }
        // batch edit: the same values go to every file
        m.st.mode = MetadataModeSer::Edit;
        m.st.common[0] = "Batch title".into();
        let plan = m.build(&cx).unwrap();
        for j in &plan.jobs {
            let _ = std::fs::remove_file(j.output.as_ref().unwrap());
            run(j);
            assert_eq!(info(j.output.as_ref().unwrap()).format_tag("title"), Some("Batch title"));
        }
        let _ = c;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saved_state_round_trips_and_defaults_to_strip() {
        let mut m = MetadataModeUi::default();
        m.load(&serde_json::Value::Null, &Settings::default());
        assert_eq!(m.st.suffix, "_meta");
        assert_eq!(m.st.mode, MetadataModeSer::Strip);
        m.st.mode = MetadataModeSer::Edit;
        m.st.common[0] = "T".into();
        let v = m.save();
        let mut m2 = MetadataModeUi::default();
        m2.load(&v, &Settings::default());
        assert_eq!(m2.st.mode, MetadataModeSer::Edit);
        assert_eq!(m2.st.common[0], "T");
        assert!(m2.st.files.is_empty());
    }
}

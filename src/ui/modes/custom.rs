//! "Custom" preset type: compose a pipeline from video / audio / subtitle actions.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui::{self, RichText};
use serde::{Deserialize, Serialize};

use super::{default_audio, default_video, restore, Ctx, Mode, Plan};
use crate::ui::intake::{self, FileList, Slot};
use crate::ui::common::*;
use ffenc::cmd::chapters::ChapterMode;
use crate::ui::chapter_creator::{ChapterCreator, Source, Spec};
use crate::ui::option_tips;
use ffenc::cmd::custom::{self, AudioAction, CustomOptions, SubAction, VideoAction, CONTAINERS};
use ffenc::ffmpeg::probe::{self, MediaInfo};
use ffenc::ffmpeg::runner::JobSpec;
use ffenc::settings::Settings;
use ffenc::util::{find_companion, has_ext, stem, ANY_AUDIO_EXTS, ANY_VIDEO_EXTS, SUB_EXTS};

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
struct State {
    /// The files, in list order (1.5.6). One file works as the old "Single file"; two or more
    /// work as the old "Every video in a folder". One job per file.
    files: Vec<String>,
    /// Older saves (before 1.5.6) had one "input" field: a file, or a folder when `batch` was on.
    /// It is moved into `files` on load. Still written (the first file of the list) so the
    /// saved form keeps an "input" path like the other presets.
    input: String,
    out_dir: String,
    out_name: String,
    last_auto: String,
    /// Replace / add-track audio file – per run (batch: matched by name).
    audio_file: String,
    /// Subtitle file to import – per run (batch: matched by name).
    sub_file: String,
    #[serde(flatten)]
    o: CustomOptions,
}

pub const RUN_FIELDS: &[&str] = &["files", "input", "out_name", "last_auto", "audio_file", "sub_file"];

enum Probe {
    Busy(Bg<Result<MediaInfo, String>>),
    Done(Result<MediaInfo, String>),
}

#[derive(Default)]
pub struct CustomMode {
    st: State,
    probes: HashMap<PathBuf, Probe>,
    creator: ChapterCreator,
    pic: crate::ui::picture::PictureRt,
    /// A folder from an old "Every video in a folder" save that could not be read when it was loaded.
    folder_note: Option<String>,
}

fn input_exts() -> Vec<&'static str> {
    ANY_VIDEO_EXTS.iter().chain(ANY_AUDIO_EXTS.iter()).copied().collect()
}

/// A file the input slot takes: audio or video (any file that looks like a video counts).
fn is_input_file(p: &Path) -> bool {
    has_ext(p, &input_exts()) || ffenc::util::is_video_accept(p)
}

/// The videos directly inside a folder, in natural name order (as the old "Scan folder" listed them).
fn list_videos(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("Cannot read {}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file() && has_ext(p, ANY_VIDEO_EXTS))
        .collect();
    ffenc::util::natural_sort_paths(&mut v);
    Ok(v)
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

/// Move an old "input" (one file, or a folder for the old folder batch) into the list.
fn migrate_old_input(st: &mut State) -> Option<String> {
    let old = std::mem::take(&mut st.input);
    let old_t = old.trim();
    if !st.files.is_empty() || old_t.is_empty() {
        return None;
    }
    let p = Path::new(old_t);
    if st.o.batch || p.is_dir() {
        match list_videos(p) {
            Ok(v) => {
                st.files = v.iter().map(|f| s(f)).collect();
                None
            }
            Err(e) => Some(format!("The folder saved earlier could not be read, so the list starts empty. {e}")),
        }
    } else {
        st.files.push(old_t.to_string());
        None
    }
}

impl State {
    fn regen_name(&mut self) {
        if self.files.len() != 1 {
            return;
        }
        let n = self.o.output_name(Path::new(self.files[0].trim()));
        auto_name(&mut self.out_name, &mut self.last_auto, n);
    }
}

impl CustomMode {
    fn poll(&mut self, cx: &Ctx) {
        for f in &self.st.files {
            let p = PathBuf::from(f);
            match self.probes.get(&p) {
                None => {
                    let pr = match cx.ffprobe {
                        Some(fp) => {
                            let (fp, q) = (fp.to_path_buf(), p.clone());
                            Probe::Busy(Bg::spawn(cx.egui, move || probe::probe(&fp, &q)))
                        }
                        None => Probe::Done(Err("FFprobe not found – set the FFmpeg folder in Settings.".into())),
                    };
                    self.probes.insert(p, pr);
                }
                Some(Probe::Busy(b)) => {
                    if let Some(r) = b.poll() {
                        self.probes.insert(p, Probe::Done(r));
                    }
                }
                Some(Probe::Done(_)) => {}
            }
        }
    }

    fn probed(&self, f: &str) -> Option<&Result<MediaInfo, String>> {
        match self.probes.get(Path::new(f)) {
            Some(Probe::Done(r)) => Some(r),
            _ => None,
        }
    }

    /// The single file's probe result (None when there is not exactly one file, or it is not probed yet).
    fn single_info(&self) -> Option<&MediaInfo> {
        if self.st.files.len() != 1 {
            return None;
        }
        self.probed(&self.st.files[0]).and_then(|r| r.as_ref().ok())
    }

    fn single_busy(&self) -> bool {
        self.st.files.len() == 1 && matches!(self.probes.get(Path::new(&self.st.files[0])), Some(Probe::Busy(_)))
    }

    /// Probe results of every file in the list that was probed successfully.
    fn ready(&self) -> Vec<(PathBuf, MediaInfo)> {
        self.st.files.iter().filter_map(|f| self.probed(f).and_then(|r| r.as_ref().ok()).map(|i| (PathBuf::from(f), i.clone()))).collect()
    }

    fn job(&self, input: &Path, info: &MediaInfo, output: PathBuf, audio_file: Option<PathBuf>, sub_file: Option<PathBuf>) -> Result<JobSpec, String> {
        let mut o = self.st.o.clone();
        o.wm_image_size = self.pic.image_size(&o.picture.watermark);
        let pr = o.params(input, &output, info, audio_file, sub_file)?;
        let cmd = custom::build(&pr)?;
        let dur = pr.output_duration();
        Ok(JobSpec::new(format!("Custom: {}", input.file_name().unwrap_or_default().to_string_lossy()), cmd, output.clone(), log_path_for(&output), dur))
    }
}

impl Mode for CustomMode {
    fn key(&self) -> &'static str {
        "custom"
    }
    fn title(&self) -> &'static str {
        "Custom pipeline"
    }
    fn description(&self) -> &'static str {
        "Compose your own: video / audio / subtitle actions, trim, chapters, container, extra ffmpeg args."
    }
    fn run_fields(&self) -> &'static [&'static str] {
        RUN_FIELDS
    }

    fn ui(&mut self, ui: &mut egui::Ui, cx: &Ctx) {
        self.poll(cx);
        let ready = self.ready();
        let many = self.st.files.len() > 1;
        let one = self.single_info().cloned();
        let one_busy = self.single_busy();
        let pic_srcs: Vec<crate::ui::picture::PicSource> = ready.iter().filter_map(|(p, i)| crate::ui::picture::PicSource::from_info(p, i)).collect();
        let exts = input_exts();
        let list = FileList::new("customfiles", "Input files", "Media", &exts, is_input_file)
            .empty(
                "Drop one or more files or a folder here, or use Add files…",
                "Any mix of MP4, MKV, MOV and other video or audio files. Each file is processed on its own with the settings below.",
            )
            .start_dir(&cx.settings.input_folder)
            .compact();
        let probes = &self.probes;
        let changed = list.show(ui, &mut self.st.files, |ui, f| {
            match probes.get(Path::new(f)) {
                Some(Probe::Done(Ok(i))) => {
                    ui.label(RichText::new(i.any_duration().map(ffenc::util::fmt_hms).unwrap_or_else(|| "?:??".into())).monospace().color(crate::ui::theme::c().ok));
                }
                Some(Probe::Done(Err(e))) => {
                    ui.label(RichText::new("error").color(crate::ui::theme::c().err)).on_hover_text(e);
                }
                _ => {
                    ui.spinner();
                }
            }
            intake::file_name(ui, f);
            match probes.get(Path::new(f)) {
                Some(Probe::Done(Ok(i))) => hint(ui, if i.video().is_some() { describe_video(i) } else { describe_audio(i) }),
                Some(Probe::Done(Err(e))) => hint(ui, e.clone()),
                _ => {}
            }
        });
        if changed {
            self.st.regen_name();
            self.folder_note = None;
        }
        if let Some(n) = &self.folder_note {
            warn(ui, n.clone());
        }
        if self.st.files.len() > 1 {
            ui.label(format!("{} files. Each one is saved as its own file (name{} plus the container's extension).", self.st.files.len(), self.st.o.suffix));
        }
        let single = self.st.files.len() == 1;
        let st = &mut self.st;
        section(ui, "Input & output");
        egui::Grid::new("cu_io").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            if single || st.files.is_empty() {
                if output_rows_sfx(ui, "cu_out_file", &mut st.out_dir, &mut st.out_name, &mut st.o.suffix, &cx.settings.output_folder, &cx.settings.recent_folders) {
                    st.regen_name();
                }
            } else {
                folder_row(ui, "cu_out", "Output folder", &mut st.out_dir, &cx.settings.output_folder, &cx.settings.recent_folders, crate::ui::common::OUTPUT_BLANK_HINT);
                crate::ui::common::row_label(ui, "Name suffix");
                ui.text_edit_singleline(&mut st.o.suffix);
                ui.end_row();
            }
            crate::ui::common::row_label_tip(ui, "Container", option_tips::CONTAINER);
            let before = st.o.container.clone();
            egui::ComboBox::from_id_salt("cu_cont").selected_text(st.o.container.clone()).show_ui(ui, |ui| {
                for c in CONTAINERS {
                    ui.selectable_value(&mut st.o.container, c.to_string(), *c);
                }
            });
            if before != st.o.container {
                st.regen_name();
            }
            ui.end_row();
            let _ = crate::ui::common::trim_rows(ui, ("cu_ts", "cu_te"), &mut st.o.trim_start, &mut st.o.trim_end, None);
        });

        let o = &mut st.o;
        section(ui, "Video");
        egui::Grid::new("cu_v").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            crate::ui::common::row_label(ui, "Video");
            egui::ComboBox::from_id_salt("cu_va").width(260.0).selected_text(o.video.label()).show_ui(ui, |ui| {
                for v in VideoAction::ALL {
                    ui.selectable_value(&mut o.video, v, v.label());
                }
            });
            ui.end_row();
            if o.video == VideoAction::X264 {
                crate::ui::codecs_ui::video_codec_ui(ui, "cu", &mut o.video_encode, None, &crate::ui::codecs_ui::FfCodecStatus { gpu: None, ..cx.ff_status() });
                crate::ui::common::row_label_tip(ui, "Resize", option_tips::RESIZE);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut o.resize, "New vertical resolution");
                    if o.resize {
                        num_u32(ui, &mut o.resize_height, 1..=4320, " px");
                        for h in [480, 720, 1080, 1440, 2160] {
                            if ui.small_button(h.to_string()).clicked() {
                                o.resize_height = h;
                            }
                        }
                        if let Some(v) = one.as_ref().and_then(|i| i.video_summary().ok()) {
                            resize_result_hint(ui, v.width, v.height, v.sar, v.dar, o.resize_height);
                        }
                    }
                });
                ui.end_row();
                range_ui(ui, &mut o.range_convert, one.as_ref().map(|i| i.video_color_range()));
                let detected = one.as_ref().and_then(|i| i.video_summary().ok()).map(|v| v.interlaced);
                deinterlace_ui(ui, &mut o.deinterlace, &mut o.deinterlace_anyway, detected);
                crate::ui::picture::watermark_row(ui, &mut o.picture.watermark, &mut self.pic);
                crate::ui::picture::crop_row(ui, &mut o.picture.crop, &pic_srcs, &mut self.pic);
            }
        });
        if o.video == VideoAction::X264 {
            crate::ui::picture::watermark_window(cx, "cu", &mut o.picture, &pic_srcs, &mut self.pic);
            crate::ui::picture::crop_window(cx, "cu", &mut o.picture.crop, &pic_srcs, &mut self.pic);
        }

        section(ui, "Audio");
        egui::Grid::new("cu_a").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            crate::ui::common::row_label(ui, "Audio");
            egui::ComboBox::from_id_salt("cu_aa").width(300.0).selected_text(o.audio.label()).show_ui(ui, |ui| {
                for v in AudioAction::ALL {
                    ui.selectable_value(&mut o.audio, v, v.label());
                }
            });
            ui.end_row();
            if o.audio.needs_file() {
                if many {
                    crate::ui::common::row_label(ui, "Audio file");
                    hint(ui, "Several files: uses the file with the same name next to each video (.wav, .flac, .m4a, .mp3 …); videos without one are skipped.");
                    ui.end_row();
                } else {
                    Slot::audio("audio", "Audio file", ANY_AUDIO_EXTS, &cx.settings.input_folder).show(ui, &mut st.audio_file, |_| {});
                }
            }
            if matches!(o.audio, AudioAction::AddTrack | AudioAction::Mix | AudioAction::Replace) {
                crate::ui::common::row_label(ui, "Track title");
                ui.add(egui::TextEdit::singleline(&mut o.track_title).hint_text(cx.settings.commentary_name.as_str()).desired_width(240.0));
                ui.end_row();
            }
            if o.audio.encodes() {
                audio_encode_ui(ui, "cu_ae", &mut o.audio_encode);
            } else if o.audio == AudioAction::Copy {
                crate::ui::common::mono_row(ui, &mut o.audio_encode, false);
            }
        });
        if o.audio == AudioAction::Replace {
            if many {
                if ready.iter().any(|(_, i)| i.audio_count() > 1) {
                    warn(ui, "Some videos have more than one audio track; all of those tracks are replaced by the audio file.");
                }
            } else if let Some(i) = one.as_ref() {
                if i.audio_count() > 1 {
                    warn(ui, format!("The video has {} audio tracks; all of them are replaced by the new audio.", i.audio_count()));
                }
            }
        }

        let csrc = if many {
            let with = ready.iter().filter(|(_, i)| i.has_chapters()).count();
            Source {
                batch_note: Some(if ready.is_empty() { "several files: add files to check for chapters".into() } else { format!("several files: {with} of {} file(s) already have chapters", ready.len()) }),
                trim_start: o.trim_start,
                ..Default::default()
            }
        } else {
            Source {
                info: one.as_ref(),
                probing: one_busy,
                out_dur: one.as_ref().and_then(|i| i.any_duration()).map(|d| d - o.trim_start - o.trim_end),
                trim_start: o.trim_start,
                batch_note: None,
            }
        };
        section(ui, "Subtitles, chapters & extras");
        egui::Grid::new("cu_s").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            crate::ui::common::row_label(ui, "Subtitles");
            egui::ComboBox::from_id_salt("cu_sa").width(300.0).selected_text(o.subs.label()).show_ui(ui, |ui| {
                for v in SubAction::ALL {
                    ui.selectable_value(&mut o.subs, v, v.label());
                }
            });
            ui.end_row();
            if o.subs == SubAction::Import {
                if many {
                    crate::ui::common::row_label(ui, "Subtitle file");
                    hint(ui, "Several files: uses the .srt/.ass/.vtt with the same name next to each video; videos without one are skipped.");
                    ui.end_row();
                } else {
                    Slot::file("subs", "Subtitle file", "a subtitle file", "Subtitles", SUB_EXTS, &cx.settings.input_folder).show(ui, &mut st.sub_file, |_| {});
                }
                ui.label("");
                ui.checkbox(&mut o.keep_existing_subs, "Keep the input's own subtitle tracks too");
                ui.end_row();
            }
            {
                let mut spec = Spec { mode: &mut o.chapter_mode, interval_min: &mut o.chapter_interval_min, manual: &mut o.manual, auto_if_none: &mut o.auto_chapters_if_none };
                self.creator.grid_rows(ui, "cu", &mut spec, &csrc);
            }
            if o.chapter_mode == ChapterMode::Off {
                ui.label("");
                ui.add_enabled_ui(!o.auto_chapters_if_none || many, |ui| ui.checkbox(&mut o.drop_chapters, "Remove the input's own chapters"));
                ui.end_row();
            }
            let mp4 = matches!(o.container.as_str(), "mp4" | "mov" | "m4v" | "m4a");
            faststart_ui(ui, &mut o.faststart, mp4);
            crate::ui::common::row_label_tip(ui, "Extra input options", "Additional FFmpeg options added before the input file (-i), exactly as typed (advanced).");
            ui.vertical(|ui| {
                ui.add(egui::TextEdit::singleline(&mut o.input_args).hint_text("e.g. -hwaccel auto").desired_width(f32::INFINITY));
                if let Err(e) = custom::split_args(&o.input_args) {
                    ui.colored_label(crate::ui::theme::c().err, e);
                }
            });
            ui.end_row();
            crate::ui::common::row_label_tip(ui, "Extra output options", "Additional FFmpeg options added before the output file, exactly as typed (advanced).");
            ui.vertical(|ui| {
                ui.add(egui::TextEdit::singleline(&mut o.output_args).hint_text("e.g. -metadata comment=\"my game\" -af loudnorm").desired_width(f32::INFINITY));
                if let Err(e) = custom::split_args(&o.output_args) {
                    ui.colored_label(crate::ui::theme::c().err, e);
                }
                hint(ui, "Inserted just before the output file; use quotes for values with spaces. Shown in the preview.");
            });
            ui.end_row();
        });
        if cx.ffprobe.is_none() {
            warn(ui, "FFprobe not found – set the FFmpeg folder first.");
        }
    }

    fn build(&mut self, cx: &Ctx) -> Result<Plan, String> {
        if self.st.o.video == VideoAction::X264 {
            crate::ui::codecs_ui::check_available(cx, Some(&self.st.o.video_encode), None)?;
        }
        let st = &self.st;
        if st.o.video == VideoAction::X264 {
            ffenc::cmd::common::parse_output_fps(&st.o.video_encode.output_fps)?;
        }
        if st.o.video == VideoAction::X264 {
            crate::ui::picture::check_image(&st.o.picture)?;
        }
        if st.files.is_empty() {
            return Err("Add at least one file to the list.".into());
        }
        if st.files.len() == 1 {
            // Exactly as the old "Single file" mode.
            let f = &st.files[0];
            let input = check_input(f, &input_exts(), "input file")?;
            let info = match self.probed(f) {
                Some(Ok(i)) => i,
                Some(Err(e)) => return Err(format!("Input file: {e}")),
                None if self.probes.contains_key(Path::new(f)) => return Err("Input file: still probing, try again in a moment".into()),
                None => return Err("Input file: choose an existing file".into()),
            };
            let out_dir = output_dir_or_source(&st.out_dir, f);
            let output = check_output(&out_dir, &st.out_name)?;
            if same_file(&input, &output) {
                return Err("Output must be different from the input.".into());
            }
            let opt = |s: &str| (!s.trim().is_empty()).then(|| PathBuf::from(s.trim()));
            let af = if st.o.audio.needs_file() { opt(&st.audio_file) } else { None };
            if let Some(f) = &af {
                if !f.is_file() {
                    return Err(format!("Audio file not found: {}", f.display()));
                }
            }
            let sf = if st.o.subs == SubAction::Import { opt(&st.sub_file) } else { None };
            if let Some(f) = &sf {
                if !f.is_file() {
                    return Err(format!("Subtitle file not found: {}", f.display()));
                }
            }
            let job = self.job(&input, info, output, af, sf)?;
            return Ok(Plan { jobs: vec![job], cpu_only: true, ..Default::default() });
        }
        // Several files: each one is its own job, named with the suffix (as the old folder batch).
        if let Some(c) = st.o.suffix.chars().find(|c| BAD_NAME_CHARS.contains(c)) {
            return Err(format!("The name suffix can't contain “{c}”."));
        }
        let mut infos: Vec<(PathBuf, Result<MediaInfo, String>)> = vec![];
        for f in &st.files {
            let input = check_input(f, &input_exts(), "input file")?;
            match self.probed(f) {
                Some(r) => infos.push((input, r.clone())),
                None => return Err(format!("{}: still probing, try again in a moment", file_label(f))),
            }
        }
        let mut jobs = vec![];
        let mut notes = vec![];
        let mut taken: Vec<PathBuf> = vec![];
        for (path, info) in &infos {
            let Ok(info) = info else {
                notes.push(format!("Skipped {}: {}", path.display(), info.as_ref().unwrap_err()));
                continue;
            };
            // blank Output folder = same folder as this file
            let out_dir = PathBuf::from(output_dir_or_source(&st.out_dir, &path.to_string_lossy()));
            let want = out_dir.join(st.o.output_name(path));
            let (output, dup) = free_name(want, &taken);
            if same_file(path, &output) {
                notes.push(format!("Skipped {}: output would overwrite the input", path.display()));
                continue;
            }
            let af = if st.o.audio.needs_file() {
                match find_companion(path, ANY_AUDIO_EXTS) {
                    Some(f) => Some(f),
                    None => {
                        notes.push(format!("Skipped {}: no audio file with the same name", path.display()));
                        continue;
                    }
                }
            } else {
                None
            };
            let sf = if st.o.subs == SubAction::Import {
                match find_companion(path, SUB_EXTS) {
                    Some(f) => Some(f),
                    None => {
                        notes.push(format!("Skipped {}: no subtitle file with the same name", path.display()));
                        continue;
                    }
                }
            } else {
                None
            };
            match self.job(path, info, output.clone(), af, sf) {
                Ok(mut j) => {
                    if let Some(n) = dup {
                        j.warnings.push(n);
                    }
                    taken.push(output);
                    jobs.push(j);
                }
                Err(e) => notes.push(format!("Skipped {}: {e}", path.display())),
            }
        }
        if jobs.is_empty() {
            return Err(format!("Nothing to do.\n{}", notes.join("\n")));
        }
        let skipped = notes.len();
        notes.insert(0, format!("Prepared {} job(s).", jobs.len()));
        Ok(Plan { jobs, group: Some(("Custom batch".into(), false, skipped)), notes, cpu_only: true })
    }

    fn on_drop(&mut self, paths: &[PathBuf], _cx: &Ctx) {
        // Dropped folders arrive expanded into their files.
        let mut rest: Vec<PathBuf> = vec![];
        for p in paths {
            if has_ext(p, SUB_EXTS) && self.st.o.subs == SubAction::Import {
                self.st.sub_file = s(p);
            } else if has_ext(p, ANY_AUDIO_EXTS) && self.st.o.audio.needs_file() && !self.st.files.is_empty() && self.st.files.len() == 1 {
                self.st.audio_file = s(p);
            } else {
                rest.push(p.clone());
            }
        }
        if intake::add_dropped(&mut self.st.files, &rest, is_input_file) {
            self.st.regen_name();
            self.folder_note = None;
        }
    }

    fn save(&self) -> serde_json::Value {
        let mut st = self.st.clone();
        st.input = st.files.first().cloned().unwrap_or_default();
        let mut v = serde_json::to_value(&st).unwrap_or_default();
        // The old folder-batch flag follows the list, so an older version reads a sensible value.
        if let Some(o) = v.as_object_mut() {
            o.insert("batch".into(), serde_json::Value::Bool(self.st.files.len() > 1));
        }
        v
    }

    fn load(&mut self, v: &serde_json::Value, s: &Settings) {
        let o = CustomOptions {
            trim_start: s.trim_start,
            trim_end: s.trim_end,
            video_encode: default_video(s),
            audio_encode: default_audio(s),
            chapter_interval_min: s.chapter_interval_min,
            ..Default::default()
        };
        let base = State { o, ..Default::default() };
        // partial values (e.g. a factory preset) are laid over the settings-derived defaults
        let v = if v.is_object() { ffenc::presets::overlay(serde_json::to_value(&base).unwrap_or_default(), v) } else { v.clone() };
        self.st = restore(&v, base);
        let old_batch_blank_out = self.st.o.batch && self.st.files.is_empty() && !v.get("out_dir").and_then(|x| x.as_str()).map(|s| !s.trim().is_empty()).unwrap_or(false);
        self.folder_note = migrate_old_input(&mut self.st);
        if old_batch_blank_out {
            self.st.out_dir.clear();
        }
        self.st.o.batch = false;
        self.probes.clear();
        self.pic = Default::default();
    }

    fn conflict_warnings(&self) -> Vec<ffenc::cmd::conflicts::Conflict> {
        let out = PathBuf::from(self.st.out_dir.trim()).join(self.st.out_name.trim());
        ffenc::cmd::conflicts::detect(&super::media_choices(&self.st.o.video_encode, &self.st.o.audio_encode, &self.st.o.container, &self.st.out_name, &self.st.last_auto, out, self.st.o.range_convert, self.single_info().and_then(|i| i.video_color_range())))
    }

    fn apply_conflict_fix(&mut self, kind: ffenc::cmd::conflicts::ConflictKind) {
        let out = PathBuf::from(self.st.out_dir.trim()).join(self.st.out_name.trim());
        super::apply_media_fix(kind, &mut self.st.o.video_encode, &mut self.st.o.audio_encode, &mut self.st.o.container, &mut self.st.out_name, &mut self.st.last_auto, out, Some(&mut self.st.o.range_convert));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cx_parts() -> (egui::Context, Settings) {
        (egui::Context::default(), Settings::default())
    }

    fn names(m: &CustomMode) -> Vec<String> {
        m.st.files.iter().map(|f| file_label(f)).collect()
    }

    fn ctx<'a>(settings: &'a Settings, egui_ctx: &'a egui::Context, ffprobe: Option<&'a Path>) -> Ctx<'a> {
        Ctx { settings, ffprobe, egui: egui_ctx, has_xfade: None, encoders: None, ff: None, managed_encoders: None, switch_to_managed: None, get_managed: None }
    }

    #[test]
    fn multi_file_drop_mixed_extensions_folder_and_dedupe() {
        let dir = std::env::temp_dir().join(format!("ffenc_cu_{}", ffenc::util::unique_id()));
        let sub = dir.join("more");
        std::fs::create_dir_all(&sub).unwrap();
        for n in ["clip 10.mp4", "clip 2.MKV", "phone.mov", "song.mp3"] {
            std::fs::write(dir.join(n), b"x").unwrap();
        }
        std::fs::write(sub.join("cam.avi"), b"x").unwrap();
        let (egui_ctx, settings) = cx_parts();
        let cx = ctx(&settings, &egui_ctx, None);
        let mut m = CustomMode::default();
        m.on_drop(&[dir.join("phone.mov"), dir.join("clip 10.mp4"), dir.join("song.mp3")], &cx);
        m.on_drop(&ffenc::util::expand_dropped(&[dir.join("clip 2.MKV"), sub.clone()]), &cx);
        let mut got = names(&m);
        got.sort();
        assert_eq!(got, ["cam.avi", "clip 10.mp4", "clip 2.MKV", "phone.mov", "song.mp3"]);
        m.on_drop(&ffenc::util::expand_dropped(std::slice::from_ref(&dir)), &cx);
        assert_eq!(m.st.files.len(), 5, "the same files again add nothing");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn old_single_file_and_folder_drafts_migrate_into_the_list() {
        let mut m = CustomMode::default();
        let old = serde_json::json!({"input": "/v/holiday.mp4", "batch": false, "out_name": "my name.mkv", "last_auto": "holiday_chapters.mkv", "suffix": "_chapters"});
        m.load(&old, &Settings::default());
        assert_eq!(m.st.files, ["/v/holiday.mp4"]);
        assert_eq!(m.st.out_name, "my name.mkv");
        let saved = m.save();
        assert_eq!(saved["input"], "/v/holiday.mp4", "the first file is also written as input");
        assert_eq!(saved["files"][0], "/v/holiday.mp4");
        let mut m2 = CustomMode::default();
        m2.load(&saved, &Settings::default());
        assert_eq!(m2.st.files, ["/v/holiday.mp4"]);

        // old "Every video in a folder" draft: the folder's videos are listed
        let dir = std::env::temp_dir().join(format!("ffenc_cuf_{}", ffenc::util::unique_id()));
        std::fs::create_dir_all(&dir).unwrap();
        for n in ["b.mkv", "a.mp4", "c.txt"] {
            std::fs::write(dir.join(n), b"x").unwrap();
        }
        let mut m3 = CustomMode::default();
        m3.load(&serde_json::json!({"input": dir.to_string_lossy(), "batch": true, "suffix": "_chapters"}), &Settings::default());
        assert_eq!(names(&m3), ["a.mp4", "b.mkv"]);
        assert!(m3.folder_note.is_none());
        // an old folder preset without a folder, and a folder that is gone: empty list, no crash
        let mut m4 = CustomMode::default();
        m4.load(&serde_json::json!({"batch": true, "suffix": "_x"}), &Settings::default());
        assert!(m4.st.files.is_empty());
        let mut m5 = CustomMode::default();
        m5.load(&serde_json::json!({"batch": true, "input": dir.join("gone").to_string_lossy()}), &Settings::default());
        assert!(m5.st.files.is_empty() && m5.folder_note.is_some());
        // the add-chapters factory preset
        let mut m6 = CustomMode::default();
        m6.load(&ffenc::presets::factory_values("builtin-addchapters"), &Settings::default());
        assert!(m6.st.files.is_empty());
        assert_eq!(m6.st.o.suffix, "_chapters");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn make(dir: &Path, name: &str) -> PathBuf {
        let p = dir.join(name);
        let st = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=64x48:rate=10:duration=1", "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000:duration=1", "-c:v", "mpeg4", "-c:a", "pcm_s16le", "-shortest"])
            .arg(&p)
            .status()
            .unwrap();
        assert!(st.success());
        p
    }

    fn load_probes(m: &mut CustomMode) {
        for f in m.st.files.clone() {
            let r = probe::probe(Path::new("ffprobe"), Path::new(&f));
            m.probes.insert(PathBuf::from(&f), Probe::Done(r));
        }
    }

    #[test]
    fn one_file_command_unchanged_and_several_files_each_get_a_job() {
        if std::process::Command::new("ffmpeg").arg("-version").output().is_err() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("ffenc_cub_{}", ffenc::util::unique_id()));
        std::fs::create_dir_all(dir.join("b")).unwrap();
        let a = make(&dir, "a.mkv");
        let b = make(&dir, "b.mp4");
        let same = make(&dir.join("b"), "a.mkv");
        let (egui_ctx, settings) = cx_parts();
        let fp = PathBuf::from("ffprobe");
        let cx = ctx(&settings, &egui_ctx, Some(&fp));
        let preset = ffenc::presets::factory_values("builtin-addchapters");

        // one file: same command as the old single-file mode
        let mut m = CustomMode::default();
        m.load(&preset, &settings);
        m.on_drop(std::slice::from_ref(&a), &cx);
        load_probes(&mut m);
        assert_eq!(m.st.out_name, "a_chapters.mkv");
        let plan = m.build(&cx).unwrap();
        assert_eq!(plan.jobs.len(), 1);
        let mut old = CustomMode::default();
        old.load(&preset, &settings);
        // what the old mode did: input field, probe, output name
        let info = probe::probe(&fp, &a).unwrap();
        let out = dir.join(&old.st.o.output_name(&a));
        let expect = old.job(&a, &info, out.clone(), None, None).unwrap();
        let no_meta = |a: &[String]| -> Vec<String> { a.iter().filter(|x| !x.ends_with(".ffmeta")).cloned().collect() };
        assert_eq!(no_meta(&plan.jobs[0].args), no_meta(&expect.args));
        assert_eq!(plan.jobs[0].output, Some(out));
        assert!(plan.group.is_none());

        // three files, two with the same name: one job each, the clash gets _2
        let mut m = CustomMode::default();
        m.load(&preset, &settings);
        m.on_drop(&[a.clone(), b.clone(), same.clone()], &cx);
        m.st.out_dir = dir.to_string_lossy().into_owned();
        load_probes(&mut m);
        let plan = m.build(&cx).unwrap();
        assert_eq!(plan.jobs.len(), 3);
        let outs: Vec<String> = plan.jobs.iter().map(|j| j.output.as_ref().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(outs[0], dir.join("a_chapters.mkv").to_string_lossy());
        assert_eq!(outs[1], dir.join("a_chapters_2.mkv").to_string_lossy());
        assert_eq!(outs[2], dir.join("b_chapters.mp4").to_string_lossy());
        assert!(plan.jobs[1].warnings.iter().any(|w| w.contains("a_chapters_2.mkv")), "{:?}", plan.jobs[1].warnings);
        assert!(plan.group.is_some());
        for j in &plan.jobs {
            assert!(j.args.iter().any(|x| x == "copy"), "{:?}", j.args);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

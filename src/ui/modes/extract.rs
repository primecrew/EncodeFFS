//! Mode 4 – extract audio to PCM WAV. One or more videos; one job per file (more for "each track").

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui::{self, RichText};
use serde::{Deserialize, Serialize};

use super::{restore, Ctx, Mode, Plan};
use crate::ui::common::*;
use crate::ui::intake::{self, FileList};
use ffenc::cmd::extract::{self, ExtractParams};
use ffenc::ffmpeg::probe::{self, MediaInfo};
use ffenc::ffmpeg::runner::JobSpec;
use ffenc::settings::Settings;
use ffenc::util::{fmt_hms, is_video_accept, stem, ANY_VIDEO_EXTS};

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
enum TrackChoice {
    #[default]
    Default,
    Specific,
    Each,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
struct State {
    /// The videos, in list order. One job (or more) per file.
    files: Vec<String>,
    /// Older saves (before 1.5.4) had one "input" field; it is moved into `files` on load.
    #[serde(skip_serializing_if = "String::is_empty")]
    input: String,
    out_dir: String,
    /// Output file name, used only when there is exactly one file (as before 1.5.4).
    out_name: String,
    last_auto: String,
    #[serde(default = "sfx")]
    suffix: String,
    choice: TrackChoice,
    /// 0-based audio index used when `choice` is Specific.
    track: usize,
}

enum Probe {
    Busy(Bg<Result<MediaInfo, String>>),
    Done(Result<MediaInfo, String>),
}

#[derive(Default)]
pub struct ExtractMode {
    st: State,
    probes: HashMap<PathBuf, Probe>,
}

fn sfx() -> String {
    "_audio".into()
}

fn is_video(p: &Path) -> bool {
    is_video_accept(p)
}

fn file_label(f: &str) -> String {
    Path::new(f).file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// Characters a file name can't hold (the suffix goes into one).
const BAD_NAME_CHARS: [char; 9] = ['/', '\\', ':', '*', '?', '"', '<', '>', '|'];

impl ExtractMode {
    /// Keep the automatic output name in step with the single file (as before 1.5.4).
    fn sync_name(&mut self) {
        if self.st.files.len() == 1 {
            let p = PathBuf::from(self.st.files[0].trim());
            auto_name(&mut self.st.out_name, &mut self.st.last_auto, format!("{}{}.wav", stem(&p), self.st.suffix));
        }
    }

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
}

fn describe_extract(i: &MediaInfo, choice: TrackChoice, track: usize, many: bool) -> String {
    let n = i.audio_count();
    if n == 0 {
        return "No audio stream found".into();
    }
    if choice == TrackChoice::Each && n > 1 {
        return format!(
            "{} · {} audio tracks, each to its own WAV at that track's sample rate",
            i.any_duration().map(fmt_hms).unwrap_or_else(|| "?".into()),
            n
        );
    }
    // A specific track the file doesn't have: the default track is used instead (batch fallback).
    let fallback = many && choice == TrackChoice::Specific && track >= n;
    let idx = match choice {
        TrackChoice::Specific if n > 1 && !fallback => track.min(n - 1),
        _ => i.default_audio_index().unwrap_or(0),
    };
    let a = match i.audio_at(idx) {
        Some(a) => a,
        None => return "No audio stream found".into(),
    };
    let mut line = format!(
        "{} · {} · {} Hz · {} ch",
        i.any_duration().map(fmt_hms).unwrap_or_else(|| "?".into()),
        a.codec_name,
        a.sample_rate.map(|s| s.to_string()).unwrap_or_else(|| "?".into()),
        a.channels.map(|s| s.to_string()).unwrap_or_else(|| "?".into())
    );
    if n > 1 {
        line.push_str(" · ");
        line.push_str(&a.audio_label(idx + 1));
    }
    if fallback {
        line.push_str(&format!(" · no track {}, default track used", track + 1));
    }
    line
}

fn selected_indexes(info: &MediaInfo, choice: TrackChoice, track: usize) -> Vec<usize> {
    let n = info.audio_count();
    if n == 0 {
        return vec![];
    }
    match choice {
        TrackChoice::Each if n > 1 => (0..n).collect(),
        TrackChoice::Specific if n > 1 && track < n => vec![track],
        _ => vec![info.default_audio_index().unwrap_or(0)],
    }
}

/// Which audio tracks one file gives in a batch, and whether a specific track was missing.
struct Pick {
    /// (audio index, add the track selection to the command)
    tracks: Vec<(usize, bool)>,
    each: bool,
    missing_specific: bool,
}

fn pick_tracks(info: &MediaInfo, choice: TrackChoice, track: usize) -> Pick {
    let n = info.audio_count();
    if choice == TrackChoice::Each && n > 1 {
        return Pick { tracks: (0..n).map(|i| (i, true)).collect(), each: true, missing_specific: false };
    }
    if choice == TrackChoice::Specific && n > 1 {
        if track < n {
            return Pick { tracks: vec![(track, true)], each: false, missing_specific: false };
        }
        // Several tracks but not this one: use the default track and say so.
        return Pick { tracks: vec![(info.default_audio_index().unwrap_or(0), false)], each: false, missing_specific: true };
    }
    // Default track, or a file with one track only: FFmpeg picks, no track selection (the command as before).
    let missing = choice == TrackChoice::Specific && n == 1 && track > 0;
    Pick { tracks: vec![(info.default_audio_index().unwrap_or(0), false)], each: false, missing_specific: missing }
}

/// Case-insensitive path key (Windows file names ignore case).
fn key(p: &Path) -> String {
    p.to_string_lossy().to_lowercase()
}

/// Give an output a free name: if another output of this batch already uses it, add _2, _3 …
fn free_name(want: PathBuf, taken: &[PathBuf]) -> (PathBuf, Option<String>) {
    let used = |p: &Path| taken.iter().any(|t| key(t) == key(p));
    if !used(&want) {
        return (want, None);
    }
    let dir = want.parent().map(Path::to_path_buf).unwrap_or_default();
    let base = stem(&want);
    for k in 2..1000 {
        let c = dir.join(format!("{base}_{k}.wav"));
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

impl Mode for ExtractMode {
    fn key(&self) -> &'static str {
        "extract"
    }
    fn title(&self) -> &'static str {
        "Extract audio to WAV"
    }
    fn description(&self) -> &'static str {
        "One or more videos to PCM 16-bit stereo WAV at the source sample rate (fallback from Settings)."
    }
    fn run_fields(&self) -> &'static [&'static str] {
        &["files", "input", "out_name", "last_auto"]
    }
    fn ui(&mut self, ui: &mut egui::Ui, cx: &Ctx) {
        self.poll(cx);
        let choice = self.st.choice;
        let track = self.st.track;
        let many = self.st.files.len() > 1;
        let list = FileList::new("extractfiles", "Videos to extract audio from", "Video files", ANY_VIDEO_EXTS, is_video)
            .empty(
                "Drop one or more videos or a folder here, or use Add files…",
                "Any mix of MP4, MKV, MOV and other videos. Each video's audio is saved as its own WAV; the videos are never changed.",
            )
            .start_dir(&cx.settings.input_folder)
            .compact();
        let probes = &self.probes;
        let changed = list.show(ui, &mut self.st.files, |ui, f| {
            match probes.get(Path::new(f)) {
                Some(Probe::Done(Ok(i))) => {
                    ui.label(RichText::new(i.any_duration().map(fmt_hms).unwrap_or_else(|| "?:??".into())).monospace().color(crate::ui::theme::c().ok));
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
                Some(Probe::Done(Ok(i))) => hint(ui, describe_extract(i, choice, track, many)),
                Some(Probe::Done(Err(e))) => hint(ui, e.clone()),
                _ => {}
            }
        });
        if changed {
            self.sync_name();
        }
        if self.st.files.len() > 1 {
            ui.label(format!("{} videos. Each one is saved as its own WAV (name{}.wav).", self.st.files.len(), self.st.suffix));
        }
        let single = self.st.files.len() == 1;
        let st = &mut self.st;
        egui::Grid::new("m4").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            if single {
                if output_rows_sfx(ui, "ex_out", &mut st.out_dir, &mut st.out_name, &mut st.suffix, &cx.settings.output_folder, &cx.settings.recent_folders) {
                    let p = PathBuf::from(st.files[0].trim());
                    auto_name(&mut st.out_name, &mut st.last_auto, format!("{}{}.wav", stem(&p), st.suffix));
                }
            } else {
                folder_row(ui, "ex_out", "Output folder", &mut st.out_dir, &cx.settings.output_folder, &cx.settings.recent_folders, OUTPUT_BLANK_HINT);
                row_label_tip(ui, "Name suffix", "Added to each video's name before .wav, for example _audio.");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut st.suffix).desired_width(160.0));
                    hint(ui, "added to each video's name");
                });
                ui.end_row();
            }
        });

        let ready: Vec<(String, MediaInfo)> = self.st.files.iter().filter_map(|f| self.probed(f).and_then(|r| r.as_ref().ok()).map(|i| (f.clone(), i.clone()))).collect();
        let total = self.st.files.len();
        let single = total == 1;
        let multi: Vec<&(String, MediaInfo)> = ready.iter().filter(|(_, i)| i.audio_count() > 1).collect();
        let st = &mut self.st;
        if !multi.is_empty() {
            let max_n = ready.iter().map(|(_, i)| i.audio_count()).max().unwrap_or(1);
            if single {
                let i = &multi[0].1;
                let n = i.audio_count();
                let def = i.default_audio_index().unwrap_or(0);
                let label = i.audio_at(def).map(|a| a.audio_label(def + 1)).unwrap_or_else(|| format!("Track {}", def + 1));
                warn(ui, format!("This file has {n} audio tracks. Only the default track ({label}) will be extracted unless you choose otherwise."));
            } else {
                let k = multi.len();
                warn(
                    ui,
                    format!(
                        "{} of the {total} videos {} more than one audio track. Only the default track of each will be extracted unless you choose otherwise.",
                        k,
                        if k == 1 { "has" } else { "have" }
                    ),
                );
            }
            ui.horizontal_wrapped(|ui| {
                ui.radio_value(&mut st.choice, TrackChoice::Default, "Default track").on_hover_text("Same as a single-track file: FFmpeg picks the default track. The command is unchanged.");
                ui.radio_value(&mut st.choice, TrackChoice::Specific, "A specific track").on_hover_text(if single {
                    "Extract only the track you pick.".to_string()
                } else {
                    "Extract the same track number from every video. A video that has no such track gives its default track instead, with a note.".to_string()
                });
                ui.radio_value(&mut st.choice, TrackChoice::Each, "Each track to its own WAV").on_hover_text("One WAV per audio track. Names include the track number and title.");
            });
            if st.choice == TrackChoice::Specific {
                let n = if single { multi[0].1.audio_count() } else { max_n };
                let def = if single { multi[0].1.default_audio_index().unwrap_or(0) } else { usize::MAX };
                if st.track >= n {
                    st.track = if single { def.min(n - 1) } else { n - 1 };
                }
                let label_of = |idx: usize| -> String {
                    if single {
                        let mut s = multi[0].1.audio_at(idx).map(|a| a.audio_label(idx + 1)).unwrap_or_else(|| format!("Track {}", idx + 1));
                        if idx == def {
                            s.push_str(" (default)");
                        }
                        s
                    } else {
                        format!("Track {}", idx + 1)
                    }
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Track"));
                    let current = label_of(st.track);
                    egui::ComboBox::from_id_salt("extract_track").selected_text(current).show_ui(ui, |ui| {
                        for idx in 0..n {
                            let s = label_of(idx);
                            ui.selectable_value(&mut st.track, idx, s);
                        }
                    });
                });
                if !single {
                    let lacking: Vec<String> = ready.iter().filter(|(_, i)| st.track >= i.audio_count()).map(|(f, _)| file_label(f)).collect();
                    if !lacking.is_empty() {
                        let names = lacking.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
                        let more = if lacking.len() > 3 { format!(" and {} more", lacking.len() - 3) } else { String::new() };
                        let one = lacking.len() == 1;
                        warn(ui, format!("{} {} no track {}, so {} default track is extracted instead: {names}{more}.", lacking.len(), if one { "video has" } else { "videos have" }, st.track + 1, if one { "its" } else { "their" }));
                    }
                }
            }
        }
        let st = &self.st;
        let missing_rate = ready.iter().any(|(_, i)| selected_indexes(i, st.choice, st.track).iter().any(|&k| i.audio_at(k).and_then(|a| a.sample_rate).is_none()));
        let any_audio = ready.iter().any(|(_, i)| i.audio_count() > 0);
        if any_audio && missing_rate {
            warn(ui, format!("Could not determine audio sample rate. Using default: {} Hz", cx.settings.fallback_sample_rate));
        }
        if total > 1 {
            let silent: Vec<String> = ready.iter().filter(|(_, i)| i.audio_count() == 0).map(|(f, _)| file_label(f)).collect();
            if !silent.is_empty() {
                let one = silent.len() == 1;
                warn(ui, format!("{} {} no audio and {} skipped: {}.", silent.len(), if one { "video has" } else { "videos have" }, if one { "is" } else { "are" }, silent.join(", ")));
            }
        }
    }
    fn build(&mut self, cx: &Ctx) -> Result<Plan, String> {
        if self.st.files.is_empty() {
            return Err("Add at least one video to extract audio from.".into());
        }
        if self.st.files.len() == 1 {
            // Exactly as before 1.5.4.
            let st = &self.st;
            let input = check_video_input(&st.files[0], "input video")?;
            let info = match self.probed(&st.files[0]) {
                Some(Ok(i)) => i.clone(),
                Some(Err(e)) => return Err(format!("Input video: {e}")),
                None if self.probes.contains_key(Path::new(&st.files[0])) => return Err("Input video: still probing, try again in a moment".into()),
                None => return Err("Input video: choose an existing file".into()),
            };
            if info.audio_count() == 0 {
                return Err(format!("No audio stream found in the input video: {}", input.display()));
            }
            let out_dir = output_dir_or_source(&st.out_dir, &st.files[0]);
            let mut name = st.out_name.trim().to_string();
            if ffenc::util::ext_lower(Path::new(&name)) != "wav" {
                name = format!("{}.wav", stem(Path::new(&name)));
            }
            let n = info.audio_count();
            let each = st.choice == TrackChoice::Each && n > 1;
            if each {
                let base = stem(Path::new(&name));
                let mut jobs = Vec::new();
                for (idx, a) in info.of_type("audio").enumerate() {
                    let fname = extract::wav_name_for_track(&base, idx + 1, a.title.as_deref());
                    let output = check_output(&out_dir, &fname)?;
                    let sr = a.sample_rate.unwrap_or(cx.settings.fallback_sample_rate);
                    let cmd = extract::build(&ExtractParams { input: input.clone(), output: output.clone(), sample_rate: sr, map_audio: Some(idx) })?;
                    jobs.push(JobSpec::new(format!("Extract WAV -> {fname}"), cmd, output.clone(), log_path_for(&output), info.any_duration()));
                }
                return Ok(Plan { jobs, ..Default::default() });
            }
            let output = check_output(&out_dir, &name)?;
            let idx = match st.choice {
                TrackChoice::Specific if n > 1 => st.track.min(n - 1),
                _ => info.default_audio_index().unwrap_or(0),
            };
            let sr = info.audio_at(idx).and_then(|a| a.sample_rate).unwrap_or(cx.settings.fallback_sample_rate);
            // Default track (and a single-track file) omit -map so the command stays byte-identical.
            let map_audio = if st.choice == TrackChoice::Specific && n > 1 { Some(idx) } else { None };
            let cmd = extract::build(&ExtractParams { input: input.clone(), output: output.clone(), sample_rate: sr, map_audio })?;
            return Ok(Plan {
                jobs: vec![JobSpec::new(format!("Extract WAV -> {name}"), cmd, output.clone(), log_path_for(&output), info.any_duration())],
                ..Default::default()
            });
        }

        // Several files.
        if let Some(c) = self.st.suffix.chars().find(|c| BAD_NAME_CHARS.contains(c)) {
            return Err(format!("The name suffix can't contain “{c}”."));
        }
        let mut infos: Vec<(PathBuf, MediaInfo)> = vec![];
        for f in &self.st.files {
            let input = check_video_input(f, "input video")?;
            match self.probed(f) {
                Some(Ok(i)) => infos.push((input, i.clone())),
                Some(Err(e)) => return Err(format!("{}: {e}", file_label(f))),
                None => return Err(format!("{}: still probing, try again in a moment", file_label(f))),
            }
        }
        if infos.iter().all(|(_, i)| i.audio_count() == 0) {
            return Err("None of these videos has an audio track.".into());
        }
        let mut jobs = vec![];
        let mut notes: Vec<String> = vec![];
        let mut taken: Vec<PathBuf> = vec![];
        for (input, info) in &infos {
            let name = file_label(&input.to_string_lossy());
            if info.audio_count() == 0 {
                notes.push(format!("{name} has no audio and was skipped."));
                continue;
            }
            let out_dir = output_dir_or_source(&self.st.out_dir, &input.to_string_lossy());
            let base = format!("{}{}", stem(input), self.st.suffix);
            let pick = pick_tracks(info, self.st.choice, self.st.track);
            if pick.missing_specific {
                notes.push(format!("{name} has no track {}, so its default track was extracted instead.", self.st.track + 1));
            }
            for &(idx, mapped) in &pick.tracks {
                let fname = if pick.each {
                    let title = info.audio_at(idx).and_then(|a| a.title.as_deref());
                    extract::wav_name_for_track(&base, idx + 1, title)
                } else {
                    format!("{base}.wav")
                };
                let want = check_output(&out_dir, &fname)?;
                let (output, note) = free_name(want, &taken);
                taken.push(output.clone());
                let sr = info.audio_at(idx).and_then(|a| a.sample_rate).unwrap_or(cx.settings.fallback_sample_rate);
                let mut cmd = extract::build(&ExtractParams { input: input.clone(), output: output.clone(), sample_rate: sr, map_audio: mapped.then_some(idx) })?;
                if let Some(n) = note {
                    cmd.warnings.push(n);
                }
                let out_name = output.file_name().unwrap_or_default().to_string_lossy().into_owned();
                jobs.push(JobSpec::new(format!("Extract WAV -> {out_name}"), cmd, output.clone(), log_path_for(&output), info.any_duration()));
            }
        }
        let n = jobs.len();
        Ok(Plan { jobs, group: (n > 1).then(|| ("Extract audio to WAV".into(), false, 0)), notes, ..Default::default() })
    }
    fn on_drop(&mut self, paths: &[PathBuf], _cx: &Ctx) {
        if intake::add_dropped(&mut self.st.files, paths, is_video) {
            self.sync_name();
        }
    }
    fn save(&self) -> serde_json::Value {
        serde_json::to_value(&self.st).unwrap_or_default()
    }
    fn load(&mut self, v: &serde_json::Value, _s: &Settings) {
        self.st = restore(v, State { out_dir: String::new(), suffix: sfx(), ..Default::default() });
        // Before 1.5.4 there was one "input" field.
        let old = std::mem::take(&mut self.st.input);
        if self.st.files.is_empty() && !old.trim().is_empty() {
            self.st.files.push(old);
        }
        self.probes.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cx_parts() -> (egui::Context, Settings) {
        (egui::Context::default(), Settings::default())
    }

    fn names(m: &ExtractMode) -> Vec<String> {
        m.st.files.iter().map(|f| file_label(f)).collect()
    }

    #[test]
    fn mixed_drop_with_folder_is_added_in_natural_order_and_deduped() {
        let dir = std::env::temp_dir().join(format!("ffenc_ex_{}", ffenc::util::unique_id()));
        let sub = dir.join("more");
        std::fs::create_dir_all(&sub).unwrap();
        for n in ["clip 10.mp4", "clip 2.MKV", "phone.mov", "notes.txt", "song.mp3"] {
            std::fs::write(dir.join(n), b"x").unwrap();
        }
        std::fs::write(sub.join("cam.avi"), b"x").unwrap();
        let (egui_ctx, settings) = cx_parts();
        let cx = Ctx { settings: &settings, ffprobe: None, egui: &egui_ctx, has_xfade: None, encoders: None, ff: None, managed_encoders: None, switch_to_managed: None, get_managed: None };
        let mut m = ExtractMode::default();
        // loose files in a mixed order, plus a folder (expanded by the window as on drop)
        let loose = vec![dir.join("phone.mov"), dir.join("clip 10.mp4"), dir.join("notes.txt"), dir.join("song.mp3")];
        m.on_drop(&loose, &cx);
        m.on_drop(&ffenc::util::expand_dropped(&[dir.join("clip 2.MKV"), sub.clone()]), &cx);
        let mut got = names(&m);
        got.sort();
        // like the other video lists, a file with an unknown extension (notes.txt) is accepted too
        assert_eq!(got, ["cam.avi", "clip 10.mp4", "clip 2.MKV", "notes.txt", "phone.mov"]);
        // dropping the whole folder again adds nothing
        m.on_drop(&ffenc::util::expand_dropped(std::slice::from_ref(&dir)), &cx);
        assert_eq!(m.st.files.len(), 5, "the same files again add nothing");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn old_single_input_drafts_and_presets_load_into_the_list() {
        let mut m = ExtractMode::default();
        let old = serde_json::json!({"input": "/v/holiday.mp4", "out_dir": "", "out_name": "my name.wav", "last_auto": "holiday_audio.wav", "suffix": "_audio", "choice": "specific", "track": 1});
        m.load(&old, &Settings::default());
        assert_eq!(m.st.files, ["/v/holiday.mp4"]);
        assert_eq!(m.st.out_name, "my name.wav");
        assert_eq!((m.st.choice, m.st.track), (TrackChoice::Specific, 1));
        let saved = m.save();
        assert!(saved.get("input").is_none(), "the old field is not written any more");
        assert_eq!(saved["files"][0], "/v/holiday.mp4");
        // a new-style save round trips
        let mut m2 = ExtractMode::default();
        m2.load(&saved, &Settings::default());
        assert_eq!(m2.st.files, ["/v/holiday.mp4"]);
        // an old preset without any input
        let mut m3 = ExtractMode::default();
        m3.load(&serde_json::json!({"suffix": "_snd"}), &Settings::default());
        assert!(m3.st.files.is_empty());
        assert_eq!(m3.st.suffix, "_snd");
    }

    fn make(dir: &Path, name: &str, tracks: usize) -> PathBuf {
        let p = dir.join(name);
        let mut a: Vec<String> = vec!["-f".into(), "lavfi".into(), "-i".into(), "testsrc=size=64x48:rate=10:duration=1".into()];
        for k in 0..tracks {
            a.extend(["-f".into(), "lavfi".into(), "-i".into(), format!("sine=frequency={}:sample_rate={}:duration=1", 440 + k * 100, if k == 0 { 48000 } else { 44100 })]);
        }
        a.extend(["-map".into(), "0:v".into()]);
        for k in 0..tracks {
            a.extend(["-map".into(), format!("{}:a", k + 1)]);
        }
        a.extend(["-c:v".into(), "mpeg4".into(), "-c:a".into(), "pcm_s16le".into(), "-shortest".into(), "-y".into(), p.to_string_lossy().into_owned()]);
        let o = std::process::Command::new("ffmpeg").args(&a).output().expect("ffmpeg");
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        p
    }

    fn load_probes(m: &mut ExtractMode) {
        for f in m.st.files.clone() {
            let r = probe::probe(Path::new("ffprobe"), Path::new(&f));
            m.probes.insert(PathBuf::from(&f), Probe::Done(r));
        }
    }

    fn cmds(p: &Plan) -> Vec<String> {
        p.jobs.iter().map(|j| { j.args.join(" ") }).collect()
    }

    #[test]
    fn one_file_gives_the_same_command_as_before_and_a_batch_extracts_each() {
        if std::process::Command::new("ffmpeg").arg("-version").output().is_err() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("ffenc_exb_{}", ffenc::util::unique_id()));
        std::fs::create_dir_all(dir.join("b")).unwrap();
        let a = make(&dir, "a.mp4", 1);
        let multi = make(&dir, "multi.mkv", 3);
        let same = make(&dir.join("b"), "a.mov", 1);
        let d = dir.to_string_lossy().into_owned();
        let (egui_ctx, settings) = cx_parts();
        let cx = Ctx { settings: &settings, ffprobe: None, egui: &egui_ctx, has_xfade: None, encoders: None, ff: None, managed_encoders: None, switch_to_managed: None, get_managed: None };
        let fb = settings.fallback_sample_rate;

        // one file, loaded from an old draft: the old command
        let mut m = ExtractMode::default();
        m.load(&serde_json::json!({"input": a.to_string_lossy()}), &settings);
        m.sync_name();
        load_probes(&mut m);
        let plan = m.build(&cx).unwrap();
        assert_eq!(cmds(&plan), [format!("-y -i {} -vn -acodec pcm_s16le -ar 48000 -ac 2 {}", a.display(), dir.join("a_audio.wav").display())]);

        // one multi-track file, specific track 3 (as before: clamped, mapped)
        let mut m = ExtractMode::default();
        m.load(&serde_json::json!({"input": multi.to_string_lossy(), "out_name": "multi_audio.wav", "choice": "specific", "track": 2}), &settings);
        load_probes(&mut m);
        assert_eq!(cmds(&m.build(&cx).unwrap()), [format!("-y -i {} -map 0:a:2 -vn -acodec pcm_s16le -ar 44100 -ac 2 {}", multi.display(), dir.join("multi_audio.wav").display())]);
        m.st.choice = TrackChoice::Each;
        let c = cmds(&m.build(&cx).unwrap());
        assert_eq!(c.len(), 3);
        assert!(c[1].contains("-map 0:a:1") && c[1].ends_with("multi_audio - Track 2.wav"), "{c:?}");

        // batch: default track, a.mov in b/ would also be a_audio.wav in one output folder -> a_audio_2.wav
        let mut m = ExtractMode::default();
        m.st.files = vec![a.to_string_lossy().into(), multi.to_string_lossy().into(), same.to_string_lossy().into()];
        m.st.suffix = "_audio".into();
        m.st.out_dir = d.clone();
        load_probes(&mut m);
        let plan = m.build(&cx).unwrap();
        let c = cmds(&plan);
        assert_eq!(c.len(), 3);
        assert_eq!(c[0], format!("-y -i {} -vn -acodec pcm_s16le -ar 48000 -ac 2 {}", a.display(), dir.join("a_audio.wav").display()));
        assert_eq!(c[1], format!("-y -i {} -vn -acodec pcm_s16le -ar 48000 -ac 2 {}", multi.display(), dir.join("multi_audio.wav").display()));
        assert_eq!(c[2], format!("-y -i {} -vn -acodec pcm_s16le -ar 48000 -ac 2 {}", same.display(), dir.join("a_audio_2.wav").display()));
        assert!(plan.jobs[2].warnings.iter().any(|w| w.contains("a_audio_2.wav")));
        assert!(plan.group.is_some());

        // batch: specific track 3 -> multi maps it; a.mp4 and a.mov have one track, so their only track
        m.st.choice = TrackChoice::Specific;
        m.st.track = 2;
        let plan = m.build(&cx).unwrap();
        let c = cmds(&plan);
        assert!(c[1].contains("-map 0:a:2"), "{c:?}");
        assert!(!c[0].contains("-map"), "{c:?}");

        // batch: specific track 3 on a file with 2 tracks -> default + note
        let two = make(&dir, "two.avi", 2);
        m.st.files = vec![multi.to_string_lossy().into(), two.to_string_lossy().into()];
        load_probes(&mut m);
        let plan = m.build(&cx).unwrap();
        let c = cmds(&plan);
        assert!(c[0].contains("-map 0:a:2"));
        assert!(!c[1].contains("-map"), "{c:?}");
        assert!(plan.notes.iter().any(|n| n.contains("two.avi has no track 3")), "{:?}", plan.notes);

        // batch: each track
        m.st.choice = TrackChoice::Each;
        let plan = m.build(&cx).unwrap();
        let outs: Vec<String> = plan.jobs.iter().map(|j| j.output.as_ref().unwrap().file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(outs, ["multi_audio - Track 1.wav", "multi_audio - Track 2.wav", "multi_audio - Track 3.wav", "two_audio - Track 1.wav", "two_audio - Track 2.wav"]);
        let _ = fb;
        let _ = std::fs::remove_dir_all(&dir);
    }
}

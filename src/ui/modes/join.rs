//! Join / stitch several files into one (concat demuxer or concat filter).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui::{self, RichText};
use serde::{Deserialize, Serialize};

use super::{default_audio, default_video, restore, Ctx, Mode, Plan};
use crate::ui::intake::{self, FileList};
use crate::ui::common::*;
use ffenc::cmd::common::{AudioEncode, VideoEncode};
use ffenc::cmd::join::{self, JoinInput, JoinMethod, JoinParams};
use ffenc::ffmpeg::probe;
use ffenc::ffmpeg::runner::JobSpec;
use ffenc::settings::Settings;
use crate::ui::option_tips;
use ffenc::util::{fmt_hms, is_video_accept, stem, ANY_VIDEO_EXTS};

const CONTAINERS: &[&str] = &["mp4", "mkv", "mov"];

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct State {
    files: Vec<String>,
    out_dir: String,
    out_name: String,
    last_auto: String,
    suffix: String,
    container: String,
    method: JoinMethod,
    chapters_per_file: bool,
    #[serde(default = "ffenc::cmd::common::missing_faststart")]
    faststart: bool,
    video: VideoEncode,
    audio: AudioEncode,
    /// Crop (each file) / watermark (re-encode join only, 1.1).
    picture: ffenc::cmd::picture::PictureSettings,
}

impl Default for State {
    fn default() -> Self {
        State {
            files: vec![],
            out_dir: String::new(),
            out_name: String::new(),
            last_auto: String::new(),
            suffix: "_joined".into(),
            container: "mp4".into(),
            method: JoinMethod::Copy,
            chapters_per_file: true,
            faststart: false,
            video: VideoEncode::default(),
            audio: AudioEncode::default(),
            picture: Default::default(),
        }
    }
}

enum Probe {
    Busy(Bg<Result<JoinInput, String>>),
    Done(Result<JoinInput, String>),
}

/// The finished probe of `f`, if there is one yet.
fn probed<'a>(probes: &'a HashMap<PathBuf, Probe>, f: &str) -> Option<&'a Result<JoinInput, String>> {
    match probes.get(Path::new(f)) {
        Some(Probe::Done(r)) => Some(r),
        _ => None,
    }
}

#[derive(Default)]
pub struct JoinMode {
    st: State,
    probes: HashMap<PathBuf, Probe>,
    pic: crate::ui::picture::PictureRt,
}

impl JoinMode {
        fn update_name(&mut self) {
        if let Some(f) = self.st.files.first() {
            let n = format!("{}{}.{}", stem(Path::new(f)), self.st.suffix, self.st.container);
            auto_name(&mut self.st.out_name, &mut self.st.last_auto, n);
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
                            Probe::Busy(Bg::spawn(cx.egui, move || probe::probe(&fp, &q).and_then(|i| JoinInput::from_info(&q, &i))))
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
    fn inputs(&self) -> Result<Vec<JoinInput>, String> {
        self.st
            .files
            .iter()
            .map(|f| match probed(&self.probes, f) {
                Some(Ok(i)) => Ok(i.clone()),
                Some(Err(e)) => Err(format!("{f}: {e}")),
                None => Err(format!("{}: still probing, try again in a moment", Path::new(f).file_name().unwrap_or_default().to_string_lossy())),
            })
            .collect()
    }
}

impl Mode for JoinMode {
    fn key(&self) -> &'static str {
        "join"
    }
    fn title(&self) -> &'static str {
        "Join / stitch files"
    }
    fn description(&self) -> &'static str {
        "Concatenate several files into one: lossless (concat demuxer) or re-encode (concat filter). Optional chapter per file."
    }
    fn needs_encoders(&self) -> bool {
        self.st.method == JoinMethod::Reencode
    }
    fn run_fields(&self) -> &'static [&'static str] {
        &["files", "out_name", "last_auto"]
    }
    fn ui(&mut self, ui: &mut egui::Ui, cx: &Ctx) {
        self.poll(cx);
        if self.st.out_name.trim().is_empty() && !self.st.files.is_empty() {
            self.update_name();
        }
        let list = FileList::new("joinfiles", "Files (joined top to bottom)", ffenc::util::VIDEO_FILTER_NAME, ANY_VIDEO_EXTS, is_video_accept)
            .empty("Drop video files or a folder here, or use Add files…", "Files are added in natural name order (file2 before file10). Drag the dotted grip or use ⬆ ⬇ to reorder.")
            .start_dir(&cx.settings.input_folder)
            .reorderable("Oldest first");
        if list.show(ui, &mut self.st.files, |ui, f| {
            let input = probed(&self.probes, f);
            match input {
                Some(Ok(j)) => {
                    ui.label(RichText::new(fmt_hms(j.duration_s)).monospace().color(crate::ui::theme::c().ok));
                }
                Some(Err(e)) => {
                    ui.label(RichText::new("error").color(crate::ui::theme::c().err)).on_hover_text(e);
                }
                None => {
                    ui.spinner();
                }
            }
            intake::file_name(ui, f);
            if let Some(Ok(j)) = input {
                let mut d = vec![];
                if let Some(v) = &j.video {
                    d.push(format!("{} {}x{}{}", v.codec, v.width, v.height, v.fps.map(|f| format!(" {}fps", ffenc::util::fmt_num((f * 100.0).round() / 100.0))).unwrap_or_default()));
                }
                if let Some(a) = &j.audio {
                    d.push(format!("{} {}Hz {}ch", a.codec, a.sample_rate.unwrap_or(0), a.channels.unwrap_or(0)));
                } else {
                    d.push("no audio".into());
                }
                hint(ui, d.join(" · "));
            }
        }) {
            self.update_name();
        }

        // totals + compatibility
        let ready: Vec<JoinInput> = self.st.files.iter().filter_map(|f| probed(&self.probes, f).and_then(|r| r.as_ref().ok()).cloned()).collect();
        if !self.st.files.is_empty() {
            let pending = self.st.files.len() - ready.len();
            ui.label(format!(
                "{} file(s), total duration {}{}",
                self.st.files.len(),
                fmt_hms(join::total_duration(&ready)),
                if pending > 0 { format!(" ({pending} still probing or failed)") } else { String::new() }
            ));
        }
        let issues = join::compat_issues(&ready);
        if !issues.is_empty() {
            ui.horizontal_wrapped(|ui| {
                warn(ui, format!("The files are not identical in format ({} difference(s)) – a lossless join may fail or play badly.", issues.len()));
                if self.st.method == JoinMethod::Copy && ui.button("Switch to re-encode join").clicked() {
                    self.st.method = JoinMethod::Reencode;
                }
            });
            crate::ui::layout::section(ui, "join.differences", egui::CollapsingHeader::new("Show differences"), false, |ui| {
                for i in &issues {
                    hint(ui, i);
                }
            });
        } else if ready.len() >= 2 && ready.len() == self.st.files.len() {
            ui.label(RichText::new("✔ All files share codecs, resolution, frame rate and audio format – lossless join is safe.").small().color(crate::ui::theme::c().ok));
        }

        section(ui, "Method");
        for m in [JoinMethod::Copy, JoinMethod::Reencode] {
            ui.radio_value(&mut self.st.method, m, m.label());
        }
        if self.st.method == JoinMethod::Reencode {
            hint(ui, "Every file is scaled/padded to the first file's size and frame rate; audio is resampled to its rate (mono or stereo).");
            if ready.iter().any(|f| f.audio_tracks > 1) {
                warn(ui, "Some files have more than one audio track. Only the first track of each file will be in the joined file.");
            }
            section(ui, &crate::ui::codecs_ui::video_heading("Video", &self.st.video, &cx.ff_status()));
            let pic_srcs: Vec<crate::ui::picture::PicSource> = ready
                .iter()
                .filter_map(|f| f.video.as_ref().map(|v| crate::ui::picture::PicSource { path: f.path.clone(), width: v.width, height: v.height, duration: f.duration_s }))
                .collect();
            egui::Grid::new("joinv").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                crate::ui::codecs_ui::video_codec_ui(ui, "join", &mut self.st.video, None, &cx.ff_status());
                crate::ui::picture::watermark_row(ui, &mut self.st.picture.watermark, &mut self.pic);
                crate::ui::picture::crop_row(ui, &mut self.st.picture.crop, &pic_srcs, &mut self.pic);
            });
            if self.st.picture.watermark.enabled {
                hint(ui, "The watermark is placed on the joined picture (the first file's size, after cropping).");
            }
            crate::ui::picture::watermark_window(cx, "join", &mut self.st.picture, &pic_srcs[..pic_srcs.len().min(1)], &mut self.pic);
            crate::ui::picture::crop_window(cx, "join", &mut self.st.picture.crop, &pic_srcs, &mut self.pic);
            section(ui, "Audio");
            egui::Grid::new("joina").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| crate::ui::codecs_ui::audio_codec_ui(ui, "joina", &mut self.st.audio, false, &cx.ff_status()));
        }

        section(ui, "Chapters & output");
        let mut rename = false;
        egui::Grid::new("joino").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            crate::ui::common::row_label_tip(ui, "Chapters", option_tips::CHAPTERS_JOIN);
            ui.checkbox(&mut self.st.chapters_per_file, "One chapter per source file (titled with the file name)");
            ui.end_row();
            crate::ui::common::row_label_tip(ui, "Container", option_tips::CONTAINER);
            ui.horizontal(|ui| {
                for c in CONTAINERS {
                    rename |= ui.radio_value(&mut self.st.container, c.to_string(), *c).changed();
                }
            });
            ui.end_row();
            rename |= output_rows_sfx(ui, "join_out", &mut self.st.out_dir, &mut self.st.out_name, &mut self.st.suffix, &cx.settings.output_folder, &cx.settings.recent_folders);
            let mp4 = self.st.container != "mkv";
            faststart_ui(ui, &mut self.st.faststart, mp4);
        });
        if rename {
            // keep a typed name, but follow the container
            let n = self.st.out_name.trim().to_string();
            if !n.is_empty() && n != self.st.last_auto {
                self.st.out_name = format!("{}.{}", stem(Path::new(&n)), self.st.container);
            }
            self.update_name();
        }
    }
    fn build(&mut self, cx: &Ctx) -> Result<Plan, String> {
        if self.st.method == JoinMethod::Reencode {
            crate::ui::codecs_ui::check_available(cx, Some(&self.st.video), Some(&self.st.audio))?;
            ffenc::cmd::common::parse_output_fps(&self.st.video.output_fps)?;
        }
        if self.st.files.len() < 2 {
            return Err("Add at least two files to join.".into());
        }
        for f in &self.st.files {
            if !Path::new(f).is_file() {
                return Err(format!("File not found: {f}"));
            }
        }
        let inputs = self.inputs()?;
        let mut name = self.st.out_name.trim().to_string();
        if !CONTAINERS.contains(&ffenc::util::ext_lower(Path::new(&name)).as_str()) {
            name = format!("{}.{}", stem(Path::new(&name)), self.st.container);
        }
        let dir = if self.st.out_dir.trim().is_empty() { Path::new(&self.st.files[0]).parent().map(s).unwrap_or_default() } else { self.st.out_dir.clone() };
        let output = check_output(&dir, &name)?;
        let mut audio = self.st.audio.clone();
        audio.source_sample_rate = inputs.iter().find_map(|inp| inp.audio.as_ref().and_then(|au| au.sample_rate));
        audio.source_channels = inputs.iter().filter_map(|inp| inp.audio.as_ref().and_then(|au| au.channels)).max();
        let pr = JoinParams {
            inputs,
            output: output.clone(),
            method: self.st.method,
            chapters_per_file: self.st.chapters_per_file,
            video: self.st.video.clone(),
            audio,
            faststart: self.st.faststart,
            list_file: join::temp_list_path(),
            chapter_file: ffenc::cmd::chapters::temp_chapter_path(),
            picture: if self.st.method == JoinMethod::Reencode { self.st.picture.clone() } else { Default::default() },
            wm_image_size: self.pic.image_size(&self.st.picture.watermark),
        };
        if self.st.method == JoinMethod::Reencode {
            crate::ui::picture::check_image(&self.st.picture)?;
        }
        let cmd = join::build(&pr)?;
        Ok(Plan {
            jobs: vec![JobSpec::new(format!("Join {} files -> {name}", pr.inputs.len()), cmd, output.clone(), log_path_for(&output), Some(pr.output_duration()))],
            ..Default::default()
        })
    }
    fn on_drop(&mut self, paths: &[PathBuf], _cx: &Ctx) {
        // folders were already expanded (natural order); several loose files come in
        // Explorer's order, which is not reliable – sort those naturally too
        if intake::add_dropped(&mut self.st.files, paths, is_video_accept) {
            self.update_name();
        }
    }
    fn save(&self) -> serde_json::Value {
        serde_json::to_value(&self.st).unwrap_or_default()
    }
    fn load(&mut self, v: &serde_json::Value, s: &Settings) {
        self.st = restore(v, State { out_dir: String::new(), video: default_video(s), audio: default_audio(s), ..Default::default() });
        self.probes.clear();
        self.pic = Default::default();
    }

    fn conflict_warnings(&self) -> Vec<ffenc::cmd::conflicts::Conflict> {
        let out = PathBuf::from(self.st.out_dir.trim()).join(self.st.out_name.trim());
        ffenc::cmd::conflicts::detect(&super::media_choices(&self.st.video, &self.st.audio, &self.st.container, &self.st.out_name, &self.st.last_auto, out, false, None))
    }

    fn apply_conflict_fix(&mut self, kind: ffenc::cmd::conflicts::ConflictKind) {
        let out = PathBuf::from(self.st.out_dir.trim()).join(self.st.out_name.trim());
        super::apply_media_fix(kind, &mut self.st.video, &mut self.st.audio, &mut self.st.container, &mut self.st.out_name, &mut self.st.last_auto, out, None);
    }
}

//! Add or replace an audio track: copy the video, then add the new audio after the original
//! tracks, or use it instead of them.

use std::path::PathBuf;

use eframe::egui;
use serde::{Deserialize, Serialize};

use super::{default_audio, restore, Ctx, Mode, Plan};
use crate::ui::common::*;
use ffenc::cmd::audio_track::{self, AudioTrackMode, AudioTrackParams};
use ffenc::cmd::common::AudioEncode;
use ffenc::cmd::reencode::is_mp4_like;
use ffenc::ffmpeg::runner::JobSpec;
use ffenc::settings::Settings;
use ffenc::util::{stem, ANY_AUDIO_EXTS, VIDEO_EXTS};

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct State {
    video: String,
    audio_file: String,
    out_dir: String,
    out_name: String,
    last_auto: String,
    #[serde(default = "sfx")]
    suffix: String,
    mode: AudioTrackMode,
    /// Empty: the "Added audio track name" from Settings when keeping, no name when replacing.
    title: String,
    audio: AudioEncode,
    faststart: bool,
}
impl State {
    fn from_settings(s: &Settings) -> Self {
        State {
            video: String::new(),
            audio_file: String::new(),
            out_dir: String::new(),
            out_name: String::new(),
            last_auto: String::new(),
            suffix: sfx(),
            mode: AudioTrackMode::Keep,
            title: String::new(),
            audio: default_audio(s),
            faststart: false,
        }
    }
}
impl Default for State {
    fn default() -> Self {
        Self::from_settings(&Settings::default())
    }
}

#[derive(Default)]
pub struct AudioTrackModeUi {
    st: State,
    vprobe: ProbeSlot,
    aprobe: ProbeSlot,
}

fn sfx() -> String {
    "_new_audio".into()
}

fn set_video(st: &mut State, p: &std::path::Path) {
    st.video = s(p);
    auto_name(&mut st.out_name, &mut st.last_auto, format!("{}{}.mp4", stem(p), st.suffix));
}

impl AudioTrackModeUi {
    /// Length warning from what ffprobe says about the two files.
    fn length_warning(&self) -> Option<String> {
        let v = self.vprobe.info()?.duration();
        let a = self.aprobe.info()?.any_duration();
        audio_track::length_warning(self.st.mode, v, a)
    }
}

impl Mode for AudioTrackModeUi {
    fn key(&self) -> &'static str {
        "audio_track"
    }
    fn title(&self) -> &'static str {
        "Add or Replace Audio Track"
    }
    fn description(&self) -> &'static str {
        "Copy the video and add an audio file as a new AAC track after the original audio, or replace the original audio with it."
    }
    fn run_fields(&self) -> &'static [&'static str] {
        &["video", "audio_file", "out_name", "last_auto"]
    }
    fn ui(&mut self, ui: &mut egui::Ui, cx: &Ctx) {
        self.vprobe.update(cx.egui, cx.ffprobe, &self.st.video);
        self.aprobe.update(cx.egui, cx.ffprobe, &self.st.audio_file);
        let st = &mut self.st;
        egui::Grid::new("m3").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            if path_row(ui, "Video", &mut st.video, Pick::File(ffenc::util::VIDEO_FILTER_NAME, VIDEO_EXTS), &cx.settings.input_folder) {
                let p = PathBuf::from(st.video.trim());
                set_video(st, &p);
            }
            ui.label("");
            self.vprobe.status_ui(ui, describe_video);
            ui.end_row();
            path_row(ui, "New audio", &mut st.audio_file, Pick::File("Audio", ANY_AUDIO_EXTS), &cx.settings.input_folder);
            ui.label("");
            self.aprobe.status_ui(ui, describe_audio);
            ui.end_row();
            crate::ui::common::row_label(ui, "Original audio");
            ui.horizontal(|ui| {
                ui.radio_value(&mut st.mode, AudioTrackMode::Keep, "Keep the original audio tracks")
                    .on_hover_text("The new audio is added as another track, after the ones the video already has.");
                ui.radio_value(&mut st.mode, AudioTrackMode::Replace, "Replace them")
                    .on_hover_text("The new audio is the only audio track in the output.");
            });
            ui.end_row();
            if output_rows_sfx(ui, "atk_out", &mut st.out_dir, &mut st.out_name, &mut st.suffix, &cx.settings.output_folder, &cx.settings.recent_folders) && !st.video.trim().is_empty() {
                let p = PathBuf::from(st.video.trim());
                set_video(st, &p);
            }
            crate::ui::common::row_label(ui, "Track name");
            let hint_text = match st.mode {
                AudioTrackMode::Keep => cx.settings.commentary_name.as_str(),
                AudioTrackMode::Replace => "(no name)",
            };
            ui.add(egui::TextEdit::singleline(&mut st.title).hint_text(hint_text).desired_width(240.0));
            ui.end_row();
            audio_encode_ui(ui, "atk_ae", &mut st.audio);
            faststart_ui(ui, &mut st.faststart, is_mp4_like(&PathBuf::from(&st.out_name)));
        });
        if audio_track::is_lossy(std::path::Path::new(self.st.audio_file.trim())) {
            hint(ui, audio_track::LOSSY_NOTE);
        }
        if let Some(w) = self.length_warning() {
            warn(ui, w);
        }
    }
    fn build(&mut self, cx: &Ctx) -> Result<Plan, String> {
        let st = &self.st;
        let video = check_video_input(&st.video, "input video")?;
        let audio_file = check_input(&st.audio_file, ANY_AUDIO_EXTS, "new audio")?;
        let vinfo = self.vprobe.require("Video")?;
        let ainfo = self.aprobe.require("New audio")?;
        audio_check(ainfo)?;
        let out_dir = output_dir_or_source(&st.out_dir, &st.video);
        let output = check_output(&out_dir, &st.out_name)?;
        if same_file(&video, &output) {
            return Err("Output must be different from the input.".into());
        }
        let mut audio = st.audio.clone();
        crate::ui::codecs_ui::apply_source_audio(&mut audio, Some(ainfo));
        let title = match (st.title.trim(), st.mode) {
            ("", AudioTrackMode::Keep) => cx.settings.commentary_name.clone(),
            (t, _) => t.to_string(),
        };
        let pr = AudioTrackParams {
            video,
            audio_file,
            output: output.clone(),
            mode: st.mode,
            title,
            audio,
            faststart: st.faststart,
            original_audio_count: vinfo.audio_count(),
            video_duration: vinfo.duration(),
            audio_duration: ainfo.any_duration(),
        };
        let cmd = audio_track::build(&pr)?;
        let what = match st.mode {
            AudioTrackMode::Keep => "Add audio track",
            AudioTrackMode::Replace => "Replace audio",
        };
        Ok(Plan {
            jobs: vec![JobSpec::new(format!("{what} -> {}", st.out_name), cmd, output.clone(), log_path_for(&output), vinfo.duration())],
            ..Default::default()
        })
    }
    fn on_drop(&mut self, paths: &[PathBuf], _cx: &Ctx) {
        if let Some(p) = first_video(paths) {
            set_video(&mut self.st, p);
        }
        if let Some(p) = first_with_ext(paths, ANY_AUDIO_EXTS) {
            self.st.audio_file = s(p);
        }
    }
    fn save(&self) -> serde_json::Value {
        serde_json::to_value(&self.st).unwrap_or_default()
    }
    fn load(&mut self, v: &serde_json::Value, s: &Settings) {
        self.st = restore(v, State::from_settings(s));
        self.vprobe = ProbeSlot::default();
        self.aprobe = ProbeSlot::default();
    }
}

/// The new audio file needs an audio stream (any format FFmpeg can read).
fn audio_check(i: &ffenc::ffmpeg::probe::MediaInfo) -> Result<(), String> {
    i.of_type("audio").next().map(|_| ()).ok_or_else(|| "No audio found in the new audio file.".to_string())
}

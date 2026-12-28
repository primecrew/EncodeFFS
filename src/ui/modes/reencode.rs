//! Mode 1 – re-encode a single video.

use std::path::PathBuf;

use eframe::egui;
use serde::{Deserialize, Serialize};

use super::{default_audio, default_video, migrate_source_range, restore, Ctx, Mode, Plan};
use crate::ui::intake::DropFile;
use crate::ui::common::*;
use ffenc::cmd::chapters::{self, ChapterMode, ManualChapter};
use crate::ui::chapter_creator::{ChapterCreator, Source, Spec};
use crate::ui::option_tips;
use ffenc::cmd::common::*;
use ffenc::cmd::reencode::{self, ReencodeParams};
use ffenc::ffmpeg::runner::JobSpec;
use ffenc::settings::Settings;
use ffenc::util::stem;

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct State {
    input: String,
    out_dir: String,
    out_name: String,
    last_auto: String,
    #[serde(default = "sfx")]
    suffix: String,
    /// "auto" = .mkv for .mkv input, else .mp4 (script behaviour)
    #[serde(default = "auto_container")]
    container: String,
    override_duration: bool,
    duration: f64,
    trim_start: f64,
    trim_end_at: f64,
    resize: bool,
    resize_height: u32,
    /// What to do with a full-range file (Ask = no choice yet). Older saves had a range_convert checkbox; see load().
    source_range: SourceRange,
    /// None = tick Deinterlace only when ffprobe finds interlaced video; Some = the user's own choice.
    deinterlace_choice: Option<bool>,
    /// Older saves: the box that was on by default, and "Deinterlace anyway" (read once, see load()).
    #[serde(skip_serializing)]
    deinterlace: Option<bool>,
    #[serde(skip_serializing)]
    deinterlace_anyway: Option<bool>,
    chapter_mode: ChapterMode,
    chapter_interval_min: f64,
    manual: Vec<ManualChapter>,
    /// With chapters off: create chapters every interval when the input has none.
    auto_chapters_if_none: bool,
    passthrough: Passthrough,
    video: VideoEncode,
    audio: AudioEncode,
    faststart: bool,
    /// Crop / watermark (1.1).
    picture: ffenc::cmd::picture::PictureSettings,
}

fn sfx() -> String {
    "_encoded".into()
}
fn auto_container() -> String {
    "auto".into()
}

impl State {
    fn regen_name(&mut self) {
        if self.input.trim().is_empty() {
            return;
        }
        let p = PathBuf::from(self.input.trim());
        let ext = if self.container == "auto" { reencode::default_output_ext(&p).to_string() } else { self.container.clone() };
        auto_name(&mut self.out_name, &mut self.last_auto, format!("{}{}.{}", stem(&p), self.suffix, ext));
    }

    fn from_settings(s: &Settings) -> Self {
        State {
            input: String::new(),
            out_dir: String::new(),
            out_name: String::new(),
            last_auto: String::new(),
            suffix: sfx(),
            container: auto_container(),
            override_duration: false,
            duration: 0.0,
            trim_start: s.trim_start,
            trim_end_at: s.trim_end_at,
            resize: false,
            resize_height: 720,
            source_range: SourceRange::Ask,
            deinterlace_choice: None,
            deinterlace: None,
            deinterlace_anyway: None,
            chapter_mode: ChapterMode::Off,
            chapter_interval_min: s.chapter_interval_min,
            manual: vec![],
            auto_chapters_if_none: false,
            passthrough: Passthrough::None,
            video: default_video(s),
            audio: default_audio(s),
            faststart: false,
            picture: Default::default(),
        }
    }
}

impl Default for State {
    fn default() -> Self {
        Self::from_settings(&Settings::default())
    }
}

#[derive(Default)]
pub struct ReencodeMode {
    st: State,
    probe: ProbeSlot,
    creator: ChapterCreator,
    pic: crate::ui::picture::PictureRt,
}

impl Mode for ReencodeMode {
    fn key(&self) -> &'static str {
        "reencode"
    }
    fn title(&self) -> &'static str {
        "Re-encode video"
    }
    fn description(&self) -> &'static str {
        "H.264 (or HEVC / AV1) + AAC (or AC3 / copy) with trim, resize, chapters, passthrough, gain/compressor and deinterlacing."
    }
    fn run_fields(&self) -> &'static [&'static str] {
        &["input", "out_name", "last_auto", "override_duration", "duration"]
    }

    fn ui(&mut self, ui: &mut egui::Ui, cx: &Ctx) {
        let st = &mut self.st;
        if self.probe.update(cx.egui, cx.ffprobe, &st.input) {
            if let Some(Ok(v)) = self.probe.info().map(|i| i.video_summary()) {
                st.duration = v.duration_s;
            }
        }
        let summary = self.probe.info().and_then(|i| i.video_summary().ok());
        let pic_srcs: Vec<crate::ui::picture::PicSource> = self.probe.info().and_then(|i| crate::ui::picture::PicSource::from_info(std::path::Path::new(st.input.trim()), i)).into_iter().collect();
        let probe = &self.probe;
        if DropFile::video("input", "Input video")
            .hint("MP4, MKV, MOV and other videos. You can also drop a video anywhere on the window.")
            .start_dir(&cx.settings.input_folder)
            .show(ui, &mut st.input, |ui| probe.status_ui(ui, describe_video))
        {
            st.regen_name();
        }
        egui::Grid::new("m1").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {

            // right under the file: it is about what this file says, and it is the one thing that can stop Run
            if st.passthrough.encodes_video() {
                let view = self.probe.info().map(|i| range_view(st.source_range, i.video_range_detected())).unwrap_or_default();
                source_range_ui(ui, "m1", &mut st.source_range, &view);
            }

            crate::ui::common::row_label_tip(ui, "Duration", "Length used for progress and automatic chapters. Override it only when ffprobe reports a wrong duration. Type seconds, mm:ss or hh:mm:ss.");
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut st.override_duration, "Override ffprobe duration");
                if st.override_duration {
                    crate::ui::common::time_field(ui, "m1_dur", "Duration", &mut st.duration, 0.0..=1.0e7);
                }
            });
            ui.end_row();

            let dur = if st.override_duration { Some(st.duration) } else { summary.as_ref().map(|s| s.duration_s) };
            let _ = crate::ui::common::trim_rows(ui, ("m1_ts", "m1_te"), &mut st.trim_start, &mut st.trim_end_at, dur.filter(|d| *d > 0.0));

            if output_rows_sfx(ui, "re_out", &mut st.out_dir, &mut st.out_name, &mut st.suffix, &cx.settings.output_folder, &cx.settings.recent_folders) {
                st.regen_name();
            }
            crate::ui::common::row_label_tip(ui, "Container", option_tips::CONTAINER);
            let before = st.container.clone();
            egui::ComboBox::from_id_salt("m1_cont").selected_text(st.container.clone()).show_ui(ui, |ui| {
                for c in ["auto", "mp4", "mkv", "mov"] {
                    ui.selectable_value(&mut st.container, c.to_string(), if c == "auto" { "auto (MKV in -> MKV, else MP4)" } else { c });
                }
            });
            if before != st.container {
                st.regen_name();
            }
            ui.end_row();
            passthrough_ui(ui, "m1_pt", &mut st.passthrough);
        });

        if st.passthrough.encodes_video() {
            section(ui, &crate::ui::codecs_ui::video_heading("Video", &st.video, &cx.ff_status()));
            let pix = crate::ui::codecs_ui::source_pix_fmt(self.probe.info());
            egui::Grid::new("m1v").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                crate::ui::codecs_ui::video_codec_ui(ui, "m1", &mut st.video, pix.as_deref(), &cx.ff_status().with_height(crate::ui::codecs_ui::source_height(self.probe.info())));
                crate::ui::common::row_label_tip(ui, "Resize", option_tips::RESIZE);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut st.resize, "New vertical resolution");
                    if st.resize {
                        num_u32(ui, &mut st.resize_height, 1..=4320, " px");
                        for h in [480, 720, 1080, 1440, 2160] {
                            if ui.small_button(h.to_string()).clicked() {
                                st.resize_height = h;
                            }
                        }
                        if let Some(s) = &summary {
                            resize_result_hint(ui, s.width, s.height, s.sar, s.dar, st.resize_height);
                        }
                    }
                });
                ui.end_row();
                let found = self.probe.info().and_then(|i| i.video_summary().ok()).map(|v| (v.interlaced, interlace_found(v.field_order.as_deref(), v.interlaced_by_scan)));
                deinterlace_auto_ui(ui, &mut st.deinterlace_choice, found);
                crate::ui::picture::watermark_row(ui, &mut st.picture.watermark, &mut self.pic);
                crate::ui::picture::crop_row(ui, &mut st.picture.crop, &pic_srcs, &mut self.pic);
            });
        } else if summary.as_ref().map(|s| s.interlaced).unwrap_or(false) {
            warn(ui, "Input is interlaced, but video passthrough is selected, so no deinterlacing will be applied.");
        }
        if st.passthrough.encodes_video() {
            crate::ui::picture::watermark_window(cx, "m1", &mut st.picture, &pic_srcs, &mut self.pic);
            crate::ui::picture::crop_window(cx, "m1", &mut st.picture.crop, &pic_srcs, &mut self.pic);
        }

        if !st.passthrough.encodes_audio() {
            crate::ui::common::audio_copied_ui(ui, "m1a", &mut st.audio);
        }
        if st.passthrough.encodes_audio() {
            section(ui, "Audio");
            egui::Grid::new("m1a").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                crate::ui::codecs_ui::audio_codec_ui(ui, "m1a", &mut st.audio, true, &cx.ff_status().with_height(crate::ui::codecs_ui::source_height(self.probe.info())));
            });
            if summary.as_ref().map(|s| s.audio_count > 1).unwrap_or(false) && st.audio.filter_chain().is_some() {
                hint(ui, "Gain/compressor is applied to every audio track separately.");
            }
        }

        section(ui, "Chapters & output");
        let full = if st.override_duration { Some(st.duration) } else { summary.as_ref().map(|v| v.duration_s) };
        let src = Source {
            info: self.probe.info(),
            probing: self.probe.busy(),
            out_dur: full.map(|d| reencode::trimmed_output_duration(d, st.trim_start, st.trim_end_at)),
            trim_start: st.trim_start,
            batch_note: None,
            path: Some(st.input.as_str()),
        };
        let creator = &mut self.creator;
        egui::Grid::new("m1c").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            let mut spec = Spec { mode: &mut st.chapter_mode, interval_min: &mut st.chapter_interval_min, manual: &mut st.manual, auto_if_none: &mut st.auto_chapters_if_none };
            creator.grid_rows(ui, "m1", &mut spec, &src);
            let mp4 = reencode::is_mp4_like(&PathBuf::from(&st.out_name));
            faststart_ui(ui, &mut st.faststart, mp4);
        });
    }

    fn build(&mut self, cx: &Ctx) -> Result<Plan, String> {
        let st = &self.st;
        let input = check_video_input(&st.input, "input video")?;
        if st.passthrough.encodes_video() {
            ffenc::cmd::common::parse_output_fps(&st.video.output_fps)?;
        }
        let info = self.probe.require("Input video")?;
        let v = info.video_summary()?;
        let out_dir = output_dir_or_source(&st.out_dir, &st.input);
        let output = check_output(&out_dir, &st.out_name)?;
        if same_file(&input, &output) {
            return Err("Output must be different from the input.".into());
        }
        let duration = if st.override_duration { st.duration } else { v.duration_s };
        if reencode::trim_end_not_after_start(st.trim_start, st.trim_end_at) {
            return Err(reencode::trim_end_not_after_start_error(st.trim_start, st.trim_end_at));
        }
        let out_dur = reencode::trimmed_output_duration(duration, st.trim_start, st.trim_end_at);
        let (picture, pic_warnings) = if st.passthrough.encodes_video() { crate::ui::picture::resolve_for(&st.picture, &self.pic, v.width, v.height)? } else { Default::default() };
        let (cw, ch) = picture.cropped_size(v.width, v.height);
        let resize = if st.resize && st.passthrough.encodes_video() {
            let cropped = (cw, ch) != (v.width, v.height);
            Some(resize_to(cw, ch, v.sar, if cropped { None } else { v.dar }, st.resize_height)?)
        } else { None };
        let mode = if st.chapter_mode == ChapterMode::Off && st.auto_chapters_if_none && !info.has_chapters() { ChapterMode::Auto } else { st.chapter_mode };
        if mode != ChapterMode::Off && out_dur <= 0.0 {
            return Err("Start At is at or past the end of the video".into());
        }
        let chapters = chapters::chapter_input(out_dur, mode, st.chapter_interval_min * 60.0, &st.manual)?;
        crate::ui::codecs_ui::check_available(cx, st.passthrough.encodes_video().then_some(&st.video), st.passthrough.encodes_audio().then_some(&st.audio))?;
        let mut audio = st.audio.clone();
        crate::ui::codecs_ui::apply_source_audio(&mut audio, Some(info));
        let range_decision = decide_range(st.source_range, info.video_range_detected());
        if st.passthrough.encodes_video() && range_decision.needs_choice {
            return Err("This video is full range (0–255). Choose a Source range option first: Convert to TV range, Keep full range or Keep TV range as is.".into());
        }
        let pr = ReencodeParams {
            input: input.clone(),
            output: output.clone(),
            duration_s: duration,
            trim_start: st.trim_start,
            trim_end_at: st.trim_end_at,
            passthrough: st.passthrough,
            video: st.video.clone(),
            audio,
            range: if st.passthrough.encodes_video() { range_decision.action } else { RangeAction::None },
            resize,
            deinterlace: deinterlace_wanted(st.deinterlace_choice, v.interlaced),
            chapters,
            faststart: st.faststart,
            subtitle_streams: info.subtitle_refs(),
            has_attachments: info.has_attachments(),
            picture,
        };
        let mut cmd = reencode::build(&pr)?;
        cmd.warnings.extend(pic_warnings);
        if mode != st.chapter_mode {
            cmd.warnings.push("The input has no chapters: creating them automatically.".into());
        }
        if mode != ChapterMode::Off && pr.chapters.is_none() {
            cmd.warnings.push("No chapters generated.".into());
        }
        if let Some((_, text)) = &pr.chapters {
            cmd.warnings.push(format!("Chapters:\n{}", text.trim_end()));
        }
        let mut notes = vec![];
        if st.passthrough.encodes_video() {
            notes.push(format!("Source range: {}", range_decision.note));
        }
        Ok(Plan {
            notes,
            jobs: vec![JobSpec::new(
                format!("Re-encode {}", input.file_name().unwrap_or_default().to_string_lossy()),
                cmd,
                output.clone(),
                log_path_for(&output),
                Some(pr.output_duration()),
            )],
            ..Default::default()
        })
    }

    fn on_drop(&mut self, paths: &[PathBuf], _cx: &Ctx) {
        if let Some(p) = first_video(paths) {
            self.st.input = s(p);
            self.st.regen_name();
        }
    }

    fn save(&self) -> serde_json::Value {
        serde_json::to_value(&self.st).unwrap_or_default()
    }

    fn load(&mut self, v: &serde_json::Value, s: &Settings) {
        self.st = restore(v, State::from_settings(s));
        self.st.source_range = migrate_source_range(v, self.st.source_range);
        if self.st.deinterlace_choice.is_none() {
            self.st.deinterlace_choice = legacy_deinterlace_choice(self.st.deinterlace, self.st.deinterlace_anyway);
        }
        self.st.deinterlace = None;
        self.st.deinterlace_anyway = None;
        self.probe = ProbeSlot::default();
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

    fn run_blocker(&self) -> Option<String> {
        let det = self.probe.info()?.video_range_detected();
        (self.st.passthrough.encodes_video() && decide_range(self.st.source_range, det).needs_choice)
            .then(|| "This video is full range (0–255). Choose a Source range option first: Convert to TV range, Keep full range or Keep TV range as is.".to_string())
    }
}

#[cfg(test)]
mod source_range_tests {
    use super::*;

    fn loaded_mode(j: &str) -> ReencodeMode {
        let mut m = ReencodeMode::default();
        m.load(&serde_json::from_str(j).unwrap(), &Settings::default());
        m
    }
    fn loaded(j: &str) -> SourceRange {
        loaded_mode(j).st.source_range
    }

    #[test]
    fn old_saves_load_and_new_ones_round_trip() {
        assert_eq!(State::default().source_range, SourceRange::Ask);
        assert_eq!(loaded(r#"{"crf_unused": 1}"#), SourceRange::Ask, "no field: no choice");
        assert_eq!(loaded(r#"{"range_convert": false}"#), SourceRange::Ask, "old unticked box: no choice");
        assert_eq!(loaded(r#"{"range_convert": true}"#), SourceRange::ConvertTv, "old ticked box keeps converting");
        assert_eq!(loaded(r#"{"range_convert": true, "source_range": "KeepTv"}"#), SourceRange::KeepTv);
        // names written by the 1.5.1 test builds
        assert_eq!(loaded(r#"{"source_range": "Auto"}"#), SourceRange::Ask);
        assert_eq!(loaded(r#"{"source_range": "ConvertFull"}"#), SourceRange::ConvertTv);
        for r in [SourceRange::ConvertTv, SourceRange::KeepFull, SourceRange::KeepTv] {
            let mut m = ReencodeMode::default();
            m.st.source_range = r;
            let v = m.save();
            assert!(v.get("range_convert").is_none());
            let mut m2 = ReencodeMode::default();
            m2.load(&v, &Settings::default());
            assert_eq!(m2.st.source_range, r);
        }
    }

    #[test]
    fn deinterlace_follows_the_file_unless_a_saved_preset_says_otherwise() {
        // a fresh form and every preset saved before (box on by default, no "anyway") follow ffprobe
        assert_eq!(State::default().deinterlace_choice, None);
        assert_eq!(loaded_mode(r#"{"deinterlace": true, "deinterlace_anyway": false}"#).st.deinterlace_choice, None);
        assert_eq!(loaded_mode("null").st.deinterlace_choice, None);
        // a box that was cleared on purpose stays cleared; "anyway" stays on
        assert_eq!(loaded_mode(r#"{"deinterlace": false}"#).st.deinterlace_choice, Some(false));
        assert_eq!(loaded_mode(r#"{"deinterlace": true, "deinterlace_anyway": true}"#).st.deinterlace_choice, Some(true));
        // the new field round trips and the old keys are not written again
        let mut m = ReencodeMode::default();
        m.st.deinterlace_choice = Some(true);
        let v = m.save();
        assert_eq!(v["deinterlace_choice"], true);
        assert!(v.get("deinterlace").is_none() && v.get("deinterlace_anyway").is_none());
        assert_eq!(loaded_mode(&v.to_string()).st.deinterlace_choice, Some(true));
        let v = ReencodeMode::default().save();
        assert!(v["deinterlace_choice"].is_null());
        assert_eq!(loaded_mode(&v.to_string()).st.deinterlace_choice, None);
    }

    fn probed(range: &str, pix: &str) -> ffenc::ffmpeg::probe::MediaInfo {
        let j = format!(r#"{{"streams":[{{"index":0,"codec_type":"video","codec_name":"h264","width":1920,"height":1080,"pix_fmt":"{pix}","color_range":"{range}","avg_frame_rate":"60/1","field_order":"progressive"}}],"format":{{"duration":"10.0"}}}}"#);
        ffenc::ffmpeg::probe::parse_probe_json(&j).unwrap()
    }

    #[test]
    fn a_full_range_file_blocks_running_until_a_choice_is_made() {
        let mut m = ReencodeMode::default();
        assert!(m.run_blocker().is_none(), "nothing probed: no range step, nothing to ask");
        // a limited (TV) OBS file needs no pick
        m.probe.result = Some(Ok(probed("tv", "yuv420p")));
        assert!(m.run_blocker().is_none());
        // a full-range one waits for the user: nothing is pre-selected
        m.probe.result = Some(Ok(probed("pc", "yuv420p")));
        assert_eq!(m.st.source_range, SourceRange::Ask);
        assert!(m.run_blocker().unwrap().contains("full range"));
        for r in [SourceRange::ConvertTv, SourceRange::KeepFull, SourceRange::KeepTv] {
            m.st.source_range = r;
            assert!(m.run_blocker().is_none(), "{r:?}");
        }
        // video copy has no range step, so nothing to ask
        m.st.source_range = SourceRange::Ask;
        m.st.passthrough = Passthrough::Both;
        assert!(m.run_blocker().is_none());
    }

    #[test]
    fn the_row_reports_what_ffprobe_found() {
        let view = range_view(SourceRange::Ask, DetectedRange::Full);
        assert!(view.needs_choice && view.full);
        assert_eq!(view.status.as_deref(), Some("This video is Full range (0–255)"));
        let view = range_view(SourceRange::KeepFull, DetectedRange::Full);
        assert!(!view.needs_choice && view.full);
        let view = range_view(SourceRange::Ask, DetectedRange::Limited);
        assert!(!view.needs_choice && !view.full);
        assert_eq!(view.status.as_deref(), Some("This video is Limited (TV) range (16–235)"));
        assert_eq!(range_view(SourceRange::Ask, DetectedRange::UntaggedYuv).status.as_deref(), Some("Range not tagged – treated as TV range"));
    }
}

#[cfg(test)]
mod drop_tests {
    use super::*;

    /// A video dropped on the window ends up in the Input field, with and without the pointer over it
    /// (claim_drop first, then on_drop, as the window routes it).
    #[test]
    fn a_dropped_video_fills_the_input() {
        let dir = std::env::temp_dir().join(format!("ffenc_re_drop_{}", ffenc::util::unique_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("clip.mkv");
        std::fs::write(&clip, b"x").unwrap();
        let settings = Settings::default();
        let egui_ctx = egui::Context::default();
        let mut m = ReencodeMode::default();
        let frame = |m: &mut ReencodeMode, pointer: Option<egui::Pos2>, drop: Option<&std::path::Path>| {
            let mut raw = egui::RawInput::default();
            raw.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 900.0)));
            if let Some(p) = pointer {
                raw.events.push(egui::Event::PointerMoved(p));
            }
            let _ = egui_ctx.run(raw, |ctx| {
                let cx = Ctx { settings: &settings, ffprobe: None, egui: ctx, has_xfade: None, encoders: None, ff: None, managed_encoders: None, switch_to_managed: None, get_managed: None };
                if let Some(p) = drop {
                    let paths = vec![p.to_path_buf()];
                    match crate::ui::intake::claim_drop(ctx, &paths) {
                        Some(rest) => {
                            if !rest.is_empty() {
                                m.on_drop(&rest, &cx);
                            }
                        }
                        None => m.on_drop(&paths, &cx),
                    }
                }
                egui::CentralPanel::default().show(ctx, |ui| m.ui(ui, &cx));
            });
        };
        // no pointer position: the preset's on_drop takes it
        frame(&mut m, None, None);
        frame(&mut m, None, Some(&clip));
        assert_eq!(m.st.input, clip.to_string_lossy(), "dropped without a pointer position");
        // pointer over the top of the form (the Input video box)
        m.st.input.clear();
        let at = Some(egui::pos2(300.0, 60.0));
        for _ in 0..3 {
            frame(&mut m, at, None);
        }
        frame(&mut m, at, Some(&clip));
        frame(&mut m, at, None);
        assert_eq!(m.st.input, clip.to_string_lossy(), "dropped over the form");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod trim_length_tests {
    use super::*;

    #[test]
    fn old_saved_trim_end_loads_and_is_not_turned_into_a_length() {
        let mut m = ReencodeMode::default();
        m.load(&serde_json::json!({"trim_start": 5.0, "trim_end": 30.0, "suffix": "_old"}), &Settings::default());
        assert_eq!(m.st.trim_start, 5.0, "Trim 1 keeps its meaning");
        assert_eq!(m.st.trim_end_at, 0.0, "old From End is not a length");
        assert_eq!(m.st.suffix, "_old", "the rest of the old save still loads");
        let saved = m.save();
        assert!(saved.get("trim_end").is_none());
        assert_eq!(saved["trim_end_at"], serde_json::json!(0.0));
    }

    #[test]
    fn saved_1_5_9_trim_length_loads_and_end_at_stays_zero() {
        let mut m = ReencodeMode::default();
        m.load(&serde_json::json!({"trim_start": 5.0, "trim_length": 30.0, "suffix": "_159"}), &Settings::default());
        assert_eq!(m.st.trim_start, 5.0);
        assert_eq!(m.st.trim_end_at, 0.0, "a 1.5.9 length is not an End At time");
        assert_eq!(m.st.suffix, "_159");
        assert!(m.save().get("trim_length").is_none());
    }
}

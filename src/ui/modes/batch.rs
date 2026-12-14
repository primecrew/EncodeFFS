//! Mode 7 – batch re-encode every supported video in a folder.

use std::path::{Path, PathBuf};

use eframe::egui;
use serde::{Deserialize, Serialize};

use super::{default_audio, default_video, migrate_source_range, restore, Ctx, Mode, Plan};
use crate::ui::intake::Slot;
use crate::ui::common::*;
use crate::ui::option_tips;
use ffenc::cmd::batch::{self, BatchInput, BatchSettings};
use ffenc::ffmpeg::probe::{self, MediaInfo};
use ffenc::ffmpeg::runner::JobSpec;
use ffenc::settings::Settings;
use ffenc::util::{fmt_hms, has_ext, VIDEO_EXTS};

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
struct State {
    in_dir: String,
    out_dir: String,
    bs: BatchSettings,
}

struct Row {
    path: PathBuf,
    info: Result<MediaInfo, String>,
    include: bool,
}

#[derive(Default)]
pub struct BatchMode {
    st: State,
    rows: Vec<Row>,
    scanned_dir: String,
    scan: Option<Bg<Result<Vec<(PathBuf, Result<MediaInfo, String>)>, String>>>,
    pic: crate::ui::picture::PictureRt,
}

/// Supported video files in a folder, sorted by name (script: Get-VideoFilesInFolder).
pub fn list_videos(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("Cannot read {}: {e}", dir.display()))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_file() && has_ext(p, VIDEO_EXTS))
        .collect();
    v.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    Ok(v)
}

impl BatchMode {
    /// The included files that were probed, with what ffprobe found about each one's range.
    fn range_counts(&self) -> (usize, usize, usize, usize) {
        use ffenc::cmd::common::DetectedRange as D;
        let (mut full, mut tv, mut untagged, mut unknown) = (0, 0, 0, 0);
        for i in self.rows.iter().filter(|r| r.include).filter_map(|r| r.info.as_ref().ok()) {
            match i.video_range_detected() {
                d if d.is_full() => full += 1,
                D::Limited => tv += 1,
                D::UntaggedYuv => untagged += 1,
                _ => unknown += 1,
            }
        }
        (full, tv, untagged, unknown)
    }

    /// What the Source range row shows: what ffprobe found in the included files and what the
    /// choice does with them.
    fn range_view(&self) -> RangeView {
        use ffenc::cmd::common::SourceRange;
        let (full, tv, untagged, unknown) = self.range_counts();
        let n = full + tv + untagged + unknown;
        if n == 0 {
            return RangeView::default();
        }
        let mut parts = vec![];
        if full > 0 {
            parts.push(format!("{full} Full range (0–255)"));
        }
        if tv > 0 {
            parts.push(format!("{tv} Limited (TV) range (16–235)"));
        }
        if untagged > 0 {
            parts.push(format!("{untagged} not tagged (treated as TV range)"));
        }
        if unknown > 0 {
            parts.push(format!("{unknown} not checked"));
        }
        let status = if n == 1 { self.rows.iter().filter(|r| r.include).filter_map(|r| r.info.as_ref().ok()).next().map(|i| i.video_range_detected().status().to_string()).unwrap_or_default() } else { format!("{n} videos: {}", parts.join(", ")) };
        let choice = self.st.bs.source_range;
        let needs_choice = full > 0 && choice == SourceRange::Ask;
        // Convert to TV range also squeezes a file with no range label (it is treated as TV range otherwise)
        let untagged_converted = if choice == SourceRange::ConvertTv { untagged } else { 0 };
        let note = if needs_choice {
            Some((format!("{full} of the {n} videos are full range. Choose one thing to do with the full-range ones before running."), true))
        } else if full > 0 && choice != SourceRange::Ask {
            let what = match choice {
                SourceRange::ConvertTv => "converted to TV levels",
                SourceRange::KeepFull => "kept as full range and labelled full range",
                _ => "treated as TV range (dark scenes may look crushed)",
            };
            let rest = match (n > full, untagged_converted > 0) {
                (false, _) => String::new(),
                (true, true) => format!(" The {untagged_converted} video(s) with no range label are converted too, because you chose Convert; Limited ones are left as they are."),
                (true, false) => " The others are left as they are.".to_string(),
            };
            Some((format!("The {full} full-range video(s) are {what}.{rest}"), choice == SourceRange::KeepTv))
        } else if untagged_converted > 0 {
            Some((format!("The {untagged_converted} video(s) with no range label are converted to TV levels, because you chose Convert. Limited ones are left as they are."), false))
        } else {
            Some(("Nothing to choose: these videos are left as they are.".into(), false))
        };
        RangeView { status: Some(status), full: full > 0, needs_choice, note }
    }

    fn start_scan(&mut self, cx: &Ctx) {
        let Some(fp) = cx.ffprobe.map(|p| p.to_path_buf()) else {
            self.rows.clear();
            return;
        };
        let dir = PathBuf::from(self.st.in_dir.trim());
        self.scanned_dir = self.st.in_dir.clone();
        self.rows.clear();
        self.scan = Some(Bg::spawn(cx.egui, move || {
            let files = list_videos(&dir)?;
            Ok(files.into_iter().map(|f| {
                let r = probe::probe(&fp, &f);
                (f, r)
            }).collect())
        }));
    }
}

impl Mode for BatchMode {
    fn key(&self) -> &'static str {
        "batch"
    }
    fn title(&self) -> &'static str {
        "Batch re-encode folder"
    }
    fn description(&self) -> &'static str {
        "Re-encode every .mp4/.mkv/.avi/.mov/.avs in a folder with shared settings."
    }
    fn run_fields(&self) -> &'static [&'static str] {
        &["in_dir"]
    }
    fn ui(&mut self, ui: &mut egui::Ui, cx: &Ctx) {
        if let Some(t) = &self.scan {
            if let Some(r) = t.poll() {
                self.scan = None;
                match r {
                    Ok(list) => self.rows = list.into_iter().map(|(path, info)| Row { include: info.is_ok(), path, info }).collect(),
                    Err(e) => {
                        self.rows.clear();
                        self.scanned_dir = format!("ERROR: {e}");
                    }
                }
            }
        }
        let mut rescan = false;
        egui::Grid::new("m7").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            if Slot::folder("in_dir", "Input folder", &cx.settings.input_folder, &cx.settings.recent_folders).show(ui, &mut self.st.in_dir, |_| {}) {
                rescan = PathBuf::from(self.st.in_dir.trim()).is_dir();
            }
            ui.label("");
            ui.horizontal(|ui| {
                if ui.button("Scan folder").clicked() {
                    rescan = true;
                }
                if self.scan.is_some() {
                    ui.spinner();
                    ui.label("probing files…");
                } else if self.scanned_dir.starts_with("ERROR") {
                    ui.colored_label(crate::ui::theme::c().err, &self.scanned_dir);
                } else if !self.rows.is_empty() {
                    ui.label(format!("{} file(s), {} selected", self.rows.len(), self.rows.iter().filter(|r| r.include).count()));
                }
            });
            ui.end_row();
            folder_row(ui, "batch_out", "Output folder", &mut self.st.out_dir, &cx.settings.output_folder, &cx.settings.recent_folders, crate::ui::common::OUTPUT_BLANK_HINT);
        });
        if rescan {
            self.start_scan(cx);
        }
        if cx.ffprobe.is_none() {
            warn(ui, "FFprobe not found – set the FFmpeg folder in Settings.");
        }

        if !self.rows.is_empty() {
            crate::ui::layout::section(ui, "batch.files", egui::CollapsingHeader::new(format!("Files ({})", self.rows.len())), true, |ui| {
                egui::ScrollArea::vertical().max_height(180.0).id_salt("m7files").show(ui, |ui| {
                    egui::Grid::new("m7rows").striped(true).num_columns(3).show(ui, |ui| {
                        for r in &mut self.rows {
                            ui.add_enabled(r.info.is_ok(), egui::Checkbox::new(&mut r.include, r.path.file_name().unwrap_or_default().to_string_lossy()));
                            match r.info.as_ref().map_err(|e| e.clone()).and_then(|i| i.video_summary()) {
                                Ok(v) => {
                                    let ch = r.info.as_ref().map(|i| i.chapters.len()).unwrap_or(0);
                                    let ch = if ch == 0 { "no chapters".to_string() } else { format!("{ch} chapters") };
                                    ui.label(format!("{} · {}x{} · {} audio · {ch}", fmt_hms(v.duration_s), v.width, v.height, v.audio_count));
                                    if v.interlaced {
                                        let msg = if v.interlaced_by_scan {
                                            "interlaced (detected by frame scan)".into()
                                        } else {
                                            format!("interlaced ({})", v.field_order.unwrap_or_default())
                                        };
                                        ui.colored_label(crate::ui::theme::c().warn, msg);
                                    } else {
                                        ui.label("");
                                    }
                                }
                                Err(e) => {
                                    ui.colored_label(crate::ui::theme::c().err, e);
                                    ui.label("");
                                }
                            }
                            ui.end_row();
                        }
                    });
                });
            });
        }

        let without = self.rows.iter().filter(|r| r.include && r.info.as_ref().map(|i| !i.has_chapters()).unwrap_or(false)).count();
        let range_view = self.range_view();
        let pic_srcs: Vec<crate::ui::picture::PicSource> = self.rows.iter().filter(|r| r.include).filter_map(|r| r.info.as_ref().ok().and_then(|i| crate::ui::picture::PicSource::from_info(&r.path, i))).collect();
        let bs = &mut self.st.bs;
        let any_interlaced = self.rows.iter().any(|r| r.include && r.info.as_ref().ok().and_then(|i| i.video_summary().ok()).map(|v| v.interlaced).unwrap_or(false));
        if bs.passthrough.encodes_video() {
            // right under the file list: it is about what those files say, and it is the one thing that can stop Run
            egui::Grid::new("m7r").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                source_range_ui(ui, "m7", &mut bs.source_range, &range_view);
            });
        }
        section(ui, "Shared settings");
        egui::Grid::new("m7s").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            crate::ui::common::row_label_tip(ui, "Container", option_tips::CONTAINER);
            ui.horizontal(|ui| {
                ui.radio_value(&mut bs.container, "mp4".to_string(), "MP4");
                ui.radio_value(&mut bs.container, "mkv".to_string(), "MKV");
            });
            ui.end_row();
            crate::ui::common::row_label(ui, "Name suffix");
            ui.text_edit_singleline(&mut bs.suffix);
            ui.end_row();
            let _ = crate::ui::common::trim_rows(ui, ("m7_ts", "m7_te"), &mut bs.trim_start, &mut bs.trim_end, None);
            passthrough_ui(ui, "m7_pt", &mut bs.passthrough);
            crate::ui::common::row_label_tip(ui, "Chapters", option_tips::CHAPTERS_BATCH);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut bs.auto_chapters_if_none, "Create chapters for files without any, every");
                    ui.add_enabled_ui(bs.auto_chapters_if_none, |ui| num_f64(ui, &mut bs.chapter_interval_min, 0.1..=600.0, 0.1, " min"));
                });
                if !self.rows.is_empty() {
                    hint(ui, format!("{without} selected file(s) have no chapters; files with chapters keep theirs."));
                }
            });
            ui.end_row();
        });
        if bs.passthrough.encodes_video() {
            section(ui, &crate::ui::codecs_ui::video_heading("Video", &bs.video, &cx.ff_status()));
            egui::Grid::new("m7v").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                crate::ui::codecs_ui::video_codec_ui(ui, "m7", &mut bs.video, None, &cx.ff_status());
                let found = (!self.rows.is_empty()).then(|| {
                    let n = self.rows.iter().filter(|r| r.include && r.info.is_ok()).count();
                    let il = self.rows.iter().filter(|r| r.include).filter_map(|r| r.info.as_ref().ok()).filter(|i| i.video_summary().map(|v| v.interlaced).unwrap_or(false)).count();
                    (il > 0, interlaced_found_line(il, n))
                });
                deinterlace_auto_ui(ui, &mut bs.deinterlace_choice, found);
                crate::ui::picture::watermark_row(ui, &mut bs.picture.watermark, &mut self.pic);
                crate::ui::picture::crop_row(ui, &mut bs.picture.crop, &pic_srcs, &mut self.pic);
            });
            crate::ui::picture::watermark_window(cx, "m7", &mut bs.picture, &pic_srcs, &mut self.pic);
            crate::ui::picture::crop_window(cx, "m7", &mut bs.picture.crop, &pic_srcs, &mut self.pic);
        } else if any_interlaced {
            warn(ui, "Interlaced video detected, but video passthrough is selected, so no deinterlacing will be applied.");
        }
        if !bs.passthrough.encodes_audio() {
            crate::ui::common::audio_copied_ui(ui, "m7a", &mut bs.audio);
        }
        if bs.passthrough.encodes_audio() {
            section(ui, "Audio");
            egui::Grid::new("m7a").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                crate::ui::codecs_ui::audio_codec_ui(ui, "m7a", &mut bs.audio, true, &cx.ff_status());
            });
        }
        egui::Grid::new("m7f").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            faststart_ui(ui, &mut bs.faststart, bs.container == "mp4");
        });
    }

    fn build(&mut self, cx: &Ctx) -> Result<Plan, String> {
        let bs = &self.st.bs;
        crate::ui::codecs_ui::check_available(cx, bs.passthrough.encodes_video().then_some(&bs.video), bs.passthrough.encodes_audio().then_some(&bs.audio))?;
        if bs.passthrough.encodes_video() {
            ffenc::cmd::common::parse_output_fps(&bs.video.output_fps)?;
        }
        if self.scan.is_some() {
            return Err("Still scanning the folder.".into());
        }
        if let Some(why) = self.run_blocker() {
            return Err(why);
        }
        if self.rows.is_empty() {
            return Err(format!("No supported video files found in: {} (press Scan folder)", self.st.in_dir));
        }
        // blank Output folder = same folder as the input folder
        let out_dir = PathBuf::from(output_dir_or_source(&self.st.out_dir, &self.st.in_dir));
        let mut inputs = vec![];
        for r in self.rows.iter().filter(|r| r.include) {
            let info = r.info.as_ref().map_err(|e| format!("FFprobe error on '{}': {e}", r.path.display()))?;
            let v = info.video_summary().map_err(|e| format!("FFprobe error on '{}': {e}", r.path.display()))?;
            inputs.push(BatchInput {
                path: r.path.clone(),
                duration_s: v.duration_s,
                field_order: v.field_order.clone(),
                interlaced_by_scan: v.interlaced_by_scan,
                sar: v.sar,
                dar: v.dar,
                subtitle_streams: info.subtitle_refs(),
                has_attachments: info.has_attachments(),
                has_chapters: info.has_chapters(),
                range: info.video_range_detected(),
                width: v.width,
                height: v.height,
            });
        }
        crate::ui::picture::check_image(&self.st.bs.picture)?;
        let mut bs = self.st.bs.clone();
        bs.wm_image_size = self.pic.image_size(&bs.picture.watermark);
        let jobs = batch::plan(&inputs, &bs, &out_dir)?;
        let n = jobs.len();
        let mut notes = vec![format!("Prepared {n} batch encoding job(s).")];
        if bs.passthrough.encodes_video() {
            if let Some((t, _)) = self.range_view().note {
                notes.push(format!("Source range: {t}"));
            }
        }
        let specs = jobs
            .into_iter()
            .map(|j| JobSpec::new(format!("Batch: {}", j.input.file_name().unwrap_or_default().to_string_lossy()), j.cmd, j.output, j.log_file, Some(j.out_duration)))
            .collect();
        Ok(Plan { jobs: specs, group: Some(("Batch re-encode".into(), false, 0)), notes, cpu_only: false })
    }

    fn wants_folders(&self) -> bool {
        true
    }
    fn on_drop(&mut self, paths: &[PathBuf], cx: &Ctx) {
        if let Some(p) = paths.first() {
            let dir = if p.is_dir() { p.clone() } else { p.parent().map(|d| d.to_path_buf()).unwrap_or_default() };
            self.st.in_dir = s(&dir);
            self.start_scan(cx);
        }
    }

    fn save(&self) -> serde_json::Value {
        serde_json::to_value(&self.st).unwrap_or_default()
    }
    fn load(&mut self, v: &serde_json::Value, s: &Settings) {
        let bs = BatchSettings {
            trim_start: s.trim_start,
            trim_end: s.trim_end,
            video: default_video(s),
            audio: default_audio(s),
            ..Default::default()
        };
        self.st = restore(v, State { bs, ..Default::default() });
        self.st.bs.source_range = migrate_source_range(v.get("bs").unwrap_or(&serde_json::Value::Null), self.st.bs.source_range);
        self.st.bs.migrate_legacy();
        self.rows.clear();
        self.scanned_dir.clear();
        self.pic = Default::default();
    }

    fn conflict_warnings(&self) -> Vec<ffenc::cmd::conflicts::Conflict> {
        let dummy = PathBuf::from(format!("out.{}", self.st.bs.container));
        ffenc::cmd::conflicts::detect(&super::media_choices(&self.st.bs.video, &self.st.bs.audio, &self.st.bs.container, &format!("out.{}", self.st.bs.container), "", dummy, false, None))
    }

    fn apply_conflict_fix(&mut self, kind: ffenc::cmd::conflicts::ConflictKind) {
        let dummy = PathBuf::from(format!("out.{}", self.st.bs.container));
        let mut name = format!("out.{}", self.st.bs.container);
        let mut last = String::new();
        super::apply_media_fix(kind, &mut self.st.bs.video, &mut self.st.bs.audio, &mut self.st.bs.container, &mut name, &mut last, dummy, None);
    }

    fn run_blocker(&self) -> Option<String> {
        let (full, _, _, _) = self.range_counts();
        (self.st.bs.passthrough.encodes_video() && full > 0 && self.st.bs.source_range == ffenc::cmd::common::SourceRange::Ask)
            .then(|| format!("{full} of the selected videos are full range (0–255). Choose a Source range option first: Convert to TV range, Keep full range or Keep TV range as is."))
    }
}

/// The line under Deinterlace in Batch: what the scan found, in words that stay true whether the box is ticked or not.
fn interlaced_found_line(interlaced: usize, total: usize) -> String {
    match interlaced {
        0 => format!("Found: none of the {total} videos is interlaced."),
        1 => format!("Found: 1 of the {total} videos is interlaced."),
        n => format!("Found: {n} of the {total} videos are interlaced."),
    }
}

#[cfg(test)]
mod source_range_tests {
    use super::*;
    use ffenc::cmd::common::SourceRange;

    fn loaded(j: &str) -> BatchMode {
        let mut m = BatchMode::default();
        m.load(&serde_json::from_str(j).unwrap(), &Settings::default());
        m
    }

    fn row(name: &str, range: &str, field: &str) -> Row {
        let j = format!(r#"{{"streams":[{{"index":0,"codec_type":"video","codec_name":"h264","width":1920,"height":1080,"pix_fmt":"yuv420p","color_range":"{range}","avg_frame_rate":"60/1","field_order":"{field}"}}],"format":{{"duration":"10.0"}}}}"#);
        Row { path: name.into(), info: Ok(probe::parse_probe_json(&j).unwrap()), include: true }
    }

    #[test]
    fn old_saves_load_and_new_ones_round_trip() {
        assert_eq!(loaded("null").st.bs.source_range, SourceRange::Ask);
        assert_eq!(loaded(r#"{"in_dir": "x", "bs": {"container": "mkv"}}"#).st.bs.source_range, SourceRange::Ask);
        assert_eq!(loaded(r#"{"bs": {"range_convert": false}}"#).st.bs.source_range, SourceRange::Ask);
        assert_eq!(loaded(r#"{"bs": {"range_convert": true}}"#).st.bs.source_range, SourceRange::ConvertTv);
        assert_eq!(loaded(r#"{"bs": {"source_range": "Auto"}}"#).st.bs.source_range, SourceRange::Ask);
        assert_eq!(loaded(r#"{"bs": {"source_range": "ConvertFull"}}"#).st.bs.source_range, SourceRange::ConvertTv);
        let mut m = BatchMode::default();
        m.st.bs.source_range = SourceRange::KeepFull;
        assert_eq!(loaded(&m.save().to_string()).st.bs.source_range, SourceRange::KeepFull);
        // deinterlace: old default follows the files; a box cleared on purpose stays cleared
        assert_eq!(loaded(r#"{"bs": {"deinterlace": true, "deinterlace_anyway": false}}"#).st.bs.deinterlace_choice, None);
        assert_eq!(loaded(r#"{"bs": {"deinterlace": false}}"#).st.bs.deinterlace_choice, Some(false));
        assert_eq!(loaded(r#"{"bs": {"deinterlace_choice": true}}"#).st.bs.deinterlace_choice, Some(true));
    }

    #[test]
    fn full_range_files_block_the_run_until_one_choice_is_made() {
        let mut m = BatchMode { rows: vec![row("/in/a.mkv", "tv", "progressive"), row("/in/b.mkv", "pc", "progressive"), row("/in/c.mkv", "pc", "progressive")], ..Default::default() };
        let v = m.range_view();
        assert!(v.needs_choice && v.full);
        assert_eq!(v.status.as_deref(), Some("3 videos: 2 Full range (0–255), 1 Limited (TV) range (16–235)"));
        assert!(m.run_blocker().unwrap().contains("2 of the selected videos are full range"));
        m.st.bs.source_range = SourceRange::ConvertTv;
        assert!(m.run_blocker().is_none());
        let v = m.range_view();
        assert!(!v.needs_choice && v.note.unwrap().0.contains("The others are left as they are"));
        // an unticked full-range file does not count
        m.st.bs.source_range = SourceRange::Ask;
        m.rows[1].include = false;
        m.rows[2].include = false;
        assert!(m.run_blocker().is_none());
        assert!(!m.range_view().needs_choice);
        // Convert also squeezes a file with no range label, and the row says so
        m.rows = vec![row("/in/a.mkv", "tv", "progressive"), row("/in/u.mkv", "", "progressive")];
        m.st.bs.source_range = SourceRange::ConvertTv;
        let note = m.range_view().note.unwrap().0;
        assert!(note.contains("no range label") && note.contains("converted"), "{note}");
        m.st.bs.source_range = SourceRange::Ask;
        assert!(m.range_view().note.unwrap().0.contains("Nothing to choose"));
        // video copy: nothing to ask
        m.rows = vec![row("/in/a.mkv", "tv", "progressive"), row("/in/b.mkv", "pc", "progressive"), row("/in/c.mkv", "pc", "progressive")];
        m.rows[1].include = true;
        assert!(m.run_blocker().is_some());
        m.st.bs.passthrough = ffenc::cmd::common::Passthrough::Both;
        assert!(m.run_blocker().is_none());
    }

    #[test]
    fn the_interlaced_found_line_reads_right_for_one_and_many() {
        assert_eq!(super::interlaced_found_line(0, 4), "Found: none of the 4 videos is interlaced.");
        assert_eq!(super::interlaced_found_line(1, 4), "Found: 1 of the 4 videos is interlaced.");
        assert_eq!(super::interlaced_found_line(3, 4), "Found: 3 of the 4 videos are interlaced.");
    }
}

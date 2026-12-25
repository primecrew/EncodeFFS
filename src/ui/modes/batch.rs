//! Mode 7 – batch re-encode a list of videos (files and folders can be added), with shared settings.

use std::path::{Path, PathBuf};

use eframe::egui;
use serde::{Deserialize, Serialize};

use super::{default_audio, default_video, migrate_source_range, restore, Ctx, Mode, Plan};
use crate::ui::intake::{self, FileList};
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
    /// The videos, in list order (1.5.7).
    files: Vec<String>,
    /// The folder a blank Output folder means. Older saves (before 1.5.7) had only this
    /// "Input folder"; its videos are moved into `files` on load.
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
    /// The files the rows were last probed for.
    probed_files: Vec<String>,
    /// A folder from an old save that could not be read when it was loaded.
    folder_note: Option<String>,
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
        self.probed_files = self.st.files.clone();
        let files: Vec<PathBuf> = self.st.files.iter().map(|f| PathBuf::from(f.trim())).collect();
        self.scanned_dir.clear();
        self.scan = Some(Bg::spawn(cx.egui, move || {
            Ok(files.into_iter().map(|f| {
                let r = probe::probe(&fp, &f);
                (f, r)
            }).collect())
        }));
    }

    /// The list changed: remember the first file's folder for a blank Output folder.
    fn files_changed(&mut self) {
        self.folder_note = None;
        if self.st.files.is_empty() {
            self.st.in_dir.clear();
            self.rows.clear();
        } else if self.st.in_dir.trim().is_empty() {
            if let Some(dir) = Path::new(self.st.files[0].trim()).parent().filter(|d| !d.as_os_str().is_empty()) {
                self.st.in_dir = s(dir);
            }
        }
    }

    /// The folder a blank Output folder writes to.
    fn source_folder(&self) -> String {
        if !self.st.in_dir.trim().is_empty() {
            self.st.in_dir.clone()
        } else {
            self.st.files.first().cloned().unwrap_or_default()
        }
    }
}

/// Add dropped paths: a folder adds the videos it holds (the usual video extensions, as the old
/// folder scan did); a file is added when it looks like a video. True when the list changed.
fn add_batch_paths(files: &mut Vec<String>, paths: &[PathBuf]) -> bool {
    let mut changed = false;
    for p in paths {
        if p.is_dir() {
            if let Ok(v) = list_videos(p) {
                changed |= intake::add_paths(files, v, |_| true);
            }
        } else {
            changed |= intake::add_paths(files, [p.clone()], ffenc::util::is_video_accept);
        }
    }
    changed
}

/// An old save's input folder, listed into `files`. Returns a note when it could not be read.
fn migrate_old_folder(st: &mut State) -> Option<String> {
    if !st.files.is_empty() || st.in_dir.trim().is_empty() {
        return None;
    }
    match list_videos(Path::new(st.in_dir.trim())) {
        Ok(v) => {
            st.files = v.iter().map(|f| s(f)).collect();
            None
        }
        Err(e) => Some(format!("The folder saved earlier could not be read, so the list starts empty. {e}")),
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
        "Re-encode several videos (files or folders) with shared settings."
    }
    fn run_fields(&self) -> &'static [&'static str] {
        &["files", "in_dir"]
    }
    fn ui(&mut self, ui: &mut egui::Ui, cx: &Ctx) {
        if let Some(t) = &self.scan {
            if let Some(r) = t.poll() {
                self.scan = None;
                match r {
                    Ok(list) => {
                        // keep a video unticked by the user unticked when the list is read again
                        let unticked: Vec<PathBuf> = self.rows.iter().filter(|r| !r.include && r.info.is_ok()).map(|r| r.path.clone()).collect();
                        self.rows = list
                            .into_iter()
                            .map(|(path, info)| {
                                let include = info.is_ok() && !unticked.contains(&path);
                                Row { include, path, info }
                            })
                            .collect();
                    }
                    Err(e) => {
                        self.rows.clear();
                        self.scanned_dir = format!("ERROR: {e}");
                    }
                }
            }
        }
        // probe the list when it changed (files added, removed or loaded)
        if self.scan.is_none() && self.probed_files != self.st.files && !self.st.files.is_empty() {
            self.start_scan(cx);
        }
        let list = FileList::new("batchfiles", "Videos to re-encode", ffenc::util::VIDEO_FILTER_NAME, VIDEO_EXTS, ffenc::util::is_usual_video)
            .empty(
                "Drop videos or a folder here, or use Add files…",
                "Any mix of MP4, MKV, MOV and other videos, from one folder or several. Untick a video to leave it out.",
            )
            .start_dir(&cx.settings.input_folder)
            .compact();
        let scanning = self.scan.is_some();
        let rows = &mut self.rows;
        let changed = list.show(ui, &mut self.st.files, |ui, f| {
            let row = rows.iter_mut().find(|r| s(&r.path) == f);
            match row {
                Some(r) => {
                    ui.add_enabled(r.info.is_ok(), egui::Checkbox::without_text(&mut r.include)).on_hover_text("Tick to include this video");
                    intake::file_name(ui, f);
                    match r.info.as_ref().map_err(|e| e.clone()).and_then(|i| i.video_summary()) {
                        Ok(v) => {
                            let ch = r.info.as_ref().map(|i| i.chapters.len()).unwrap_or(0);
                            let ch = if ch == 0 { "no chapters".to_string() } else { format!("{ch} chapters") };
                            hint(ui, format!("{} · {}x{} · {} audio · {ch}", fmt_hms(v.duration_s), v.width, v.height, v.audio_count));
                            if v.interlaced {
                                let msg = if v.interlaced_by_scan { "interlaced (detected by frame scan)".to_string() } else { format!("interlaced ({})", v.field_order.clone().unwrap_or_default()) };
                                ui.colored_label(crate::ui::theme::c().warn, msg);
                            }
                        }
                        Err(e) => {
                            ui.colored_label(crate::ui::theme::c().err, e);
                        }
                    }
                }
                None => {
                    let mut on = true;
                    ui.add_enabled(false, egui::Checkbox::without_text(&mut on));
                    intake::file_name(ui, f);
                    if scanning {
                        ui.spinner();
                    }
                }
            }
        });
        if changed {
            self.files_changed();
        }
        // a removed video leaves the rows at once, even while the rest are being read again
        let files = &self.st.files;
        self.rows.retain(|r| files.contains(&s(&r.path)));
        ui.horizontal(|ui| {
            if ui.add_enabled(!self.st.files.is_empty(), egui::Button::new("Check files again")).on_hover_text("Read the listed videos with ffprobe again").clicked() {
                self.start_scan(cx);
            }
            if !self.st.files.is_empty() {
                if ui.button("All").clicked() {
                    self.rows.iter_mut().for_each(|r| r.include = r.info.is_ok());
                }
                if ui.button("None").clicked() {
                    self.rows.iter_mut().for_each(|r| r.include = false);
                }
            }
            if self.scan.is_some() {
                ui.spinner();
                ui.label("probing files…");
            } else if !self.rows.is_empty() {
                ui.label(format!("{} file(s), {} selected", self.rows.len(), self.rows.iter().filter(|r| r.include).count()));
            }
        });
        if let Some(n) = &self.folder_note {
            warn(ui, n.clone());
        }
        egui::Grid::new("m7").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            crate::ui::common::batch_output_folder_row(ui, "batch_out", &mut self.st.out_dir, &cx.settings.output_folder, &cx.settings.recent_folders);
        });
        if cx.ffprobe.is_none() {
            warn(ui, "FFprobe not found – set the FFmpeg folder in Settings.");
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
            crate::ui::common::batch_suffix_row(ui, &mut bs.suffix, None, None);
            let _ = crate::ui::common::trim_rows(ui, ("m7_ts", "m7_te"), &mut bs.trim_start, &mut bs.trim_end_at, None);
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
        if self.st.files.is_empty() {
            return Err("Add at least one video (drop videos or a folder, or use Add files…).".into());
        }
        if self.rows.is_empty() || !self.rows.iter().any(|r| r.include) {
            return Err("No videos are selected. Tick at least one video in the list.".into());
        }
        // blank Output folder = same folder as the videos (the folder they were added from)
        let out_dir = PathBuf::from(output_dir_or_source(&self.st.out_dir, &self.source_folder()));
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
    fn on_drop(&mut self, paths: &[PathBuf], _cx: &Ctx) {
        if add_batch_paths(&mut self.st.files, paths) {
            self.files_changed();
        }
    }

    fn save(&self) -> serde_json::Value {
        serde_json::to_value(&self.st).unwrap_or_default()
    }
    fn load(&mut self, v: &serde_json::Value, s: &Settings) {
        let bs = BatchSettings {
            trim_start: s.trim_start,
            trim_end_at: s.trim_end_at,
            video: default_video(s),
            audio: default_audio(s),
            ..Default::default()
        };
        self.st = restore(v, State { bs, ..Default::default() });
        self.st.bs.source_range = migrate_source_range(v.get("bs").unwrap_or(&serde_json::Value::Null), self.st.bs.source_range);
        self.st.bs.migrate_legacy();
        self.folder_note = migrate_old_folder(&mut self.st);
        self.rows.clear();
        self.scanned_dir.clear();
        self.probed_files.clear();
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

#[cfg(test)]
mod drop_list_tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ffenc_batch_{name}_{}", ffenc::util::unique_id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn an_old_input_folder_is_listed_into_the_file_list() {
        let d = tmp("old");
        for n in ["b.mkv", "a.mp4", "notes.txt"] {
            std::fs::write(d.join(n), b"x").unwrap();
        }
        let mut m = BatchMode::default();
        m.load(&serde_json::json!({"in_dir": d.to_string_lossy(), "out_dir": ""}), &Settings::default());
        let names: Vec<String> = m.st.files.iter().map(|f| Path::new(f).file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, vec!["a.mp4", "b.mkv"]);
        // the old folder stays the folder a blank Output folder writes to
        assert_eq!(m.st.in_dir, d.to_string_lossy());
        assert!(m.folder_note.is_none());
        // a saved list is kept as it is
        let saved = m.save();
        let mut m2 = BatchMode::default();
        m2.load(&saved, &Settings::default());
        assert_eq!(m2.st.files, m.st.files);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_missing_old_folder_leaves_a_note() {
        let mut m = BatchMode::default();
        m.load(&serde_json::json!({"in_dir": "/no/such/folder/ffenc"}), &Settings::default());
        assert!(m.st.files.is_empty());
        assert!(m.folder_note.as_deref().unwrap_or("").contains("could not be read"));
    }

    #[test]
    fn dropped_files_and_folders_are_added_once_and_the_output_goes_beside_them() {
        let d = tmp("drop");
        let other = d.join("other");
        std::fs::create_dir_all(&other).unwrap();
        for n in ["clip 2.mp4", "clip 10.mkv", "readme.txt"] {
            std::fs::write(d.join(n), b"x").unwrap();
        }
        std::fs::write(other.join("phone.mov"), b"x").unwrap();
        let settings = Settings::default();
        let egui_ctx = egui::Context::default();
        let cx = Ctx { settings: &settings, ffprobe: None, egui: &egui_ctx, has_xfade: None, encoders: None, ff: None, managed_encoders: None, switch_to_managed: None, get_managed: None };
        let mut m = BatchMode::default();
        m.on_drop(&[other.join("phone.mov")], &cx);
        assert_eq!(m.st.files.len(), 1);
        assert_eq!(m.st.in_dir, other.to_string_lossy(), "blank output folder = the first video's folder");
        m.on_drop(&[d.clone()], &cx);
        m.on_drop(&[d.clone(), other.join("phone.mov")], &cx);
        let names: Vec<String> = m.st.files.iter().map(|f| Path::new(f).file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, vec!["phone.mov", "clip 10.mkv", "clip 2.mp4"], "a folder lists its videos by name, as the old folder scan did");
        assert_eq!(m.source_folder(), other.to_string_lossy());
        m.st.files.clear();
        m.files_changed();
        assert!(m.st.in_dir.is_empty(), "Clear forgets the folder");
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod trim_length_tests {
    use super::*;

    #[test]
    fn old_saved_trim_end_loads_and_is_not_turned_into_a_length() {
        let mut m = BatchMode::default();
        m.load(&serde_json::json!({"bs": {"trim_start": 3.0, "trim_end": 12.0, "container": "mkv"}}), &Settings::default());
        assert_eq!(m.st.bs.trim_start, 3.0);
        assert_eq!(m.st.bs.trim_end_at, 0.0);
        assert_eq!(m.st.bs.container, "mkv");
    }

    #[test]
    fn saved_1_5_9_trim_length_loads_and_end_at_stays_zero() {
        let mut m = BatchMode::default();
        m.load(&serde_json::json!({"bs": {"trim_start": 3.0, "trim_length": 12.0, "container": "mkv"}}), &Settings::default());
        assert_eq!(m.st.bs.trim_start, 3.0);
        assert_eq!(m.st.bs.trim_end_at, 0.0);
        assert_eq!(m.st.bs.container, "mkv");
    }
}

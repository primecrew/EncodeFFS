//! Mode 7: batch re-encode. Plans one `reencode::build` per input file with shared settings.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::common::*;
use super::reencode::{self, ReencodeParams, StreamRef};
use super::BuiltCommand;
use crate::util::{safe_name, stem};

/// Probe results for one batch input.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BatchInput {
    pub path: PathBuf,
    pub duration_s: f64,
    pub field_order: Option<String>,
    pub interlaced_by_scan: bool,
    pub sar: Option<(u32, u32)>,
    pub dar: Option<(u32, u32)>,
    pub subtitle_streams: Vec<StreamRef>,
    pub has_attachments: bool,
    pub has_chapters: bool,
    /// What ffprobe says about the file's colour range (Source range = Auto decides per file).
    pub range: DetectedRange,
    /// Picture size (needed for crop / watermark; 0 = unknown).
    pub width: u32,
    pub height: u32,
}

impl BatchInput {
    pub fn interlaced(&self) -> bool {
        is_interlaced(self.field_order.as_deref()) || self.interlaced_by_scan
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BatchSettings {
    /// "mp4" or "mkv"
    pub container: String,
    pub suffix: String,
    pub trim_start: f64,
    pub trim_end_at: f64,
    pub passthrough: Passthrough,
    /// None = deinterlace the files ffprobe reports as interlaced and no others (the default);
    /// Some(true / false) = the box was ticked / unticked on purpose and applies to every file.
    pub deinterlace_choice: Option<bool>,
    /// Older saves: the box that was on by default, and "Deinterlace anyway". Read once, see migrate_legacy.
    #[serde(skip_serializing)]
    pub deinterlace: Option<bool>,
    #[serde(skip_serializing)]
    pub deinterlace_anyway: Option<bool>,
    /// What to do with full-range files (no choice until the user picks, or the preset has one).
    pub source_range: SourceRange,
    pub video: VideoEncode,
    pub audio: AudioEncode,
    pub faststart: bool,
    /// Generate chapters every `chapter_interval_min` for files that have none.
    pub auto_chapters_if_none: bool,
    pub chapter_interval_min: f64,
    /// Crop / watermark (1.1). Off by default.
    pub picture: super::picture::PictureSettings,
    /// Watermark image size in pixels, when known (not saved).
    #[serde(skip)]
    pub wm_image_size: Option<(u32, u32)>,
}
impl Default for BatchSettings {
    fn default() -> Self {
        BatchSettings {
            container: "mp4".into(),
            suffix: "_encoded".into(),
            trim_start: 0.0,
            trim_end_at: 0.0,
            passthrough: Passthrough::None,
            deinterlace_choice: None,
            deinterlace: None,
            deinterlace_anyway: None,
            source_range: SourceRange::Ask,
            video: VideoEncode::default(),
            audio: AudioEncode::default(),
            faststart: false,
            auto_chapters_if_none: false,
            chapter_interval_min: 5.0,
            picture: Default::default(),
            wm_image_size: None,
        }
    }
}

impl BatchSettings {
    /// Fold the old deinterlace boxes of a saved preset into deinterlace_choice (once, after loading).
    pub fn migrate_legacy(&mut self) {
        if self.deinterlace_choice.is_none() {
            self.deinterlace_choice = legacy_deinterlace_choice(self.deinterlace, self.deinterlace_anyway);
        }
        self.deinterlace = None;
        self.deinterlace_anyway = None;
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BatchJob {
    pub input: PathBuf,
    pub output: PathBuf,
    /// Per-job error log in the output folder (script: ffmpeg_error_<name>.log).
    pub log_file: PathBuf,
    pub cmd: BuiltCommand,
    pub out_duration: f64,
}

pub fn output_path(input: &Path, out_dir: &Path, suffix: &str, container: &str) -> PathBuf {
    out_dir.join(format!("{}{}.{}", stem(input), suffix, container))
}

pub fn plan(inputs: &[BatchInput], s: &BatchSettings, out_dir: &Path) -> Result<Vec<BatchJob>, String> {
    if inputs.is_empty() {
        return Err("No supported video files found.".into());
    }
    if s.container != "mp4" && s.container != "mkv" {
        return Err(format!("Invalid container choice: {}", s.container));
    }
    let mut jobs = Vec::new();
    for inp in inputs {
        let output = output_path(&inp.path, out_dir, &s.suffix, &s.container);
        if output == inp.path {
            return Err(format!("Output would overwrite the input: {}. Use a suffix or another output folder.", output.display()));
        }
        let chapters = if s.auto_chapters_if_none && !inp.has_chapters {
            super::chapters::chapter_input(super::reencode::trimmed_output_duration(inp.duration_s, s.trim_start, s.trim_end_at), super::chapters::ChapterMode::Auto, s.chapter_interval_min * 60.0, &[])
                .map_err(|e| format!("{}: {e}", inp.path.display()))?
        } else {
            None
        };
        let (picture, pic_warnings) = if s.passthrough.encodes_video() && s.picture.any() {
            s.picture.resolve(inp.width, inp.height, s.wm_image_size).map_err(|e| format!("{}: {e}", inp.path.display()))?
        } else {
            Default::default()
        };
        let decision = decide_range(s.source_range, inp.range);
        if s.passthrough.encodes_video() && decision.needs_choice {
            return Err(format!("{}: this video is full range, so choose what to do with its levels (Source range) first.", inp.path.display()));
        }
        let pr = ReencodeParams {
            input: inp.path.clone(),
            output: output.clone(),
            duration_s: inp.duration_s,
            trim_start: s.trim_start,
            trim_end_at: s.trim_end_at,
            passthrough: s.passthrough,
            video: s.video.clone(),
            audio: s.audio.clone(),
            range: if s.passthrough.encodes_video() { decision.action } else { RangeAction::None },
            resize: None,
            deinterlace: deinterlace_wanted(s.deinterlace_choice, inp.interlaced()),
            chapters,
            faststart: s.faststart,
            subtitle_streams: inp.subtitle_streams.clone(),
            has_attachments: inp.has_attachments,
            picture,
        };
        let mut cmd = reencode::build(&pr).map_err(|e| format!("{}: {}", inp.path.display(), e))?;
        let name = inp.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        cmd.warnings.extend(pic_warnings.into_iter().map(|w| format!("{name}: {w}")));
        jobs.push(BatchJob {
            input: inp.path.clone(),
            log_file: out_dir.join(format!("ffmpeg_error_{}.log", safe_name(&stem(&inp.path)))),
            output,
            out_duration: pr.output_duration(),
            cmd,
        });
    }
    Ok(jobs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs() -> Vec<BatchInput> {
        vec![
            BatchInput { path: "/in/a.mkv".into(), duration_s: 60.0, field_order: Some("progressive".into()), ..Default::default() },
            BatchInput { path: "/in/b c.avi".into(), duration_s: 30.0, field_order: Some("tt".into()), ..Default::default() },
        ]
    }

    #[test]
    fn plans_each_file() {
        let jobs = plan(&inputs(), &BatchSettings::default(), Path::new("/out")).unwrap();
        assert_eq!(jobs.len(), 2);
        assert_eq!(jobs[0].output, PathBuf::from("/out/a_encoded.mp4"));
        assert_eq!(jobs[1].output, PathBuf::from("/out/b c_encoded.mp4"));
        assert_eq!(jobs[1].log_file, PathBuf::from("/out/ffmpeg_error_b_c.log"));
        // deinterlace only on the interlaced file
        assert!(!jobs[0].cmd.args.iter().any(|a| a.contains("bwdif")));
        assert!(jobs[1].cmd.args.iter().any(|a| a.contains("bwdif")));
    }

    #[test]
    fn mkv_container_and_trim() {
        let s = BatchSettings { container: "mkv".into(), trim_start: 2.0, trim_end_at: 5.0, ..Default::default() };
        let jobs = plan(&inputs(), &s, Path::new("/out")).unwrap();
        assert_eq!(jobs[0].output, PathBuf::from("/out/a_encoded.mkv"));
        // Start At 2 s, End At 5 s: each file keeps 3 s
        assert_eq!(jobs[0].out_duration, 3.0);
        assert_eq!(jobs[1].out_duration, 3.0);
        assert!(jobs[1].cmd.args.windows(2).any(|w| w == ["-ss", "2"]));
        assert!(jobs[1].cmd.args.windows(2).any(|w| w == ["-t", "3"]));
    }

    #[test]
    fn trim_start_at_or_past_the_end_of_any_file_fails() {
        let s = BatchSettings { trim_start: 30.0, trim_end_at: 0.0, ..Default::default() };
        assert!(plan(&inputs(), &s, Path::new("/out")).is_err(), "b c.avi is 30 s long");
    }

    #[test]
    fn end_at_past_the_end_of_a_shorter_file_warns_and_stops_at_its_end() {
        // 60 s and 30 s files; Start At 20 s, End At 35 s: the shorter file ends at 30 s
        let s = BatchSettings { trim_start: 20.0, trim_end_at: 35.0, ..Default::default() };
        let jobs = plan(&inputs(), &s, Path::new("/out")).unwrap();
        assert_eq!(jobs[0].out_duration, 15.0);
        assert!(!jobs[0].cmd.warnings.iter().any(|w| w.contains("past the end")));
        assert_eq!(jobs[1].out_duration, 10.0);
        assert!(jobs[1].cmd.args.windows(2).any(|w| w == ["-t", "10"]));
        assert!(jobs[1].cmd.warnings.iter().any(|w| w.contains("past the end")), "{:?}", jobs[1].cmd.warnings);
    }

    #[test]
    fn end_at_not_after_start_fails_the_batch() {
        let s = BatchSettings { trim_start: 10.0, trim_end_at: 5.0, ..Default::default() };
        let e = plan(&inputs(), &s, Path::new("/out")).unwrap_err();
        assert!(e.contains("End At (0:05) must be after Start At (0:10)"), "{e}");
    }

    #[test]
    fn refuses_overwriting_input() {
        let s = BatchSettings { container: "mkv".into(), suffix: "".into(), ..Default::default() };
        assert!(plan(&inputs(), &s, Path::new("/in")).is_err());
    }

    #[test]
    fn auto_chapters_only_for_files_without() {
        let mut ins = inputs();
        ins[0].has_chapters = true;
        let s = BatchSettings { auto_chapters_if_none: true, chapter_interval_min: 0.25, ..Default::default() };
        let jobs = plan(&ins, &s, Path::new("/out")).unwrap();
        assert!(jobs[0].cmd.side_files.is_empty());
        assert!(!jobs[0].cmd.args.iter().any(|a| a == "-map_chapters"));
        assert_eq!(jobs[1].cmd.side_files.len(), 1);
        let chs = crate::cmd::chapters::parse_ffmetadata(&jobs[1].cmd.side_files[0].1).unwrap();
        assert_eq!(chs.len(), 2, "30 s file, 15 s interval");
        assert_eq!(chs[1].end_ms, 30_000);
        assert!(jobs[1].cmd.args.windows(2).any(|w| w == ["-map_chapters", "1"]));
    }

    #[test]
    fn no_deinterlace_when_disabled() {
        let s = BatchSettings { deinterlace_choice: Some(false), ..Default::default() };
        let jobs = plan(&inputs(), &s, Path::new("/out")).unwrap();
        assert!(!jobs[1].cmd.args.iter().any(|a| a.contains("bwdif")));
    }

    #[test]
    fn ticking_deinterlace_applies_to_every_file_and_old_saves_migrate() {
        let s = BatchSettings { deinterlace_choice: Some(true), ..Default::default() };
        let jobs = plan(&inputs(), &s, Path::new("/out")).unwrap();
        assert!(jobs.iter().all(|j| j.cmd.args.iter().any(|a| a.contains("bwdif"))), "ticked on purpose = every file");
        let load = |j: &str| {
            let mut b: BatchSettings = serde_json::from_str(j).unwrap();
            b.migrate_legacy();
            b.deinterlace_choice
        };
        assert_eq!(load(r#"{"deinterlace": true, "deinterlace_anyway": false}"#), None);
        assert_eq!(load(r#"{"container": "mp4"}"#), None);
        assert_eq!(load(r#"{"deinterlace": false}"#), Some(false));
        assert_eq!(load(r#"{"deinterlace": true, "deinterlace_anyway": true}"#), Some(true));
        assert_eq!(load(r#"{"deinterlace_choice": true, "deinterlace": true}"#), Some(true));
        // saved again, the old keys are gone
        let v = serde_json::to_value(BatchSettings::default()).unwrap();
        assert!(v.get("deinterlace").is_none() && v.get("deinterlace_anyway").is_none());
    }

    #[test]
    fn crop_is_resolved_per_file_size() {
        let mut s = BatchSettings::default();
        s.picture.crop = crate::cmd::picture::CropSettings { enabled: true, top: 140, bottom: 140, ..Default::default() };
        let inputs = vec![
            BatchInput { path: "/in/a.mkv".into(), duration_s: 60.0, width: 1920, height: 1080, ..Default::default() },
            BatchInput { path: "/in/b.mkv".into(), duration_s: 60.0, width: 1280, height: 720, ..Default::default() },
        ];
        let jobs = plan(&inputs, &s, Path::new("/out")).unwrap();
        assert!(jobs[0].cmd.args.contains(&"crop=1920:800:0:140".to_string()));
        assert!(jobs[1].cmd.args.contains(&"crop=1280:440:0:140".to_string()));
        // a file the crop would wipe out is an error naming the file
        let small = vec![BatchInput { path: "/in/tiny.mkv".into(), duration_s: 60.0, width: 320, height: 240, ..Default::default() }];
        let e = plan(&small, &s, Path::new("/out")).unwrap_err();
        assert!(e.contains("tiny.mkv") && e.contains("whole height"), "{e}");
        // off = old command
        let off = plan(&inputs, &BatchSettings::default(), Path::new("/out")).unwrap();
        let mut s2 = BatchSettings::default();
        s2.picture.crop.top = 140; // values kept but box unticked
        assert_eq!(plan(&inputs, &s2, Path::new("/out")).unwrap(), off);
    }
}

#[cfg(test)]
mod source_range_tests {
    use super::*;

    fn vf(job: &BatchJob) -> String {
        let a = &job.cmd.args;
        a.iter().position(|x| x == "-vf").map(|i| a[i + 1].clone()).unwrap_or_default()
    }

    fn mk(name: &str, range: DetectedRange) -> BatchInput {
        BatchInput { path: format!("/in/{name}.mkv").into(), duration_s: 10.0, field_order: Some("progressive".into()), range, ..Default::default() }
    }

    #[test]
    fn full_range_files_wait_for_a_choice_and_the_rest_do_not() {
        let tv = vec![mk("obs limited", DetectedRange::Limited), mk("untagged", DetectedRange::UntaggedYuv), mk("not probed", DetectedRange::Unknown)];
        let jobs = plan(&tv, &BatchSettings::default(), Path::new("/out")).unwrap();
        assert_eq!(vf(&jobs[0]), KEEP_TV_FILTER);
        assert_eq!(vf(&jobs[1]), KEEP_TV_FILTER);
        assert_eq!(vf(&jobs[2]), "", "a file that was not checked keeps the old command");
        assert!(!jobs[2].cmd.args.iter().any(|a| a == "-color_range"));
        for d in [DetectedRange::Full, DetectedRange::FullYuvj, DetectedRange::Rgb] {
            let e = plan(&[mk("a", DetectedRange::Limited), mk("full", d)], &BatchSettings::default(), Path::new("/out")).unwrap_err();
            assert!(e.contains("full.mkv") && e.contains("Source range"), "{e}");
        }
        // video copy: nothing to ask
        let s = BatchSettings { passthrough: Passthrough::Both, ..Default::default() };
        assert!(plan(&[mk("full", DetectedRange::Full)], &s, Path::new("/out")).is_ok());
    }

    #[test]
    fn one_choice_covers_every_full_range_file_and_leaves_tv_files_alone() {
        let ins = vec![
            mk("obs limited", DetectedRange::Limited),
            mk("obs full", DetectedRange::Full),
            mk("jpeg range", DetectedRange::FullYuvj),
            mk("vegas rgb", DetectedRange::Rgb),
            mk("untagged", DetectedRange::UntaggedYuv),
        ];
        let run = |r| plan(&ins, &BatchSettings { source_range: r, ..Default::default() }, Path::new("/out")).unwrap();
        let jobs = run(SourceRange::ConvertTv);
        let v: Vec<String> = jobs.iter().map(vf).collect();
        assert_eq!(v, [KEEP_TV_FILTER, RANGE_FILTER, RANGE_FILTER, RGB_TO_TV_FILTER, RANGE_FILTER], "a file that says TV range is never squeezed again; an untagged one is, because Convert was chosen; RGB is mapped with out_range and BT.709");
        let jobs = run(SourceRange::KeepFull);
        let v: Vec<String> = jobs.iter().map(vf).collect();
        assert_eq!(v, [KEEP_TV_FILTER, KEEP_FULL_FILTER, KEEP_FULL_FILTER, RGB_KEEP_FULL_FILTER, KEEP_TV_FILTER]);
        let tags = |j: &BatchJob| j.cmd.args.windows(2).find(|w| w[0] == "-color_range").map(|w| w[1].clone());
        assert_eq!(tags(&jobs[0]).as_deref(), Some("tv"));
        assert_eq!(tags(&jobs[1]).as_deref(), Some("pc"));
        assert_eq!(tags(&jobs[3]).as_deref(), Some("pc"));
        let jobs = run(SourceRange::KeepTv);
        let v: Vec<String> = jobs.iter().map(vf).collect();
        assert_eq!(v, [KEEP_TV_FILTER, KEEP_TV_FILTER, KEEP_TV_FILTER, RGB_KEEP_TV_FILTER, KEEP_TV_FILTER], "RGB video levels pass through and are marked TV range");
        assert_eq!(tags(&jobs[3]).as_deref(), Some("tv"));
    }

    #[test]
    fn old_batch_settings_load_with_no_choice_unless_the_box_was_ticked() {
        let old: BatchSettings = serde_json::from_str(r#"{"container":"mkv","range_convert":true}"#).unwrap();
        assert_eq!(old.source_range, SourceRange::Ask, "the struct alone has no choice; the form migrates a ticked box");
        assert_eq!(old.container, "mkv");
        let auto: BatchSettings = serde_json::from_str(r#"{"source_range":"Auto"}"#).unwrap();
        assert_eq!(auto.source_range, SourceRange::Ask);
        let s = BatchSettings { source_range: SourceRange::KeepFull, ..Default::default() };
        let back: BatchSettings = serde_json::from_value(serde_json::to_value(&s).unwrap()).unwrap();
        assert_eq!(back.source_range, SourceRange::KeepFull);
    }
}

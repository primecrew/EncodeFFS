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
    pub trim_end: f64,
    pub passthrough: Passthrough,
    /// Deinterlace files that ffprobe reports as interlaced (default yes, like the script).
    pub deinterlace: bool,
    pub deinterlace_anyway: bool,
    /// Source range: Auto checks each file (default), or a manual override.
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
            trim_end: 0.0,
            passthrough: Passthrough::None,
            deinterlace: true,
            deinterlace_anyway: false,
            source_range: SourceRange::Auto,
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
            super::chapters::chapter_input(inp.duration_s - s.trim_start - s.trim_end, super::chapters::ChapterMode::Auto, s.chapter_interval_min * 60.0, &[])
                .map_err(|e| format!("{}: {e}", inp.path.display()))?
        } else {
            None
        };
        let (picture, pic_warnings) = if s.passthrough.encodes_video() && s.picture.any() {
            s.picture.resolve(inp.width, inp.height, s.wm_image_size).map_err(|e| format!("{}: {e}", inp.path.display()))?
        } else {
            Default::default()
        };
        let pr = ReencodeParams {
            input: inp.path.clone(),
            output: output.clone(),
            duration_s: inp.duration_s,
            trim_start: s.trim_start,
            trim_end: s.trim_end,
            passthrough: s.passthrough,
            video: s.video.clone(),
            audio: s.audio.clone(),
            range: if s.passthrough.encodes_video() { decide_range(s.source_range, inp.range).action } else { RangeAction::None },
            resize: None,
            deinterlace: s.deinterlace && (inp.interlaced() || s.deinterlace_anyway),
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
        let s = BatchSettings { container: "mkv".into(), trim_start: 2.0, trim_end: 3.0, ..Default::default() };
        let jobs = plan(&inputs(), &s, Path::new("/out")).unwrap();
        assert_eq!(jobs[0].output, PathBuf::from("/out/a_encoded.mkv"));
        assert_eq!(jobs[1].out_duration, 25.0);
        assert!(jobs[1].cmd.args.windows(2).any(|w| w == ["-t", "25"]));
    }

    #[test]
    fn trim_exceeding_any_file_fails() {
        let s = BatchSettings { trim_start: 20.0, trim_end: 15.0, ..Default::default() };
        assert!(plan(&inputs(), &s, Path::new("/out")).is_err());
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
        let s = BatchSettings { deinterlace: false, ..Default::default() };
        let jobs = plan(&inputs(), &s, Path::new("/out")).unwrap();
        assert!(!jobs[1].cmd.args.iter().any(|a| a.contains("bwdif")));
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

    #[test]
    fn auto_decides_per_file() {
        let mk = |name: &str, range| BatchInput { path: format!("/in/{name}.mkv").into(), duration_s: 10.0, field_order: Some("progressive".into()), range, ..Default::default() };
        let ins = vec![
            mk("obs limited", DetectedRange::Limited),
            mk("obs full", DetectedRange::Full),
            mk("jpeg range", DetectedRange::FullYuvj),
            mk("vegas rgb", DetectedRange::Rgb),
            mk("untagged", DetectedRange::UntaggedYuv),
            mk("not probed", DetectedRange::Unknown),
        ];
        let jobs = plan(&ins, &BatchSettings::default(), Path::new("/out")).unwrap();
        assert_eq!(vf(&jobs[0]), KEEP_TV_FILTER);
        assert_eq!(vf(&jobs[1]), RANGE_FILTER);
        assert_eq!(vf(&jobs[2]), RANGE_FILTER);
        assert_eq!(vf(&jobs[3]), RANGE_FILTER);
        assert_eq!(vf(&jobs[4]), KEEP_TV_FILTER);
        assert_eq!(vf(&jobs[5]), "", "a file that was not checked keeps the old command");
        assert!(!jobs[5].cmd.args.iter().any(|a| a == "-color_range"));

        let s = BatchSettings { source_range: SourceRange::ConvertFull, ..Default::default() };
        let jobs = plan(&ins, &s, Path::new("/out")).unwrap();
        assert!(jobs.iter().all(|j| vf(j) == RANGE_FILTER));
        let s = BatchSettings { source_range: SourceRange::KeepTv, ..Default::default() };
        let jobs = plan(&ins, &s, Path::new("/out")).unwrap();
        assert!(jobs.iter().all(|j| vf(j) == KEEP_TV_FILTER));
        // video copy: no range step and no warning about it
        let s = BatchSettings { passthrough: Passthrough::Both, ..Default::default() };
        let jobs = plan(&ins, &s, Path::new("/out")).unwrap();
        assert!(jobs.iter().all(|j| vf(j).is_empty() && j.cmd.warnings.is_empty()));
    }

    #[test]
    fn old_batch_settings_load_as_auto() {
        let old: BatchSettings = serde_json::from_str(r#"{"container":"mkv","range_convert":true}"#).unwrap();
        assert_eq!(old.source_range, SourceRange::Auto, "the struct alone defaults; the form migrates a ticked box");
        assert_eq!(old.container, "mkv");
        let s = BatchSettings { source_range: SourceRange::KeepTv, ..Default::default() };
        let back: BatchSettings = serde_json::from_value(serde_json::to_value(&s).unwrap()).unwrap();
        assert_eq!(back.source_range, SourceRange::KeepTv);
    }
}

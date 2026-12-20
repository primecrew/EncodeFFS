//! Pure command builders. Nothing in here touches the file system or spawns
//! processes: each builder takes a parameter struct and returns a `BuiltCommand`
//! (ffmpeg argv + any side files that must be written before running).
//!
//! One module per mode so new modes can be added without touching the others.

pub mod common;
pub mod loudnorm;
pub mod codecs;     // HEVC / AV1 / AC3 / audio copy (codecs branch)
pub mod crf;        // resolution-aware CRF suggestions (suggest only)
pub mod conflicts;  // unusual option warnings and one-click fixes
pub mod chapters;
pub mod chapter_text; // lenient "paste anything" chapter lists for the Chapter wizard
pub mod reencode;   // mode 1 + mode 7 (batch uses the same builder per file)
pub mod still;      // mode 2
pub mod audio_track; // add or replace an audio track
pub mod extract;    // mode 4
pub mod mix;        // mode 6
pub mod metadata;   // edit metadata (no re-encode), stream copy
pub mod batch;      // mode 7 planning
pub mod subs;       // mode 8
pub mod remux;      // mode 9
pub mod custom;     // composable "custom" preset type
pub mod join;       // join / stitch files
pub mod audio_join; // join audio files (audio-only join)
pub mod audio_convert; // convert audio files (MP3, FLAC, WAV, AAC, Opus, Ogg Vorbis), one job per file
pub mod tracks;     // audio & subtitles tool (0.4)
pub mod frameserve; // AviSynth frameserving (0.5)
pub mod slideshow;  // Create Slideshow (slideshow branch)
pub mod picture;    // crop + watermark (1.1)
pub mod hwenc;      // GPU encoding: NVENC / QSV / AMF (1.1)

use std::path::PathBuf;

/// The result of a command builder.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BuiltCommand {
    /// Arguments for ffmpeg (program name not included).
    pub args: Vec<String>,
    /// Files that must be written before ffmpeg runs (path, contents), e.g. FFMETADATA chapters.
    pub side_files: Vec<(PathBuf, String)>,
    /// Non-fatal warnings to show the user in the preview.
    pub warnings: Vec<String>,
    /// When set, the runner measures loudness first, then fills in the apply filter.
    pub loudnorm_measure: Option<loudnorm::LoudnormMeasure>,
}

impl BuiltCommand {
    /// Attach a two-pass loudnorm measure command when the encode args use the placeholder.
    pub fn with_loudnorm(mut self, audio: &common::AudioEncode) -> Self {
        if audio.loudness.is_on() {
            self.warnings.extend(audio.loudness.warnings());
        }
        if audio.limiter.is_on() {
            self.warnings.extend(audio.limiter.warnings());
        }
        let token = loudnorm::LOUDNORM_APPLY_TOKEN;
        if audio.loudness.is_on() && self.args.iter().any(|a| a.contains(token)) {
            let (i, lra, tp) = audio.loudness.clamped();
            self.loudnorm_measure = Some(loudnorm::LoudnormMeasure {
                args: loudnorm::measure_args_from_encode(&self.args, &audio.loudness.measure_filter()),
                sample_rate: audio.loudnorm_sample_rate(),
                target_i: i,
                target_lra: lra,
                target_tp: tp,
            });
            self.warnings.push(
                "Loudness is measured in a first pass. The encode command fills in the measured values when the job runs.".into(),
            );
        }
        self
    }
}

/// Small helper so builders can write `a.push_all(["-c:v", "copy"])`.
pub(crate) trait ArgVec {
    fn push_all<I, S>(&mut self, it: I)
    where
        I: IntoIterator<Item = S>,
        S: Into<String>;
}
impl ArgVec for Vec<String> {
    fn push_all<I, S>(&mut self, it: I)
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        for s in it {
            self.push(s.into());
        }
    }
}

/// Convert a path to an ffmpeg argument. Paths are passed as separate argv
/// entries so spaces/unicode need no quoting.
pub(crate) fn p(path: &std::path::Path) -> String {
    path.to_string_lossy().into_owned()
}

//! Add or replace an audio track: the picture is copied, the new audio file is encoded to AAC.
//! Keep: the original audio tracks are copied and the new track comes after them.
//! Replace: the new audio is the only audio track.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::common::{faststart_args, AudioEncode};
use super::reencode::is_mp4_like;
use super::{p, ArgVec, BuiltCommand};

/// Title given to the new track when the box is left empty in Keep mode.
pub const DEFAULT_TITLE: &str = "Additional audio";
/// A new audio file this much longer or shorter than the video (seconds) gets a warning.
pub const LENGTH_WARN_S: f64 = 1.0;
/// Audio files that are already lossy; they are decoded and encoded to AAC again.
pub const LOSSY_EXTS: &[&str] = &["mp3", "aac", "m4a", "ogg", "opus", "ac3", "wma"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AudioTrackMode {
    /// Copy the original audio tracks and add the new one after them.
    #[default]
    Keep,
    /// The new audio is the only audio track.
    Replace,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioTrackParams {
    pub video: PathBuf,
    pub audio_file: PathBuf,
    pub output: PathBuf,
    pub mode: AudioTrackMode,
    /// Name of the new track. Empty: [`DEFAULT_TITLE`] when keeping, no name when replacing.
    pub title: String,
    /// AAC bitrate and the gain / compressor / loudness / limiter options (applied to the new track only).
    pub audio: AudioEncode,
    pub faststart: bool,
    /// Number of audio streams already in the video (from ffprobe).
    pub original_audio_count: usize,
    /// Durations in seconds, when known (only used for the length warning).
    pub video_duration: Option<f64>,
    pub audio_duration: Option<f64>,
}

pub fn build(pr: &AudioTrackParams) -> Result<BuiltCommand, String> {
    pr.audio.validate()?;
    let mp4 = is_mp4_like(&pr.output);
    let chain = pr.audio.filter_chain();
    let mut warnings = vec![];
    let mut a: Vec<String> = vec!["-y".into(), "-i".into(), p(&pr.video), "-i".into(), p(&pr.audio_file)];
    // The index of the new track among the output's audio streams.
    let n = match pr.mode {
        AudioTrackMode::Keep => {
            // The new audio becomes the stream right after the originals.
            let n = pr.original_audio_count;
            a.push_all(["-map", "0:v"]);
            if n > 0 {
                a.push_all(["-map", "0:a"]);
            }
            a.push_all(["-map", "1:a", "-c:v", "copy", "-c:a", "copy"]);
            a.push_all([format!("-c:a:{n}"), "aac".into(), format!("-b:a:{n}"), format!("{}k", pr.audio.bitrate_k)]);
            if pr.audio.mono {
                // only the new track: the original tracks are copied as they are
                a.push_all([format!("-ac:a:{n}"), "1".into()]);
            }
            if let Some(chain) = chain {
                a.push_all([format!("-filter:a:{n}"), chain]);
            }
            n
        }
        AudioTrackMode::Replace => {
            a.push_all(["-map", "0:v", "-map", "1:a", "-c:v", "copy"]);
            a.extend(pr.audio.aac_args());
            if let Some(chain) = chain {
                a.push_all(["-filter:a".to_string(), chain]);
            }
            if pr.original_audio_count > 1 {
                warnings.push(format!("The video has {} audio tracks; all of them are replaced by the new audio.", pr.original_audio_count));
            }
            0
        }
    };
    let title = match (pr.title.trim(), pr.mode) {
        ("", AudioTrackMode::Keep) => Some(DEFAULT_TITLE),
        ("", AudioTrackMode::Replace) => None,
        (t, _) => Some(t),
    };
    if let Some(title) = title {
        a.push_all([format!("-metadata:s:a:{n}"), format!("title={title}")]);
        if mp4 {
            // MP4 has no per-track "title"; players show the handler name instead.
            a.push_all([format!("-metadata:s:a:{n}"), format!("handler_name={title}")]);
        }
    }
    if pr.faststart && mp4 {
        a.extend(faststart_args());
    }
    a.push(p(&pr.output));
    warnings.extend(length_warning(pr.mode, pr.video_duration, pr.audio_duration));
    Ok(BuiltCommand { args: a, warnings, ..Default::default() }.with_loudnorm(&pr.audio))
}

fn fmt_len(s: f64) -> String {
    if s >= 120.0 {
        format!("{} min {:02.0} s", (s / 60.0).floor(), s % 60.0)
    } else {
        format!("{s:.1} s")
    }
}

/// A warning (never a block) when the new audio and the video differ by more than about a second.
/// Nothing is trimmed: the output runs to the longer of the two.
pub fn length_warning(mode: AudioTrackMode, video_s: Option<f64>, audio_s: Option<f64>) -> Option<String> {
    let (v, a) = (video_s?, audio_s?);
    let d = a - v;
    if d.abs() <= LENGTH_WARN_S {
        return None;
    }
    let by = fmt_len(d.abs());
    Some(if d > 0.0 {
        format!("The new audio is {by} longer than the video. The output runs to the longer of the two, so the picture holds its last frame until the audio ends. Nothing is trimmed.")
    } else {
        let silent = match mode {
            AudioTrackMode::Keep => format!("the new track is silent for the last {by}"),
            AudioTrackMode::Replace => format!("the last {by} have no sound"),
        };
        format!("The new audio is {by} shorter than the video. The output runs to the longer of the two, so {silent}. Nothing is trimmed.")
    })
}

/// Whether the audio file is already lossy (so re-encoding it to AAC costs some quality).
pub fn is_lossy(path: &Path) -> bool {
    crate::util::has_ext(path, LOSSY_EXTS)
}

/// Short note shown under a lossy audio file.
pub const LOSSY_NOTE: &str = "This file is already compressed. WAV or FLAC gives the best quality, because the audio is re-encoded to AAC.";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::common::CompressorPreset;

    fn base() -> AudioTrackParams {
        AudioTrackParams {
            video: "/in/v.mp4".into(),
            audio_file: "/in/c.wav".into(),
            output: "/out/v_with_commentary.mp4".into(),
            mode: AudioTrackMode::Keep,
            title: "Commentary Track".into(),
            audio: AudioEncode { bitrate_k: 160, ..Default::default() },
            faststart: true,
            original_audio_count: 1,
            video_duration: None,
            audio_duration: None,
        }
    }
    fn replace() -> AudioTrackParams {
        AudioTrackParams {
            video: "/v.mp4".into(),
            audio_file: "/n.wav".into(),
            output: "/o.mp4".into(),
            mode: AudioTrackMode::Replace,
            title: String::new(),
            audio: AudioEncode::default(),
            faststart: false,
            ..base()
        }
    }

    // Keep: the same arguments the old "Add Additional Audio Track" preset made.
    #[test]
    fn keep_one_original_track() {
        let b = build(&base()).unwrap();
        assert_eq!(
            b.args,
            vec!["-y", "-i", "/in/v.mp4", "-i", "/in/c.wav", "-map", "0:v", "-map", "0:a", "-map", "1:a", "-c:v", "copy",
                 "-c:a", "copy", "-c:a:1", "aac", "-b:a:1", "160k", "-metadata:s:a:1", "title=Commentary Track",
                 "-metadata:s:a:1", "handler_name=Commentary Track", "-movflags", "+faststart", "/out/v_with_commentary.mp4"]
        );
        assert!(b.warnings.is_empty() && b.loudnorm_measure.is_none());
    }
    #[test]
    fn keep_index_follows_original_count() {
        let mut pr = base();
        pr.original_audio_count = 2;
        let s = build(&pr).unwrap().args.join(" ");
        assert!(s.contains("-c:a:2 aac -b:a:2 160k -metadata:s:a:2 title=Commentary Track"));
        pr.original_audio_count = 0;
        let s = build(&pr).unwrap().args.join(" ");
        assert!(!s.contains("0:a"));
        assert!(s.contains("-c:a:0 aac"));
    }
    #[test]
    fn keep_blank_title_and_mkv() {
        let mut pr = base();
        pr.title = "  ".into();
        pr.output = "/o/x.mkv".into();
        let s = build(&pr).unwrap().args.join(" ");
        assert!(s.contains("-metadata:s:a:1 title=Additional audio") && !s.contains("handler_name") && !s.contains("faststart"), "{s}");
    }
    #[test]
    fn keep_filters_only_touch_the_new_track() {
        let mut pr = base();
        pr.audio.gain_db = 6.0;
        pr.audio.compressor = CompressorPreset::Medium;
        let s = build(&pr).unwrap().args.join(" ");
        assert!(s.contains("-c:a copy -c:a:1 aac -b:a:1 160k -filter:a:1 volume=6dB,acompressor=mode=downward"), "{s}");
        assert!(!s.contains("-filter:a "), "no filter on the original tracks: {s}");
    }
    #[test]
    fn keep_loudness_is_measured_in_a_first_pass() {
        let mut pr = base();
        pr.audio.loudness.enabled = true;
        let b = build(&pr).unwrap();
        let s = b.args.join(" ");
        assert!(s.contains("-filter:a:1 ") && s.contains(crate::cmd::loudnorm::LOUDNORM_APPLY_TOKEN), "{s}");
        let m = b.loudnorm_measure.expect("measure pass");
        assert!(m.args.join(" ").contains("-filter:a:1 loudnorm=") && m.args.ends_with(&["-f".into(), "null".into(), "-".into()]), "{:?}", m.args);
    }

    // Replace: the same arguments the old "Replace primary audio" preset made.
    #[test]
    fn replace_args() {
        let mut pr = replace();
        assert_eq!(build(&pr).unwrap().args.join(" "), "-y -i /v.mp4 -i /n.wav -map 0:v -map 1:a -c:v copy -c:a aac -b:a 192k /o.mp4");
        pr.audio.gain_db = 6.0;
        pr.audio.compressor = CompressorPreset::Medium;
        let s = build(&pr).unwrap().args.join(" ");
        assert!(s.contains("-filter:a volume=6dB,acompressor=mode=downward"));
        pr.audio.gain_db = 31.0;
        assert!(build(&pr).is_err());
    }
    #[test]
    fn replace_with_title_faststart_and_several_tracks() {
        let mut pr = replace();
        pr.title = "Voice".into();
        pr.faststart = true;
        pr.original_audio_count = 3;
        let b = build(&pr).unwrap();
        assert_eq!(
            b.args.join(" "),
            "-y -i /v.mp4 -i /n.wav -map 0:v -map 1:a -c:v copy -c:a aac -b:a 192k -metadata:s:a:0 title=Voice -metadata:s:a:0 handler_name=Voice -movflags +faststart /o.mp4"
        );
        assert_eq!(b.warnings, ["The video has 3 audio tracks; all of them are replaced by the new audio."]);
        assert!(!b.warnings.iter().any(|w| w.contains("WAV")));
    }

    #[test]
    fn length_warning_over_a_second_only() {
        let w = |m, v, a| length_warning(m, Some(v), Some(a));
        assert!(w(AudioTrackMode::Keep, 60.0, 61.0).is_none(), "exactly 1 s is fine");
        assert!(w(AudioTrackMode::Keep, 60.0, 59.2).is_none());
        let longer = w(AudioTrackMode::Replace, 60.0, 72.3).unwrap();
        assert!(longer.contains("12.3 s longer") && longer.contains("longer of the two") && longer.contains("last frame") && longer.contains("Nothing is trimmed"), "{longer}");
        let shorter = w(AudioTrackMode::Replace, 60.0, 50.0).unwrap();
        assert!(shorter.contains("10.0 s shorter") && shorter.contains("longer of the two") && shorter.contains("no sound"), "{shorter}");
        assert!(w(AudioTrackMode::Keep, 60.0, 50.0).unwrap().contains("new track is silent"));
        assert!(w(AudioTrackMode::Keep, 60.0, 200.0).unwrap().contains("2 min 20 s longer"));
        assert!(length_warning(AudioTrackMode::Keep, None, Some(5.0)).is_none() && length_warning(AudioTrackMode::Keep, Some(5.0), None).is_none());
        // it is only a warning: the command still builds, and is not trimmed
        let mut pr = base();
        pr.video_duration = Some(10.0);
        pr.audio_duration = Some(30.0);
        let b = build(&pr).unwrap();
        assert_eq!(b.warnings.len(), 1);
        assert!(!b.args.iter().any(|x| x == "-t" || x == "-shortest" || x == "-to"));
    }

    #[test]
    fn lossy_files_get_a_note() {
        for f in ["a.mp3", "a.AAC", "a.m4a", "a.ogg", "a.opus", "a.ac3", "a.wma"] {
            assert!(is_lossy(Path::new(f)), "{f}");
        }
        for f in ["a.wav", "a.flac", "a.mka"] {
            assert!(!is_lossy(Path::new(f)), "{f}");
        }
    }

    #[test]
    fn convert_to_mono_keep_only_the_new_track_and_replace_the_new_audio() {
        let mut pr = base();
        pr.audio.mono = true;
        let s = build(&pr).unwrap().args.join(" ");
        assert!(s.contains("-c:a copy -c:a:1 aac -b:a:1 160k -ac:a:1 1 "), "{s}");
        assert!(!s.contains("-ac 1"), "no global -ac that would touch the copied tracks: {s}");
        let mut pr = replace();
        pr.audio.mono = true;
        let s = build(&pr).unwrap().args.join(" ");
        assert!(s.contains("-c:a aac -b:a 192k -ac 1"), "{s}");
    }
}

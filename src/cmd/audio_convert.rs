//! "Convert audio": turn audio files (wav, mp3, flac, m4a, aac, ogg, opus, mka, ac3, wma) into
//! MP3, FLAC, WAV, AAC (M4A), Opus or Ogg Vorbis. One FFmpeg job per file.
//!
//! * Tags (title, artist, album, track, year, genre, comment …) are always carried over with
//!   `-map_metadata 0`. Ogg and Opus keep their tags on the audio stream rather than on the file,
//!   so the stream's tags are merged in too (`-map_metadata 0:s:a:0`).
//! * Cover art travels with MP3, FLAC and M4A: the picture is mapped by its stream index and copied
//!   (`-c:v copy`), and only when the probe found one, so a file with no cover never fails. WAV,
//!   Opus and Ogg Vorbis map the audio only.
//! * MP3 reuses the Join audio files model ([`Mp3Settings`]: CBR or LAME VBR V0–V9) and always writes
//!   ID3v2.3 tags (`-id3v2_version 3`), which Windows Explorer and older players read reliably.
//! * Gain, compressor, loudness, limiter and "Convert to mono" are the shared [`AudioEncode`] fields.
//! * Output naming never lets a job write over its own source (or over another job of the batch):
//!   see [`output_path`].

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::audio_join::Mp3Settings;
use super::codecs::Encoders;
use super::common::*;
use super::{p, ArgVec, BuiltCommand};
use crate::ffmpeg::probe::MediaInfo;
use crate::util::{ext_lower, same_path, stem};

/// What the converted file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ConvertFormat {
    /// .mp3 (libmp3lame)
    #[default]
    Mp3,
    /// .flac, lossless
    Flac,
    /// .wav, 16-bit or 24-bit PCM
    Wav,
    /// .m4a (AAC)
    Aac,
    /// .opus (libopus)
    Opus,
    /// .ogg (libvorbis)
    Vorbis,
}

impl ConvertFormat {
    /// The choices in the drop-down, in order.
    pub const ALL: [ConvertFormat; 6] = [ConvertFormat::Mp3, ConvertFormat::Flac, ConvertFormat::Wav, ConvertFormat::Aac, ConvertFormat::Opus, ConvertFormat::Vorbis];

    pub fn label(self) -> &'static str {
        match self {
            ConvertFormat::Mp3 => "MP3",
            ConvertFormat::Flac => "FLAC (lossless)",
            ConvertFormat::Wav => "WAV (uncompressed)",
            ConvertFormat::Aac => "AAC (M4A)",
            ConvertFormat::Opus => "Opus",
            ConvertFormat::Vorbis => "Ogg Vorbis",
        }
    }
    /// Short name for sentences.
    pub fn short(self) -> &'static str {
        match self {
            ConvertFormat::Mp3 => "MP3",
            ConvertFormat::Flac => "FLAC",
            ConvertFormat::Wav => "WAV",
            ConvertFormat::Aac => "AAC (M4A)",
            ConvertFormat::Opus => "Opus",
            ConvertFormat::Vorbis => "Ogg Vorbis",
        }
    }
    pub fn ext(self) -> &'static str {
        match self {
            ConvertFormat::Mp3 => "mp3",
            ConvertFormat::Flac => "flac",
            ConvertFormat::Wav => "wav",
            ConvertFormat::Aac => "m4a",
            ConvertFormat::Opus => "opus",
            ConvertFormat::Vorbis => "ogg",
        }
    }
    /// Lossy formats throw a little of the sound away to make the file small.
    pub fn is_lossy(self) -> bool {
        matches!(self, ConvertFormat::Mp3 | ConvertFormat::Aac | ConvertFormat::Opus | ConvertFormat::Vorbis)
    }
    /// Whether an embedded cover picture can travel with this format.
    pub fn keeps_cover(self) -> bool {
        matches!(self, ConvertFormat::Mp3 | ConvertFormat::Flac | ConvertFormat::Aac)
    }
}

/// WAV sample size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum WavDepth {
    /// `pcm_s16le`, what CDs and nearly every player use.
    #[default]
    Bits16,
    /// `pcm_s24le`, for studio work.
    Bits24,
}

impl WavDepth {
    pub fn label(self) -> &'static str {
        match self {
            WavDepth::Bits16 => "16-bit (CD quality, plays everywhere)",
            WavDepth::Bits24 => "24-bit (studio quality, bigger files)",
        }
    }
    pub fn codec(self) -> &'static str {
        match self {
            WavDepth::Bits16 => "pcm_s16le",
            WavDepth::Bits24 => "pcm_s24le",
        }
    }
}

/// Quality choices for every format. Only the ones of the chosen format are used; each format keeps
/// its own, so switching back and forth in the form loses nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConvertQuality {
    /// MP3: CBR or VBR V0–V9 (same as Join audio files).
    pub mp3: Mp3Settings,
    /// MP3 constant bitrate (kb/s), 8–320.
    pub mp3_k: u32,
    /// FLAC compression level 0 (fastest) to 8 (smallest).
    pub flac_level: u8,
    pub wav: WavDepth,
    /// AAC bitrate (kb/s).
    pub aac_k: u32,
    /// Opus bitrate (kb/s).
    pub opus_k: u32,
    /// Ogg Vorbis quality (`-q:a`), 0–10. 6 is about 192 kb/s.
    pub vorbis_q: u8,
}

impl Default for ConvertQuality {
    fn default() -> Self {
        ConvertQuality { mp3: Mp3Settings::default(), mp3_k: 192, flac_level: 5, wav: WavDepth::Bits16, aac_k: 192, opus_k: 128, vorbis_q: 6 }
    }
}

impl ConvertQuality {
    pub const FLAC_LEVEL_MAX: u8 = 8;
    pub const VORBIS_Q_MAX: u8 = 10;
    /// Rough average bitrate (kb/s) of Ogg Vorbis quality 0 to 10, stereo.
    pub const VORBIS_KBPS: [u32; 11] = [64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 500];

    pub fn vorbis_label(q: u8) -> String {
        let q = q.min(Self::VORBIS_Q_MAX);
        let kbps = Self::VORBIS_KBPS[q as usize];
        match q {
            6 => format!("Quality {q} (about {kbps} kbps, the usual choice)"),
            10 => format!("Quality {q} (best, about {kbps} kbps)"),
            _ => format!("Quality {q} (about {kbps} kbps)"),
        }
    }

    pub fn flac_label(level: u8) -> String {
        match level {
            0 => "0 (fastest, biggest file)".into(),
            5 => "5 (the usual choice)".into(),
            8 => "8 (slowest, smallest file)".into(),
            n => n.to_string(),
        }
    }

    pub fn validate(&self, format: ConvertFormat) -> Result<(), String> {
        match format {
            ConvertFormat::Mp3 if self.mp3.is_vbr() && self.mp3.quality > 9 => Err(format!("MP3 VBR quality must be 0–9 (it is {}).", self.mp3.quality)),
            ConvertFormat::Mp3 if !self.mp3.is_vbr() && !(8..=320).contains(&self.mp3_k) => Err(format!("MP3 bitrate must be 8–320 kbps (it is {}).", self.mp3_k)),
            ConvertFormat::Flac if self.flac_level > Self::FLAC_LEVEL_MAX => Err(format!("FLAC compression must be 0–8 (it is {}).", self.flac_level)),
            ConvertFormat::Aac if !(8..=1024).contains(&self.aac_k) => Err(format!("AAC bitrate must be 8–1024 kbps (it is {}).", self.aac_k)),
            ConvertFormat::Opus if !(6..=510).contains(&self.opus_k) => Err(format!("Opus bitrate must be 6–510 kbps (it is {}).", self.opus_k)),
            ConvertFormat::Vorbis if self.vorbis_q > Self::VORBIS_Q_MAX => Err(format!("Ogg Vorbis quality must be 0–10 (it is {}).", self.vorbis_q)),
            _ => Ok(()),
        }
    }

    /// Short phrase for the preview, e.g. `MP3 V2 VBR, about 190 kbps average` or `Opus 128 kbps`.
    pub fn describe(&self, format: ConvertFormat) -> String {
        match format {
            ConvertFormat::Mp3 => {
                if self.mp3.is_vbr() {
                    self.mp3.codec_label(self.mp3_k).replace(", about", " VBR, about")
                } else {
                    format!("MP3 {} kbps", self.mp3_k)
                }
            }
            ConvertFormat::Flac => format!("FLAC, compression level {}", self.flac_level),
            ConvertFormat::Wav => match self.wav {
                WavDepth::Bits16 => "WAV 16-bit".into(),
                WavDepth::Bits24 => "WAV 24-bit".into(),
            },
            ConvertFormat::Aac => format!("AAC {} kbps", self.aac_k),
            ConvertFormat::Opus => format!("Opus {} kbps", self.opus_k),
            ConvertFormat::Vorbis => format!("Ogg Vorbis quality {} (about {} kbps)", self.vorbis_q.min(10), Self::VORBIS_KBPS[self.vorbis_q.min(10) as usize]),
        }
    }
}

/// Amber warning when this FFmpeg lacks the encoder the format needs (MP3, Opus, Ogg Vorbis).
/// `None` when it is there, not needed, or the encoder list isn't known yet. Warn, don't block.
pub fn missing_encoder_warning(format: ConvertFormat, encoders: Option<&Encoders>) -> Option<String> {
    let enc = encoders?;
    let (label, name, has) = match format {
        ConvertFormat::Mp3 => ("MP3", "libmp3lame", enc.libmp3lame),
        ConvertFormat::Opus => ("Opus", "libopus", enc.libopus),
        ConvertFormat::Vorbis => ("Ogg Vorbis", "libvorbis", enc.libvorbis),
        _ => return None,
    };
    if has {
        return None;
    }
    Some(format!(
        "Your FFmpeg doesn't include the {label} encoder ({name}), so these jobs will fail. Pick another format or use an FFmpeg build that has it, such as the one the app can download."
    ))
}

/// True for a codec (as ffprobe names it) that is already compressed with loss.
pub fn is_lossy_codec(codec: &str) -> bool {
    let c = codec.to_ascii_lowercase();
    matches!(c.as_str(), "mp3" | "mp2" | "aac" | "vorbis" | "opus" | "ac3" | "eac3" | "dts") || c.starts_with("wma") && c != "wmalossless" || c.starts_with("aac_")
}

/// Plain-word note for a lossy source going to a lossy format. `None` when it does not apply.
pub fn lossy_note(name: &str, codec: &str, format: ConvertFormat) -> Option<String> {
    (format.is_lossy() && is_lossy_codec(codec)).then(|| {
        format!("{name} is already compressed ({codec}). Converting it to {} compresses it again, which can lose a little quality. WAV or FLAC files sound best as the starting point.", format.short())
    })
}

/// One input as far as converting is concerned.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ConvertInput {
    pub path: PathBuf,
    pub duration_s: Option<f64>,
    pub codec: String,
    pub sample_rate: Option<u32>,
    pub channels: Option<u32>,
    /// Bits per sample, when known (PCM and FLAC).
    pub bits: Option<u32>,
    /// Embedded cover picture: (stream index, codec name such as mjpeg or png).
    pub cover: Option<(u32, String)>,
    /// Audio tracks in the file (only the first is converted).
    pub audio_tracks: usize,
}

fn pcm_bits(codec: &str) -> Option<u32> {
    let rest = codec.strip_prefix("pcm_")?;
    let digits: String = rest.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

impl ConvertInput {
    pub fn from_info(path: &Path, i: &MediaInfo) -> Result<Self, String> {
        let a = i.of_type("audio").next().ok_or_else(|| "no audio found in this file".to_string())?;
        let duration_s = i.format_duration.filter(|d| *d > 0.0).or_else(|| a.duration.filter(|d| *d > 0.0));
        let bits = pcm_bits(&a.codec_name).or(a.bits_per_raw_sample);
        let cover = i.of_type("video").find(|s| s.attached_pic).map(|s| (s.index, s.codec_name.clone()));
        Ok(ConvertInput { path: path.to_path_buf(), duration_s, codec: a.codec_name.clone(), sample_rate: a.sample_rate, channels: a.channels, bits, cover, audio_tracks: i.of_type("audio").count() })
    }
    pub fn name(&self) -> String {
        self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }
    /// "mp3 44100 Hz stereo"
    pub fn describe(&self) -> String {
        let ch = match self.channels {
            Some(1) => "mono".to_string(),
            Some(2) => "stereo".to_string(),
            Some(n) => format!("{n} channels"),
            None => "? channels".to_string(),
        };
        format!("{} {} Hz {ch}", self.codec, self.sample_rate.unwrap_or(0))
    }
    /// The cover picture's stream index, when it is a picture type every tag format takes (JPEG, PNG).
    fn usable_cover(&self) -> Option<u32> {
        self.cover.as_ref().filter(|(_, c)| matches!(c.as_str(), "mjpeg" | "png")).map(|(i, _)| *i)
    }
}

/// `stem + suffix + "." + ext` in `out_dir` (blank = the input's own folder), never over a source
/// file (`all_inputs`) and never over an output already planned in this batch (`taken`).
/// Returns the path and, when it had to be changed, a plain-word note.
pub fn output_path(input: &Path, all_inputs: &[PathBuf], out_dir: &str, suffix: &str, ext: &str, taken: &[PathBuf]) -> (PathBuf, Option<String>) {
    let dir = if out_dir.trim().is_empty() { input.parent().map(Path::to_path_buf).unwrap_or_default() } else { PathBuf::from(out_dir.trim()) };
    let base = format!("{}{}", stem(input), suffix);
    let mk = |tag: &str| dir.join(format!("{base}{tag}.{ext}"));
    let first = mk("");
    let over_source = all_inputs.iter().any(|i| same_path(i, &first));
    let over_batch = taken.iter().any(|t| same_path(t, &first));
    if !over_source && !over_batch {
        return (first, None);
    }
    let taken_or_source = |c: &Path| all_inputs.iter().any(|i| same_path(i, c)) || taken.iter().any(|t| same_path(t, c));
    let tags: Vec<String> = if over_source {
        std::iter::once("_converted".to_string()).chain((2..1000).map(|n| format!("_converted_{n}"))).collect()
    } else {
        (2..1000).map(|n| format!("_{n}")).collect()
    };
    let chosen = tags.iter().map(|t| mk(t)).find(|c| !taken_or_source(c)).unwrap_or_else(|| mk("_converted_1000"));
    let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let note = if over_source {
        format!("{} would be saved over the file it is converted from, so it is saved as {} instead.", name(&first), name(&chosen))
    } else {
        format!("Another file in this batch is also saved as {}, so this one is saved as {}.", name(&first), name(&chosen))
    };
    (chosen, Some(note))
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConvertParams {
    pub input: ConvertInput,
    pub output: PathBuf,
    pub format: ConvertFormat,
    pub quality: ConvertQuality,
    /// Gain, compressor, loudness, limiter and Convert to mono (the bitrate and codec fields are not used here).
    pub audio: AudioEncode,
}

/// The encoder arguments of one format (no channel or filter arguments).
fn encoder_args(format: ConvertFormat, q: &ConvertQuality, input: &ConvertInput) -> Vec<String> {
    let mut a: Vec<String> = vec![];
    match format {
        ConvertFormat::Mp3 => a.extend(q.mp3.encoder_args(q.mp3_k)),
        ConvertFormat::Flac => {
            a.push_all(["-c:a", "flac", "-compression_level"]);
            a.push(q.flac_level.to_string());
            // keep 24-bit sources 24-bit, everything else 16-bit
            if input.bits.is_some_and(|b| b > 16) {
                a.push_all(["-sample_fmt", "s32", "-bits_per_raw_sample", "24"]);
            } else {
                a.push_all(["-sample_fmt", "s16"]);
            }
        }
        ConvertFormat::Wav => a.push_all(["-c:a", q.wav.codec()]),
        ConvertFormat::Aac => a.push_all(["-c:a", "aac", "-b:a", &format!("{}k", q.aac_k)]),
        ConvertFormat::Opus => a.push_all(["-c:a", "libopus", "-b:a", &format!("{}k", q.opus_k)]),
        ConvertFormat::Vorbis => a.push_all(["-c:a", "libvorbis", "-q:a", &q.vorbis_q.min(ConvertQuality::VORBIS_Q_MAX).to_string()]),
    }
    a
}

/// One FFmpeg command for one file.
pub fn build(pr: &ConvertParams) -> Result<BuiltCommand, String> {
    pr.audio.validate()?;
    pr.quality.validate(pr.format)?;
    let ext = ext_lower(&pr.output);
    if ext != pr.format.ext() {
        return Err(format!("The output file name must end in .{} for {}.", pr.format.ext(), pr.format.short()));
    }
    if same_path(&pr.input.path, &pr.output) {
        return Err(format!("The output would overwrite its own source file: {}", pr.input.path.display()));
    }
    let mut cmd = BuiltCommand::default();
    let mut a: Vec<String> = vec!["-y".into(), "-i".into(), p(&pr.input.path), "-map".into(), "0:a:0".into()];

    // cover art: only for the formats that carry it, only when there is one FFmpeg can copy
    let cover = pr.format.keeps_cover().then(|| pr.input.usable_cover()).flatten();
    match cover {
        Some(ix) => {
            a.push("-map".into());
            a.push(format!("0:{ix}"));
            a.push_all(["-c:v", "copy"]);
        }
        None => a.push("-vn".into()),
    }
    if pr.input.cover.is_some() {
        if !pr.format.keeps_cover() {
            cmd.warnings.push(format!("{} files can't hold a cover picture, so the cover art of {} is not kept. MP3, FLAC and M4A keep it.", pr.format.short(), pr.input.name()));
        } else if cover.is_none() {
            cmd.warnings.push(format!("The cover picture of {} is in a format that can't be copied into {}, so it is left out.", pr.input.name(), pr.format.short()));
        }
    }

    // tags: the file's own, plus the audio stream's (Ogg and Opus keep theirs there)
    a.push_all(["-map_metadata", "0", "-map_metadata", "0:s:a:0"]);
    if pr.input.path.extension().is_some_and(|e| e.eq_ignore_ascii_case("m4a")) && pr.format != ConvertFormat::Aac {
        // the MP4 container's own labels are not tags
        a.push_all(["-metadata", "major_brand=", "-metadata", "minor_version=", "-metadata", "compatible_brands="]);
    }
    if pr.format == ConvertFormat::Mp3 {
        a.push_all(["-id3v2_version", "3"]);
    }

    let mut audio = pr.audio.clone();
    audio.source_sample_rate = pr.input.sample_rate;
    if let Some(f) = audio.filter_chain() {
        a.push_all(["-filter:a", f.as_str()]);
    }
    a.extend(encoder_args(pr.format, &pr.quality, &pr.input));
    if audio.mono {
        a.push_all(["-ac", "1"]);
    }
    a.push(p(&pr.output));
    cmd.args = a;

    let layout = if audio.mono { ", mono" } else { "" };
    cmd.warnings.insert(0, format!("{}{layout}. Tags{} are kept.", pr.quality.describe(pr.format), if cover.is_some() { " and cover art" } else { "" }));
    if let Some(n) = lossy_note(&pr.input.name(), &pr.input.codec, pr.format) {
        cmd.warnings.push(n);
    }
    if pr.input.audio_tracks > 1 {
        cmd.warnings.push(format!("{} has more than one audio track. Only the first is converted.", pr.input.name()));
    }
    Ok(cmd.with_loudnorm(&audio))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(name: &str, codec: &str) -> ConvertInput {
        ConvertInput { path: PathBuf::from(format!("/music/{name}")), duration_s: Some(180.0), codec: codec.into(), sample_rate: Some(44100), channels: Some(2), bits: pcm_bits(codec), cover: None, audio_tracks: 1 }
    }
    fn params(i: ConvertInput, format: ConvertFormat, out: &str) -> ConvertParams {
        ConvertParams { input: i, output: PathBuf::from(out), format, quality: ConvertQuality::default(), audio: AudioEncode::default() }
    }
    fn has(args: &[String], pair: [&str; 2]) -> bool {
        args.windows(2).any(|w| w[0] == pair[0] && w[1] == pair[1])
    }
    fn with_cover(mut i: ConvertInput, codec: &str) -> ConvertInput {
        i.cover = Some((1, codec.into()));
        i
    }

    #[test]
    fn formats_extensions_and_lossiness() {
        let ext: Vec<&str> = ConvertFormat::ALL.iter().map(|f| f.ext()).collect();
        assert_eq!(ext, ["mp3", "flac", "wav", "m4a", "opus", "ogg"]);
        assert_eq!(ConvertFormat::ALL.map(|f| f.is_lossy()), [true, false, false, true, true, true]);
        assert_eq!(ConvertFormat::ALL.map(|f| f.keeps_cover()), [true, true, false, true, false, false]);
        assert_eq!(ConvertFormat::default(), ConvertFormat::Mp3);
    }

    #[test]
    fn mp3_cbr_command_keeps_tags_and_writes_id3v2_3() {
        let b = build(&params(input("song.flac", "flac"), ConvertFormat::Mp3, "/o/song.mp3")).unwrap();
        assert_eq!(
            b.args,
            ["-y", "-i", "/music/song.flac", "-map", "0:a:0", "-vn", "-map_metadata", "0", "-map_metadata", "0:s:a:0", "-id3v2_version", "3", "-c:a", "libmp3lame", "-b:a", "192k", "/o/song.mp3"]
        );
        assert_eq!(b.warnings[0], "MP3 192 kbps. Tags are kept.");
        assert!(b.loudnorm_measure.is_none());
    }

    #[test]
    fn mp3_vbr_uses_the_join_audio_quality_numbers() {
        let mut pr = params(input("song.wav", "pcm_s16le"), ConvertFormat::Mp3, "/o/song.mp3");
        pr.quality.mp3 = Mp3Settings { mode: crate::cmd::audio_join::Mp3RateMode::Vbr, quality: 2 };
        let b = build(&pr).unwrap();
        assert!(has(&b.args, ["-c:a", "libmp3lame"]) && has(&b.args, ["-q:a", "2"]));
        assert!(!b.args.contains(&"-b:a".to_string()));
        assert!(has(&b.args, ["-id3v2_version", "3"]));
        assert_eq!(b.warnings[0], "MP3 V2 VBR, about 190 kbps average. Tags are kept.");
        for (q, ok) in [(0u8, true), (9, true), (10, false)] {
            pr.quality.mp3.quality = q;
            assert_eq!(build(&pr).is_ok(), ok, "V{q}");
        }
        pr.quality.mp3 = Mp3Settings::default();
        pr.quality.mp3_k = 321;
        assert!(build(&pr).unwrap_err().contains("320"));
    }

    #[test]
    fn id3v2_3_is_only_for_mp3() {
        for f in ConvertFormat::ALL {
            let out = format!("/o/s.{}", f.ext());
            let b = build(&params(input("s.wav", "pcm_s16le"), f, &out)).unwrap();
            assert_eq!(b.args.contains(&"-id3v2_version".to_string()), f == ConvertFormat::Mp3, "{f:?}");
            assert!(has(&b.args, ["-map_metadata", "0"]), "{f:?}");
            assert!(has(&b.args, ["-map", "0:a:0"]), "{f:?}");
        }
    }

    #[test]
    fn flac_level_and_bit_depth() {
        let mut pr = params(input("a.wav", "pcm_s16le"), ConvertFormat::Flac, "/o/a.flac");
        let b = build(&pr).unwrap();
        assert!(has(&b.args, ["-c:a", "flac"]) && has(&b.args, ["-compression_level", "5"]) && has(&b.args, ["-sample_fmt", "s16"]));
        assert_eq!(b.warnings[0], "FLAC, compression level 5. Tags are kept.");
        pr.quality.flac_level = 8;
        assert!(has(&build(&pr).unwrap().args, ["-compression_level", "8"]));
        pr.quality.flac_level = 9;
        assert!(build(&pr).unwrap_err().contains("0–8"));
        // a 24-bit source stays 24-bit
        let pr = params(input("b.wav", "pcm_s24le"), ConvertFormat::Flac, "/o/b.flac");
        let b = build(&pr).unwrap();
        assert!(has(&b.args, ["-sample_fmt", "s32"]) && has(&b.args, ["-bits_per_raw_sample", "24"]));
    }

    #[test]
    fn wav_depth() {
        let mut pr = params(input("a.mp3", "mp3"), ConvertFormat::Wav, "/o/a.wav");
        assert!(has(&build(&pr).unwrap().args, ["-c:a", "pcm_s16le"]));
        pr.quality.wav = WavDepth::Bits24;
        let b = build(&pr).unwrap();
        assert!(has(&b.args, ["-c:a", "pcm_s24le"]));
        assert_eq!(b.warnings[0], "WAV 24-bit. Tags are kept.");
        assert!(!b.warnings.iter().any(|w| w.contains("already compressed")), "WAV is not lossy: {:?}", b.warnings);
    }

    #[test]
    fn aac_opus_and_vorbis_arguments() {
        let mut pr = params(input("a.wav", "pcm_s16le"), ConvertFormat::Aac, "/o/a.m4a");
        assert!(has(&build(&pr).unwrap().args, ["-b:a", "192k"]) && has(&build(&pr).unwrap().args, ["-c:a", "aac"]));
        pr.quality.aac_k = 256;
        assert!(has(&build(&pr).unwrap().args, ["-b:a", "256k"]));
        pr.quality.aac_k = 2000;
        assert!(build(&pr).is_err());

        let mut pr = params(input("a.wav", "pcm_s16le"), ConvertFormat::Opus, "/o/a.opus");
        let b = build(&pr).unwrap();
        assert!(has(&b.args, ["-c:a", "libopus"]) && has(&b.args, ["-b:a", "128k"]));
        pr.quality.opus_k = 600;
        assert!(build(&pr).unwrap_err().contains("510"));

        let mut pr = params(input("a.wav", "pcm_s16le"), ConvertFormat::Vorbis, "/o/a.ogg");
        let b = build(&pr).unwrap();
        assert!(has(&b.args, ["-c:a", "libvorbis"]) && has(&b.args, ["-q:a", "6"]));
        assert_eq!(b.warnings[0], "Ogg Vorbis quality 6 (about 192 kbps). Tags are kept.");
        pr.quality.vorbis_q = 11;
        assert!(build(&pr).is_err());
    }

    #[test]
    fn cover_art_is_mapped_only_where_it_is_kept() {
        for (f, kept) in [(ConvertFormat::Mp3, true), (ConvertFormat::Flac, true), (ConvertFormat::Aac, true), (ConvertFormat::Wav, false), (ConvertFormat::Opus, false), (ConvertFormat::Vorbis, false)] {
            let out = format!("/o/s.{}", f.ext());
            let b = build(&params(with_cover(input("s.mp3", "mp3"), "mjpeg"), f, &out)).unwrap();
            assert_eq!(has(&b.args, ["-map", "0:1"]), kept, "{f:?}: {:?}", b.args);
            assert_eq!(has(&b.args, ["-c:v", "copy"]), kept, "{f:?}");
            assert_eq!(b.args.contains(&"-vn".to_string()), !kept, "{f:?}: audio only means -vn");
            assert_eq!(b.warnings.iter().any(|w| w.contains("can't hold a cover picture")), !kept, "{f:?}: {:?}", b.warnings);
            assert_eq!(b.warnings[0].contains("cover art"), kept, "{f:?}");
        }
        // no cover in the file: nothing is mapped, so FFmpeg has nothing to fail on
        let b = build(&params(input("s.mp3", "mp3"), ConvertFormat::Flac, "/o/s.flac")).unwrap();
        assert!(!b.args.contains(&"-c:v".to_string()) && b.args.contains(&"-vn".to_string()));
        assert!(!b.warnings.iter().any(|w| w.contains("cover")), "{:?}", b.warnings);
        // a cover FFmpeg can't copy into the tag is left out, with a note
        let b = build(&params(with_cover(input("s.ogg", "vorbis"), "webp"), ConvertFormat::Mp3, "/o/s.mp3")).unwrap();
        assert!(!b.args.contains(&"-c:v".to_string()) && b.warnings.iter().any(|w| w.contains("is in a format that can't be copied")), "{:?}", b.warnings);
        // the picture is found by its stream index, not by position
        let mut i = input("s.mp3", "mp3");
        i.cover = Some((3, "png".into()));
        assert!(has(&build(&params(i, ConvertFormat::Aac, "/o/s.m4a")).unwrap().args, ["-map", "0:3"]));
    }

    #[test]
    fn mono_is_ac_1_and_off_by_default() {
        let mut pr = params(input("a.wav", "pcm_s16le"), ConvertFormat::Mp3, "/o/a.mp3");
        assert!(!build(&pr).unwrap().args.contains(&"-ac".to_string()), "channels are kept by default");
        pr.audio.mono = true;
        for f in ConvertFormat::ALL {
            pr.format = f;
            pr.output = PathBuf::from(format!("/o/a.{}", f.ext()));
            let b = build(&pr).unwrap();
            let i = b.args.iter().position(|a| a == "-ac").unwrap_or_else(|| panic!("{f:?}: {:?}", b.args));
            assert_eq!(b.args[i + 1], "1");
            assert_eq!(&b.args[i + 2..], [pr.output.to_string_lossy().to_string()], "-ac 1 is the last option before the output");
            assert!(b.warnings[0].contains(", mono."), "{:?}", b.warnings);
        }
    }

    #[test]
    fn shared_audio_chain_is_used_as_it_is() {
        let mut pr = params(input("a.wav", "pcm_s16le"), ConvertFormat::Aac, "/o/a.m4a");
        pr.audio.gain_db = 3.0;
        let b = build(&pr).unwrap();
        assert!(has(&b.args, ["-filter:a", &pr.audio.filter_chain().unwrap()]), "{:?}", b.args);
        assert!(b.args.iter().any(|a| a == "volume=3dB"));
        assert!(b.loudnorm_measure.is_none());
        // loudness: the shared two-pass measure is planned, with the source rate for the resample
        pr.audio.loudness = crate::cmd::loudnorm::LoudnessNorm { enabled: true, ..Default::default() };
        pr.input.sample_rate = Some(48000);
        let b = build(&pr).unwrap();
        let m = b.loudnorm_measure.as_ref().expect("loudness measure");
        assert_eq!(m.sample_rate, 48000);
        assert!(b.args.iter().any(|a| a.contains(crate::cmd::loudnorm::LOUDNORM_APPLY_TOKEN) && a.contains("aresample=48000")), "{:?}", b.args);
        assert!(b.warnings.iter().any(|w| w.contains("Loudness is measured in a first pass")), "{:?}", b.warnings);
    }

    #[test]
    fn ogg_and_opus_sources_keep_their_stream_tags() {
        // Ogg and Opus store tags on the audio stream: the stream's tags are merged into the file's
        let b = build(&params(input("a.opus", "opus"), ConvertFormat::Flac, "/o/a.flac")).unwrap();
        assert!(b.args.windows(4).any(|w| w == ["-map_metadata", "0", "-map_metadata", "0:s:a:0"]), "{:?}", b.args);
    }

    #[test]
    fn m4a_labels_are_not_copied_as_tags() {
        let b = build(&params(input("a.m4a", "aac"), ConvertFormat::Mp3, "/o/a.mp3")).unwrap();
        assert!(has(&b.args, ["-metadata", "major_brand="]) && has(&b.args, ["-metadata", "compatible_brands="]));
        let b = build(&params(input("a.m4a", "aac"), ConvertFormat::Aac, "/o/a_x.m4a")).unwrap();
        assert!(!b.args.contains(&"-metadata".to_string()), "M4A to M4A keeps the container's labels");
        let b = build(&params(input("a.flac", "flac"), ConvertFormat::Mp3, "/o/a.mp3")).unwrap();
        assert!(!b.args.contains(&"-metadata".to_string()));
    }

    #[test]
    fn lossy_to_lossy_is_a_note_never_a_block() {
        for codec in ["mp3", "aac", "vorbis", "opus", "ac3", "wmav2"] {
            assert!(is_lossy_codec(codec), "{codec}");
        }
        for codec in ["flac", "alac", "pcm_s16le", "pcm_s24le", "wmalossless"] {
            assert!(!is_lossy_codec(codec), "{codec}");
        }
        let b = build(&params(input("song.mp3", "mp3"), ConvertFormat::Opus, "/o/song.opus")).unwrap();
        let note = b.warnings.iter().find(|w| w.contains("already compressed")).expect("note");
        assert!(note.starts_with("song.mp3 is already compressed (mp3)") && note.contains("Opus") && note.contains("WAV or FLAC"), "{note}");
        for (codec, f) in [("flac", ConvertFormat::Mp3), ("pcm_s16le", ConvertFormat::Opus), ("mp3", ConvertFormat::Flac), ("aac", ConvertFormat::Wav)] {
            let out = format!("/o/x.{}", f.ext());
            let b = build(&params(input("x.src", codec), f, &out)).unwrap();
            assert!(!b.warnings.iter().any(|w| w.contains("already compressed")), "{codec} -> {f:?}: {:?}", b.warnings);
        }
    }

    #[test]
    fn output_extension_must_match_and_source_is_never_overwritten() {
        let e = build(&params(input("a.wav", "pcm_s16le"), ConvertFormat::Mp3, "/o/a.wav")).unwrap_err();
        assert!(e.contains(".mp3"), "{e}");
        let e = build(&params(input("a.mp3", "mp3"), ConvertFormat::Mp3, "/music/a.mp3")).unwrap_err();
        assert!(e.contains("overwrite its own source"), "{e}");
    }

    #[test]
    fn output_path_follows_the_source_folder_or_the_chosen_one() {
        let ins = vec![PathBuf::from("/music/a.wav"), PathBuf::from("/music/sub/b.flac")];
        let (o, n) = output_path(&ins[0], &ins, "", "", "mp3", &[]);
        assert_eq!((o, n), (PathBuf::from("/music/a.mp3"), None));
        let (o, _) = output_path(&ins[1], &ins, "", "_x", "mp3", &[]);
        assert_eq!(o, PathBuf::from("/music/sub/b_x.mp3"));
        let (o, _) = output_path(&ins[1], &ins, "/out", "", "ogg", &[]);
        assert_eq!(o, PathBuf::from("/out/b.ogg"));
        let (o, _) = output_path(&ins[1], &ins, "  /out  ", "", "ogg", &[]);
        assert_eq!(o, PathBuf::from("/out/b.ogg"), "the folder box is trimmed");
    }

    #[test]
    fn same_name_in_the_same_folder_gets_converted_added() {
        let ins = vec![PathBuf::from("/music/song.mp3")];
        let (o, n) = output_path(&ins[0], &ins, "", "", "mp3", &[]);
        assert_eq!(o, PathBuf::from("/music/song_converted.mp3"));
        assert_eq!(n.unwrap(), "song.mp3 would be saved over the file it is converted from, so it is saved as song_converted.mp3 instead.");
        // the source of another file in the batch is protected too: a.wav -> a.flac would hit a.flac
        let ins = vec![PathBuf::from("/m/a.wav"), PathBuf::from("/m/a.flac")];
        let (o, n) = output_path(&ins[0], &ins, "", "", "flac", &[]);
        assert_eq!(o, PathBuf::from("/m/a_converted.flac"));
        assert!(n.is_some());
        // and an earlier output
        let (o, _) = output_path(&ins[0], &ins, "", "", "flac", &[PathBuf::from("/m/a_converted.flac")]);
        assert_eq!(o, PathBuf::from("/m/a_converted_2.flac"));
    }

    #[test]
    fn two_files_with_one_output_name_do_not_collide() {
        let ins = vec![PathBuf::from("/m/song.wav"), PathBuf::from("/m/song.ogg")];
        let (first, n1) = output_path(&ins[0], &ins, "/out", "", "mp3", &[]);
        assert_eq!((first.clone(), n1), (PathBuf::from("/out/song.mp3"), None));
        let (second, n2) = output_path(&ins[1], &ins, "/out", "", "mp3", &[first]);
        assert_eq!(second, PathBuf::from("/out/song_2.mp3"));
        assert_eq!(n2.unwrap(), "Another file in this batch is also saved as song.mp3, so this one is saved as song_2.mp3.");
    }

    #[test]
    fn encoder_warning_names_the_missing_encoder() {
        let none = Encoders::default();
        assert!(missing_encoder_warning(ConvertFormat::Mp3, Some(&none)).unwrap().contains("libmp3lame"));
        assert!(missing_encoder_warning(ConvertFormat::Opus, Some(&none)).unwrap().contains("libopus"));
        assert!(missing_encoder_warning(ConvertFormat::Vorbis, Some(&none)).unwrap().contains("libvorbis"));
        for f in [ConvertFormat::Flac, ConvertFormat::Wav, ConvertFormat::Aac] {
            assert!(missing_encoder_warning(f, Some(&none)).is_none(), "{f:?} is built into FFmpeg");
        }
        assert!(missing_encoder_warning(ConvertFormat::Mp3, None).is_none(), "not checked yet");
        let all = Encoders { libmp3lame: true, libopus: true, libvorbis: true, ..Default::default() };
        assert!(missing_encoder_warning(ConvertFormat::Vorbis, Some(&all)).is_none());
    }

    #[test]
    fn quality_labels_and_defaults() {
        let q = ConvertQuality::default();
        assert_eq!((q.mp3_k, q.flac_level, q.aac_k, q.opus_k, q.vorbis_q), (192, 5, 192, 128, 6));
        assert_eq!(q.wav, WavDepth::Bits16);
        assert_eq!(ConvertQuality::vorbis_label(6), "Quality 6 (about 192 kbps, the usual choice)");
        assert_eq!(ConvertQuality::vorbis_label(3), "Quality 3 (about 112 kbps)");
        assert_eq!(ConvertQuality::flac_label(5), "5 (the usual choice)");
        // older or partial saved settings fill in the rest
        let q: ConvertQuality = serde_json::from_str(r#"{"opus_k": 96}"#).unwrap();
        assert_eq!((q.opus_k, q.aac_k, q.vorbis_q), (96, 192, 6));
    }

    #[test]
    fn extra_audio_tracks_are_noted() {
        let mut i = input("movie.mka", "aac");
        i.audio_tracks = 2;
        let b = build(&params(i, ConvertFormat::Flac, "/o/movie.flac")).unwrap();
        assert!(b.warnings.iter().any(|w| w.contains("Only the first is converted")));
    }
}

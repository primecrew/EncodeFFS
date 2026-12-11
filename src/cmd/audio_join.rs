//! "Join audio files": concatenate several audio-only files (wav, mp3, flac, m4a, phone
//! voice notes such as .amr / .3ga / .opus, and so on) into one audio file.
//!
//! Two paths, chosen by [`plan`]:
//!
//! * **Lossless** – concat demuxer, stream copy: `-f concat -safe 0 -i <list> -map 0:a:0 -c copy`.
//!   Only when every file has the same codec, sample rate and channel count, the output
//!   container can hold that codec, and nothing needs processing (no gain, loudness,
//!   compressor or limiter, and the user didn't ask for a re-encode).
//! * **Re-encode** – concat filter. Every file is converted to one sample rate and channel
//!   layout (the highest rate among the files, mono only when every file is mono), joined,
//!   run through the shared audio chain ([`AudioEncode::filter_chain`]: gain, compressor,
//!   loudness, limiter), then encoded for the chosen [`AudioFormat`].
//!
//! The picture of a cover-art file is dropped (only the first audio stream of each file is
//! used). AMR is decoded natively by FFmpeg; the app never encodes AMR.
//! Optional chapters: one per input (titled with the file name) for the formats that hold
//! them (M4A, MP3, Opus, MKA); the chapter writer is the same one video Join uses.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::chapters;
use super::codecs::Encoders;
use super::common::*;
use super::join::{concat_list, file_chapters};
use super::{p, ArgVec, BuiltCommand};
use crate::ffmpeg::probe::MediaInfo;

/// What the joined file is: container and, for a re-encode, the codec.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AudioFormat {
    /// Same kind as the first file (WAV for PCM, FLAC, MP3, M4A for AAC, Opus); anything else becomes M4A (AAC).
    #[default]
    Same,
    /// .m4a, AAC
    M4a,
    /// .mp3
    Mp3,
    /// .opus
    Opus,
    /// .flac
    Flac,
    /// .wav, 16-bit PCM (24-bit when a source is deeper)
    Wav,
    /// .mka (Matroska audio); re-encodes to AAC
    Mka,
}

impl AudioFormat {
    /// The choices in the drop-down, in order.
    pub const ALL: [AudioFormat; 7] = [AudioFormat::Same, AudioFormat::M4a, AudioFormat::Mp3, AudioFormat::Opus, AudioFormat::Flac, AudioFormat::Wav, AudioFormat::Mka];

    pub fn label(self) -> &'static str {
        match self {
            AudioFormat::Same => "Same as the first file",
            AudioFormat::M4a => "M4A (AAC)",
            AudioFormat::Mp3 => "MP3",
            AudioFormat::Opus => "Opus (.opus)",
            AudioFormat::Flac => "FLAC (lossless)",
            AudioFormat::Wav => "WAV (uncompressed)",
            AudioFormat::Mka => "MKA (Matroska audio, AAC)",
        }
    }
    /// Short name used in sentences.
    pub fn short(self) -> &'static str {
        match self {
            AudioFormat::Same => "the same kind as the first file",
            AudioFormat::M4a => "M4A (AAC)",
            AudioFormat::Mp3 => "MP3",
            AudioFormat::Opus => "Opus",
            AudioFormat::Flac => "FLAC",
            AudioFormat::Wav => "WAV",
            AudioFormat::Mka => "MKA",
        }
    }
    /// File extension of a concrete format (`Same` has none: resolve it first).
    pub fn ext(self) -> &'static str {
        match self {
            AudioFormat::Same | AudioFormat::M4a => "m4a",
            AudioFormat::Mp3 => "mp3",
            AudioFormat::Opus => "opus",
            AudioFormat::Flac => "flac",
            AudioFormat::Wav => "wav",
            AudioFormat::Mka => "mka",
        }
    }
    /// Whether the container can hold one chapter per file.
    pub fn has_chapters(self) -> bool {
        matches!(self, AudioFormat::Same | AudioFormat::M4a | AudioFormat::Mp3 | AudioFormat::Opus | AudioFormat::Mka)
    }
    /// True when this container can hold `codec` as it is (stream copy).
    pub fn holds(self, codec: &str) -> bool {
        match self {
            AudioFormat::Same => false,
            AudioFormat::M4a => matches!(codec, "aac" | "alac"),
            AudioFormat::Mp3 => codec == "mp3",
            AudioFormat::Opus => codec == "opus",
            AudioFormat::Flac => codec == "flac",
            AudioFormat::Wav => matches!(codec, "pcm_s16le" | "pcm_s24le" | "pcm_s32le" | "pcm_u8" | "pcm_f32le" | "pcm_f64le" | "pcm_alaw" | "pcm_mulaw"),
            // Matroska keeps nearly anything, AMR voice notes included
            AudioFormat::Mka => true,
        }
    }
}


/// How an MP3 re-encode spends its bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Mp3RateMode {
    /// Fixed bitrate (`-b:a`), the default, same as before.
    #[default]
    Cbr,
    /// LAME VBR quality (`-q:a` 0–9). V0 is best, V9 is smallest.
    Vbr,
}

impl Mp3RateMode {
    pub fn label(self) -> &'static str {
        match self {
            Mp3RateMode::Cbr => "Constant bitrate (CBR)",
            Mp3RateMode::Vbr => "Variable bitrate (VBR) quality",
        }
    }
}

/// MP3 rate settings for a re-encode. Unused when the output is not MP3, and when the join is lossless.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mp3Settings {
    pub mode: Mp3RateMode,
    /// LAME VBR quality 0–9 (V0 best). Used only when `mode` is [`Mp3RateMode::Vbr`]. Default is 2.
    pub quality: u8,
}

impl Default for Mp3Settings {
    fn default() -> Self {
        Mp3Settings { mode: Mp3RateMode::Cbr, quality: 2 }
    }
}

impl Mp3Settings {
    /// Approximate average bitrate (kbps) for each VBR quality, typical stereo.
    pub const VBR_KBPS: [u32; 10] = [245, 220, 190, 175, 165, 145, 130, 115, 100, 85];

    pub fn clamped_quality(self) -> u8 {
        self.quality.min(9)
    }
    pub fn is_vbr(self) -> bool {
        self.mode == Mp3RateMode::Vbr
    }
    /// Drop-down label, e.g. `V2 (about 190 kbps average)`.
    pub fn quality_label(q: u8) -> String {
        let q = q.min(9);
        let kbps = Self::VBR_KBPS[q as usize];
        match q {
            0 => format!("V0 (best, about {kbps} kbps average)"),
            9 => format!("V9 (smallest, about {kbps} kbps average)"),
            _ => format!("V{q} (about {kbps} kbps average)"),
        }
    }
    /// Short phrase for the plan summary, e.g. `MP3 V2, about 190 kbps average` or `MP3 192 kbps`.
    pub fn codec_label(self, bitrate_k: u32) -> String {
        if self.is_vbr() {
            let q = self.clamped_quality();
            format!("MP3 V{q}, about {} kbps average", Self::VBR_KBPS[q as usize])
        } else {
            format!("MP3 {bitrate_k} kbps")
        }
    }
    /// `-c:a libmp3lame` plus either `-q:a N` or `-b:a Nk`.
    pub fn encoder_args(self, bitrate_k: u32) -> Vec<String> {
        if self.is_vbr() {
            vec!["-c:a".into(), "libmp3lame".into(), "-q:a".into(), self.clamped_quality().to_string()]
        } else {
            vec!["-c:a".into(), "libmp3lame".into(), "-b:a".into(), format!("{bitrate_k}k")]
        }
    }
}

/// The format `Same` stands for, from the first file's codec.
pub fn same_format_for(codec: &str) -> AudioFormat {
    match codec {
        c if c.starts_with("pcm_") => AudioFormat::Wav,
        "flac" => AudioFormat::Flac,
        "mp3" => AudioFormat::Mp3,
        "aac" | "alac" => AudioFormat::M4a,
        "opus" => AudioFormat::Opus,
        // amr, vorbis, ac3, wma ...: no matching output, so AAC in an M4A
        _ => AudioFormat::M4a,
    }
}


/// Amber warning when a re-encode needs MP3 or Opus and this FFmpeg has no matching encoder.
/// Returns `None` when the encoder is present, the format does not need one, the join is a
/// lossless copy, or the encoder list is not known yet. Warn, don't block: the job can still run.
pub fn missing_encoder_warning(format: AudioFormat, will_encode: bool, encoders: Option<&Encoders>) -> Option<String> {
    if !will_encode {
        return None;
    }
    let enc = encoders?;
    let (label, name, has) = match format {
        AudioFormat::Mp3 => ("MP3", "libmp3lame", enc.libmp3lame),
        AudioFormat::Opus => ("Opus", "libopus", enc.libopus),
        _ => return None,
    };
    if has {
        return None;
    }
    Some(format!(
        "Your FFmpeg doesn't include the {label} encoder ({name}), so this job will fail. Pick another format or use an FFmpeg build that has it, such as the one the app can download."
    ))
}

/// Resolve `Same` against the inputs; other formats stay as chosen.
pub fn resolve_format(format: AudioFormat, inputs: &[AudioJoinInput]) -> AudioFormat {
    match (format, inputs.first()) {
        (AudioFormat::Same, Some(f)) => same_format_for(&f.codec),
        (AudioFormat::Same, None) => AudioFormat::M4a,
        (f, _) => f,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AudioJoinMethod {
    /// Lossless when the files allow it, otherwise re-encode.
    #[default]
    Auto,
    /// Always re-encode.
    Reencode,
}
impl AudioJoinMethod {
    pub fn label(self) -> &'static str {
        match self {
            AudioJoinMethod::Auto => "Lossless when possible, otherwise re-encode (recommended)",
            AudioJoinMethod::Reencode => "Always re-encode",
        }
    }
}

/// One input as far as joining audio is concerned.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AudioJoinInput {
    pub path: PathBuf,
    pub duration_s: f64,
    pub codec: String,
    pub sample_rate: Option<u32>,
    pub channels: Option<u32>,
    /// Bits per sample, when known (PCM and FLAC).
    pub bits: Option<u32>,
    pub audio_tracks: usize,
}

fn pcm_bits(codec: &str) -> Option<u32> {
    let rest = codec.strip_prefix("pcm_")?;
    let digits: String = rest.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

impl AudioJoinInput {
    pub fn from_info(path: &Path, i: &MediaInfo) -> Result<Self, String> {
        let a = i.of_type("audio").next().ok_or_else(|| "no audio found in this file".to_string())?;
        // the concat demuxer advances by the container duration, so prefer it
        let duration_s = i.format_duration.filter(|d| *d > 0.0).or_else(|| a.duration.filter(|d| *d > 0.0)).ok_or_else(|| "duration unknown".to_string())?;
        let bits = pcm_bits(&a.codec_name).or(a.bits_per_raw_sample);
        Ok(AudioJoinInput { path: path.to_path_buf(), duration_s, codec: a.codec_name.clone(), sample_rate: a.sample_rate, channels: a.channels, bits, audio_tracks: i.of_type("audio").count() })
    }
    pub fn name(&self) -> String {
        self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }
    /// "aac 44100 Hz mono"
    pub fn describe(&self) -> String {
        let ch = match self.channels {
            Some(1) => "mono".to_string(),
            Some(2) => "stereo".to_string(),
            Some(n) => format!("{n} channels"),
            None => "? channels".to_string(),
        };
        format!("{} {} Hz {ch}", self.codec, self.sample_rate.unwrap_or(0))
    }
}

pub fn total_duration(inputs: &[AudioJoinInput]) -> f64 {
    inputs.iter().map(|f| f.duration_s).sum()
}

/// Plain-word reasons the files can't be copied as they are into `format` (compared with the first file).
pub fn lossless_blockers(inputs: &[AudioJoinInput], format: AudioFormat) -> Vec<String> {
    let Some(first) = inputs.first() else { return vec![] };
    let mut out = vec![];
    for f in &inputs[1..] {
        let n = f.name();
        if f.codec != first.codec {
            out.push(format!("{n}: {} audio, the first file is {}", f.codec, first.codec));
        } else if f.sample_rate != first.sample_rate {
            out.push(format!("{n}: {} Hz, the first file is {} Hz", f.sample_rate.unwrap_or(0), first.sample_rate.unwrap_or(0)));
        } else if f.channels != first.channels {
            out.push(format!("{n}: {} channel(s), the first file has {}", f.channels.unwrap_or(0), first.channels.unwrap_or(0)));
        }
    }
    if !format.holds(&first.codec) {
        out.push(format!("{} can't hold {} audio without re-encoding it", format.short(), first.codec));
    }
    out
}

/// How a join will run, and why.
#[derive(Debug, Clone, PartialEq)]
pub struct JoinPlan {
    /// The concrete output format (never `Same`).
    pub format: AudioFormat,
    /// True = lossless copy, false = re-encode.
    pub copy: bool,
    /// Why it is a re-encode, in short plain words (empty for a copy). The per-file details are in [`lossless_blockers`].
    pub reasons: Vec<String>,
    /// Re-encode target: sample rate, mono (else stereo), 24-bit source present.
    pub rate: u32,
    pub mono: bool,
    pub deep: bool,
    /// How an MP3 re-encode spends its bits (ignored for other formats).
    pub mp3: Mp3Settings,
}

/// Highest sample rate of the files that Opus accepts as is (8, 12, 16, 24, 48 kHz).
fn opus_rate(r: u32) -> u32 {
    [8000, 12000, 16000, 24000, 48000].into_iter().find(|s| *s >= r).unwrap_or(48000)
}

pub fn plan(inputs: &[AudioJoinInput], format: AudioFormat, method: AudioJoinMethod, audio: &AudioEncode, mp3: Mp3Settings) -> JoinPlan {
    let format = resolve_format(format, inputs);
    let mut reasons = vec![];
    if method == AudioJoinMethod::Reencode {
        reasons.push("you chose to re-encode".to_string());
    }
    if audio.filter_chain().is_some() {
        reasons.push("gain, compressor, loudness or the limiter is on, and those need a re-encode".to_string());
    }
    if audio.mono && !inputs.iter().all(|f| f.channels == Some(1)) {
        reasons.push("Convert to mono is on, and that needs a re-encode".to_string());
    }
    let blockers = lossless_blockers(inputs, format);
    if !blockers.is_empty() {
        let differ = inputs.iter().skip(1).any(|f| inputs.first().is_some_and(|a| f.codec != a.codec || f.sample_rate != a.sample_rate || f.channels != a.channels));
        if differ {
            reasons.push("the files differ in codec, sample rate or channels".to_string());
        }
        if inputs.first().is_some_and(|a| !format.holds(&a.codec)) {
            reasons.push(format!("{} can't hold {} audio without re-encoding it", format.short(), inputs[0].codec));
        }
    }
    let copy = reasons.is_empty() && !inputs.is_empty();
    let max_rate = inputs.iter().filter_map(|f| f.sample_rate).max().unwrap_or(48000);
    let rate = match format {
        AudioFormat::Opus => opus_rate(max_rate),
        AudioFormat::Mp3 => max_rate.min(48000),
        _ => max_rate,
    };
    let mono = !inputs.is_empty() && inputs.iter().all(|f| f.channels == Some(1));
    let deep = inputs.iter().any(|f| f.bits.is_some_and(|b| b > 16));
    JoinPlan { format, copy, reasons, rate, mono, deep, mp3 }
}

impl JoinPlan {
    /// One plain sentence on what will happen, for the form and the preview.
    pub fn summary(&self, audio: &AudioEncode) -> String {
        if self.copy {
            return format!("Lossless join: the audio is copied as it is into one {} file, nothing is re-encoded.", self.format.short());
        }
        let codec = match self.format {
            AudioFormat::M4a | AudioFormat::Mka => format!("AAC {} kbps", audio.bitrate_k),
            AudioFormat::Mp3 => self.mp3.codec_label(audio.bitrate_k),
            AudioFormat::Opus => format!("Opus {} kbps", audio.bitrate_k),
            AudioFormat::Flac => if self.deep { "FLAC 24-bit" } else { "FLAC 16-bit" }.to_string(),
            AudioFormat::Wav => if self.deep { "WAV 24-bit PCM" } else { "WAV 16-bit PCM" }.to_string(),
            AudioFormat::Same => String::new(),
        };
        let layout = if self.mono { "mono" } else { "stereo" };
        format!(
            "Re-encode ({codec}, {} Hz {layout}): every file is converted to the same sample rate and channels first, because {}.",
            self.rate,
            self.reasons.join(", and ")
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioJoinParams {
    pub inputs: Vec<AudioJoinInput>,
    pub output: PathBuf,
    pub format: AudioFormat,
    pub method: AudioJoinMethod,
    pub chapters_per_file: bool,
    /// Bitrate, gain, compressor, loudness and limiter (the codec fields are not used here).
    pub audio: AudioEncode,
    /// CBR vs VBR quality, used only when the output is MP3 and the join is a re-encode.
    pub mp3: Mp3Settings,
    /// Temp concat list (lossless path).
    pub list_file: PathBuf,
    /// Temp chapter file (when chapters are written).
    pub chapter_file: PathBuf,
}

impl AudioJoinParams {
    pub fn plan(&self) -> JoinPlan {
        plan(&self.inputs, self.format, self.method, &self.audio, self.mp3)
    }
    pub fn output_duration(&self) -> f64 {
        total_duration(&self.inputs)
    }
}

fn encoder_args(pl: &JoinPlan, audio: &AudioEncode) -> Vec<String> {
    let br = format!("{}k", audio.bitrate_k);
    let mut a: Vec<String> = vec![];
    match pl.format {
        AudioFormat::M4a | AudioFormat::Mka | AudioFormat::Same => a.extend(audio.aac_args()),
        AudioFormat::Mp3 => a.extend(pl.mp3.encoder_args(audio.bitrate_k)),
        AudioFormat::Opus => a.push_all(["-c:a", "libopus", "-b:a", br.as_str()]),
        AudioFormat::Flac => {
            if pl.deep {
                a.push_all(["-c:a", "flac", "-sample_fmt", "s32", "-bits_per_raw_sample", "24"]);
            } else {
                a.push_all(["-c:a", "flac", "-sample_fmt", "s16"]);
            }
        }
        AudioFormat::Wav => a.push_all(["-c:a", if pl.deep { "pcm_s24le" } else { "pcm_s16le" }]),
    }
    // AAC already gets it from aac_args
    if audio.mono && !matches!(pl.format, AudioFormat::M4a | AudioFormat::Mka | AudioFormat::Same) {
        a.push_all(["-ac", "1"]);
    }
    a
}

pub fn build(pr: &AudioJoinParams) -> Result<BuiltCommand, String> {
    if pr.inputs.len() < 2 {
        return Err("Add at least two files to join.".into());
    }
    pr.audio.validate()?;
    let pl = pr.plan();
    let ext = crate::util::ext_lower(&pr.output);
    if ext != pl.format.ext() {
        return Err(format!("The output file name must end in .{} for {}.", pl.format.ext(), pl.format.short()));
    }
    for f in &pr.inputs {
        if crate::util::same_path(&f.path, &pr.output) {
            return Err(format!("The output would overwrite an input: {}", f.path.display()));
        }
    }
    if !pl.copy {
        match pl.format {
            AudioFormat::Mp3 if !pr.mp3.is_vbr() && pr.audio.bitrate_k > 320 => return Err(format!("MP3 tops out at 320 kbps (it is {}).", pr.audio.bitrate_k)),
            AudioFormat::Mp3 if pr.mp3.is_vbr() && pr.mp3.quality > 9 => return Err(format!("MP3 VBR quality must be 0–9 (it is {}).", pr.mp3.quality)),
            AudioFormat::Opus if pr.audio.bitrate_k > 510 => return Err(format!("Opus tops out at 510 kbps (it is {}).", pr.audio.bitrate_k)),
            _ => {}
        }
    }
    let mut cmd = BuiltCommand::default();
    let mut a: Vec<String> = vec!["-y".into()];
    let chapter_input = if pl.copy {
        a.push_all(["-f", "concat", "-safe", "0", "-i"]);
        a.push(p(&pr.list_file));
        cmd.side_files.push((pr.list_file.clone(), concat_list(&pr.inputs.iter().map(|f| f.path.clone()).collect::<Vec<_>>())));
        1
    } else {
        for f in &pr.inputs {
            a.push("-i".into());
            a.push(p(&f.path));
        }
        pr.inputs.len()
    };
    let write_chapters = pr.chapters_per_file && pl.format.has_chapters();
    if pr.chapters_per_file && !pl.format.has_chapters() {
        cmd.warnings.push(format!("{} files can't hold chapters, so no chapter per file is written.", pl.format.short()));
    }
    if write_chapters {
        let list = file_chapters_audio(&pr.inputs);
        chapters::validate(&list, total_duration(&pr.inputs))?;
        a.push_all(["-f", "ffmetadata", "-i"]);
        a.push(p(&pr.chapter_file));
        cmd.side_files.push((pr.chapter_file.clone(), chapters::ffmetadata(&list)));
    }
    let mut audio = pr.audio.clone();
    if pl.copy {
        a.push_all(["-map", "0:a:0", "-c:a", "copy"]);
    } else {
        // the loudness step resamples back to the join's rate
        audio.source_sample_rate = Some(pl.rate);
        let layout = if pl.mono { "mono" } else { "stereo" };
        let rate = pl.rate;
        let mut g: Vec<String> = vec![];
        let mut pads = String::new();
        for i in 0..pr.inputs.len() {
            g.push(format!("[{i}:a:0]aresample={rate},aformat=sample_fmts=fltp:sample_rates={rate}:channel_layouts={layout}[a{i}]"));
            pads.push_str(&format!("[a{i}]"));
        }
        g.push(format!("{pads}concat=n={}:v=0:a=1[ac]", pr.inputs.len()));
        let mut amap = "[ac]".to_string();
        if let Some(f) = audio.filter_chain() {
            g.push(format!("[ac]{f}[aout]"));
            amap = "[aout]".into();
        }
        a.push("-filter_complex".into());
        a.push(g.join(";"));
        a.push_all(["-map", amap.as_str()]);
        a.extend(encoder_args(&pl, &audio));
        if pr.inputs.iter().any(|f| f.channels.is_some_and(|c| c > 2)) {
            cmd.warnings.push("Some files have more than two channels; they are mixed down to stereo.".into());
        }
    }
    if pr.inputs.iter().any(|f| f.audio_tracks > 1) {
        cmd.warnings.push("Some files have more than one audio track. Only the first track of each file is in the joined file.".into());
    }
    cmd.warnings.insert(0, pl.summary(&audio));
    a.push("-map_chapters".into());
    a.push(if write_chapters { chapter_input.to_string() } else { "-1".into() });
    a.push(p(&pr.output));
    cmd.args = a;
    // the copy path never filters: only the re-encode path carries the chain
    Ok(if pl.copy { cmd } else { cmd.with_loudnorm(&audio) })
}

/// One chapter per input (same maths as video Join).
fn file_chapters_audio(inputs: &[AudioJoinInput]) -> Vec<chapters::Chapter> {
    let as_join: Vec<super::join::JoinInput> = inputs.iter().map(|f| super::join::JoinInput { path: f.path.clone(), duration_s: f.duration_s, ..Default::default() }).collect();
    file_chapters(&as_join)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inp(name: &str, d: f64, codec: &str, rate: u32, ch: u32) -> AudioJoinInput {
        AudioJoinInput { path: PathBuf::from(format!("/v/{name}")), duration_s: d, codec: codec.into(), sample_rate: Some(rate), channels: Some(ch), bits: pcm_bits(codec), audio_tracks: 1 }
    }

    fn params(inputs: Vec<AudioJoinInput>, format: AudioFormat, method: AudioJoinMethod, ch: bool, out: &str) -> AudioJoinParams {
        AudioJoinParams {
            inputs,
            output: PathBuf::from(out),
            format,
            method,
            chapters_per_file: ch,
            audio: AudioEncode::default(),
            mp3: Mp3Settings::default(),
            list_file: PathBuf::from("/tmp/ffenc_concat_1.txt"),
            chapter_file: PathBuf::from("/tmp/ffenc_chapters_1.ffmeta"),
        }
    }

    fn has(args: &[String], pair: [&str; 2]) -> bool {
        args.windows(2).any(|w| w[0] == pair[0] && w[1] == pair[1])
    }

    #[test]
    fn pcm_depths() {
        assert_eq!(pcm_bits("pcm_s16le"), Some(16));
        assert_eq!(pcm_bits("pcm_s24le"), Some(24));
        assert_eq!(pcm_bits("pcm_f32le"), Some(32));
        assert_eq!(pcm_bits("pcm_u8"), Some(8));
        assert_eq!(pcm_bits("mp3"), None);
    }

    #[test]
    fn same_format_follows_the_first_file() {
        assert_eq!(same_format_for("pcm_s16le"), AudioFormat::Wav);
        assert_eq!(same_format_for("flac"), AudioFormat::Flac);
        assert_eq!(same_format_for("mp3"), AudioFormat::Mp3);
        assert_eq!(same_format_for("aac"), AudioFormat::M4a);
        assert_eq!(same_format_for("alac"), AudioFormat::M4a);
        assert_eq!(same_format_for("opus"), AudioFormat::Opus);
        assert_eq!(same_format_for("amr_nb"), AudioFormat::M4a, "AMR is never an output");
        assert_eq!(same_format_for("vorbis"), AudioFormat::M4a);
        assert_eq!(resolve_format(AudioFormat::Mp3, &[inp("a.wav", 1.0, "pcm_s16le", 44100, 2)]), AudioFormat::Mp3, "a chosen format stays");
    }

    #[test]
    fn lossless_copy_command() {
        let v = vec![inp("a.mp3", 3.0, "mp3", 44100, 2), inp("b.mp3", 4.0, "mp3", 44100, 2), inp("it's c.mp3", 5.0, "mp3", 44100, 2)];
        let b = build(&params(v, AudioFormat::Same, AudioJoinMethod::Auto, true, "/o/out.mp3")).unwrap();
        assert_eq!(
            b.args,
            ["-y", "-f", "concat", "-safe", "0", "-i", "/tmp/ffenc_concat_1.txt", "-f", "ffmetadata", "-i", "/tmp/ffenc_chapters_1.ffmeta", "-map", "0:a:0", "-c:a", "copy", "-map_chapters", "1", "/o/out.mp3"]
        );
        assert_eq!(b.side_files.len(), 2);
        assert!(b.side_files[0].1.contains("file '/v/it'\\''s c.mp3'"), "{}", b.side_files[0].1);
        assert!(b.side_files[1].1.contains("title=it's c"));
        assert!(b.warnings[0].starts_with("Lossless join"), "{:?}", b.warnings);
        assert!(!b.args.iter().any(|a| a.contains("filter_complex")));
        assert!(b.loudnorm_measure.is_none());
    }

    #[test]
    fn copy_without_chapters_drops_them() {
        let v = vec![inp("a.wav", 3.0, "pcm_s16le", 48000, 2), inp("b.wav", 4.0, "pcm_s16le", 48000, 2)];
        let b = build(&params(v, AudioFormat::Same, AudioJoinMethod::Auto, true, "/o/out.wav")).unwrap();
        assert!(has(&b.args, ["-c:a", "copy"]));
        assert!(has(&b.args, ["-map_chapters", "-1"]), "WAV holds no chapters");
        assert!(b.warnings.iter().any(|w| w.contains("WAV files can't hold chapters")), "{:?}", b.warnings);
        assert_eq!(b.side_files.len(), 1, "only the concat list");
    }

    #[test]
    fn different_formats_reencode_with_the_concat_filter() {
        // wav 44.1 stereo + mp3 48k mono + m4a (aac) 44.1 mono
        let v = vec![inp("a.wav", 3.0, "pcm_s16le", 44100, 2), inp("b.mp3", 2.0, "mp3", 48000, 1), inp("c.m4a", 2.0, "aac", 44100, 1)];
        let pr = params(v, AudioFormat::M4a, AudioJoinMethod::Auto, true, "/o/out.m4a");
        let pl = pr.plan();
        assert!(!pl.copy);
        assert_eq!((pl.rate, pl.mono), (48000, false), "highest rate; mono only when every file is mono");
        assert!(pl.summary(&pr.audio).starts_with("Re-encode (AAC 192 kbps, 48000 Hz stereo): every file is converted to the same sample rate and channels first, because the files differ in codec, sample rate or channels"), "{}", pl.summary(&pr.audio));
        let b = build(&pr).unwrap();
        let g = &b.args[b.args.iter().position(|a| a == "-filter_complex").unwrap() + 1];
        assert_eq!(
            g,
            "[0:a:0]aresample=48000,aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=stereo[a0];\
             [1:a:0]aresample=48000,aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=stereo[a1];\
             [2:a:0]aresample=48000,aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=stereo[a2];\
             [a0][a1][a2]concat=n=3:v=0:a=1[ac]"
        );
        assert!(has(&b.args, ["-map", "[ac]"]));
        assert!(has(&b.args, ["-c:a", "aac"]) && has(&b.args, ["-b:a", "192k"]));
        // inputs, then the chapter file (input 3)
        assert!(has(&b.args, ["-map_chapters", "3"]));
        assert_eq!(b.args.iter().filter(|a| *a == "-i").count(), 4);
        assert!(b.warnings[0].contains("the files differ in codec, sample rate or channels"), "{:?}", b.warnings);
        assert!(!b.args.iter().any(|a| a.contains("-vn") || a == "-c:v"));
    }

    #[test]
    fn mixed_amr_and_m4a_voice_notes() {
        // an iPhone voice memo (aac 48k mono) and two old phone recordings (amr 8k mono, amr-wb 16k mono)
        let v = vec![inp("memo.m4a", 10.0, "aac", 48000, 1), inp("old.amr", 5.0, "amr_nb", 8000, 1), inp("wide.awb", 5.0, "amr_wb", 16000, 1)];
        let pr = params(v, AudioFormat::Same, AudioJoinMethod::Auto, true, "/o/memo_joined.m4a");
        let pl = pr.plan();
        assert_eq!(pl.format, AudioFormat::M4a);
        assert!(!pl.copy);
        assert_eq!((pl.rate, pl.mono), (48000, true), "all mono stays mono; the highest rate wins");
        let b = build(&pr).unwrap();
        let g = &b.args[b.args.iter().position(|a| a == "-filter_complex").unwrap() + 1];
        assert!(g.contains("[1:a:0]aresample=48000,aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=mono[a1]"), "{g}");
        assert!(has(&b.args, ["-c:a", "aac"]));
        let enc = b.args.iter().position(|a| a == "-c:a").map(|i| b.args[i + 1].clone()).unwrap();
        assert!(!enc.contains("amr"), "AMR is only ever an input");
    }

    #[test]
    fn all_amr_joins_losslessly_only_into_mka() {
        let v = vec![inp("a.amr", 2.0, "amr_nb", 8000, 1), inp("b.amr", 3.0, "amr_nb", 8000, 1)];
        // Same -> M4A, which can't hold AMR: re-encode, and the reason says so
        let pl = plan(&v, AudioFormat::Same, AudioJoinMethod::Auto, &AudioEncode::default(), Mp3Settings::default());
        assert!(!pl.copy);
        assert!(pl.reasons.iter().any(|r| r.contains("M4A (AAC) can't hold amr_nb audio without re-encoding it")), "{:?}", pl.reasons);
        let pl = plan(&v, AudioFormat::Mka, AudioJoinMethod::Auto, &AudioEncode::default(), Mp3Settings::default());
        assert!(pl.copy);
        let b = build(&params(v.clone(), AudioFormat::Mka, AudioJoinMethod::Auto, true, "/o/x.mka")).unwrap();
        assert!(has(&b.args, ["-c:a", "copy"]) && has(&b.args, ["-map_chapters", "1"]));
        // the three AMR-only phone formats are accepted as inputs
        for n in ["a.amr", "a.awb", "a.3ga", "a.3gp", "a.opus", "a.caf", "a.AMR"] {
            assert!(crate::util::is_join_audio(Path::new(n)), "{n}");
        }
    }

    #[test]
    fn rate_or_channel_mismatch_blocks_lossless() {
        let v = vec![inp("a.wav", 1.0, "pcm_s16le", 44100, 2), inp("b.wav", 1.0, "pcm_s16le", 48000, 2), inp("c.wav", 1.0, "pcm_s16le", 44100, 1), inp("d.flac", 1.0, "flac", 44100, 2)];
        let issues = lossless_blockers(&v, AudioFormat::Wav);
        assert!(issues.contains(&"b.wav: 48000 Hz, the first file is 44100 Hz".to_string()), "{issues:?}");
        assert!(issues.contains(&"c.wav: 1 channel(s), the first file has 2".to_string()));
        assert!(issues.contains(&"d.flac: flac audio, the first file is pcm_s16le".to_string()));
        assert!(lossless_blockers(&v[..1], AudioFormat::Wav).is_empty());
        assert!(!lossless_blockers(&v[..1], AudioFormat::Mp3).is_empty(), "wav can't be copied into mp3");
    }

    #[test]
    fn choosing_reencode_forces_it_even_for_matching_files() {
        let v = vec![inp("a.mp3", 3.0, "mp3", 44100, 2), inp("b.mp3", 4.0, "mp3", 44100, 2)];
        let pr = params(v, AudioFormat::Same, AudioJoinMethod::Reencode, false, "/o/out.mp3");
        let pl = pr.plan();
        assert!(!pl.copy);
        assert_eq!(pl.reasons, ["you chose to re-encode"]);
        assert_eq!(pl.summary(&AudioEncode::default()), "Re-encode (MP3 192 kbps, 44100 Hz stereo): every file is converted to the same sample rate and channels first, because you chose to re-encode.");
        let b = build(&pr).unwrap();
        assert!(has(&b.args, ["-c:a", "libmp3lame"]) && has(&b.args, ["-b:a", "192k"]));
        assert!(has(&b.args, ["-map_chapters", "-1"]));
        assert_eq!(b.args.iter().filter(|a| *a == "-f").count(), 0, "no concat demuxer");
    }

    #[test]
    fn gain_and_limiter_filters_force_a_reencode() {
        let v = vec![inp("a.mp3", 3.0, "mp3", 44100, 2), inp("b.mp3", 4.0, "mp3", 44100, 2)];
        let mut pr = params(v, AudioFormat::Same, AudioJoinMethod::Auto, false, "/o/out.mp3");
        pr.audio.gain_db = 6.0;
        pr.audio.limiter.enabled = true;
        let pl = pr.plan();
        assert!(!pl.copy);
        assert!(pl.reasons[0].contains("gain, compressor, loudness or the limiter"), "{:?}", pl.reasons);
        let b = build(&pr).unwrap();
        let g = &b.args[b.args.iter().position(|a| a == "-filter_complex").unwrap() + 1];
        assert!(g.contains("concat=n=2:v=0:a=1[ac];[ac]volume=6dB,alimiter="), "{g}");
        assert!(has(&b.args, ["-map", "[aout]"]));
        assert!(b.warnings.iter().any(|w| w.to_lowercase().contains("limit")), "{:?}", b.warnings);
    }

    #[test]
    fn loudness_two_pass_uses_the_joins_rate() {
        let v = vec![inp("a.wav", 3.0, "pcm_s16le", 44100, 2), inp("b.wav", 4.0, "pcm_s16le", 44100, 2)];
        let mut pr = params(v, AudioFormat::Flac, AudioJoinMethod::Auto, false, "/o/out.flac");
        pr.audio.loudness.enabled = true;
        let b = build(&pr).unwrap();
        let m = b.loudnorm_measure.as_ref().expect("measure pass");
        assert_eq!(m.sample_rate, 44100);
        assert!(m.args.iter().any(|a| a.contains("concat=n=2:v=0:a=1[ac];[ac]loudnorm")), "{:?}", m.args);
        assert!(m.args.ends_with(&["-f".into(), "null".into(), "-".into()]));
        assert!(b.args.iter().any(|a| a.contains("aresample=44100")));
    }

    #[test]
    fn encoders_per_format() {
        let v = || vec![inp("a.wav", 3.0, "pcm_s16le", 44100, 2), inp("b.mp3", 4.0, "mp3", 44100, 2)];
        let case = |fmt: AudioFormat, out: &str| build(&params(v(), fmt, AudioJoinMethod::Auto, false, out)).unwrap().args;
        let a = case(AudioFormat::Wav, "/o/x.wav");
        assert!(has(&a, ["-c:a", "pcm_s16le"]));
        let a = case(AudioFormat::Flac, "/o/x.flac");
        assert!(has(&a, ["-c:a", "flac"]) && has(&a, ["-sample_fmt", "s16"]));
        let a = case(AudioFormat::Opus, "/o/x.opus");
        assert!(has(&a, ["-c:a", "libopus"]) && has(&a, ["-b:a", "192k"]));
        assert!(a.iter().any(|x| x.contains("sample_rates=48000")), "Opus gets 48 kHz");
        let a = case(AudioFormat::Mka, "/o/x.mka");
        assert!(has(&a, ["-c:a", "aac"]));
        let a = case(AudioFormat::Mp3, "/o/x.mp3");
        assert!(has(&a, ["-c:a", "libmp3lame"]));
        // 24-bit sources keep their depth
        let deep = vec![inp("a.wav", 3.0, "pcm_s24le", 96000, 2), inp("b.wav", 4.0, "pcm_s16le", 96000, 2)];
        let a = build(&params(deep.clone(), AudioFormat::Wav, AudioJoinMethod::Auto, false, "/o/x.wav")).unwrap().args;
        assert!(has(&a, ["-c:a", "pcm_s24le"]));
        let a = build(&params(deep.clone(), AudioFormat::Flac, AudioJoinMethod::Auto, false, "/o/x.flac")).unwrap().args;
        assert!(has(&a, ["-sample_fmt", "s32"]) && has(&a, ["-bits_per_raw_sample", "24"]));
        // MP3 can't go above 48 kHz
        let a = build(&params(deep, AudioFormat::Mp3, AudioJoinMethod::Auto, false, "/o/x.mp3")).unwrap().args;
        assert!(a.iter().any(|x| x.contains("sample_rates=48000")));
    }

    #[test]
    fn checks() {
        let v = vec![inp("a.mp3", 3.0, "mp3", 44100, 2), inp("b.mp3", 4.0, "mp3", 44100, 2)];
        assert!(build(&params(v[..1].to_vec(), AudioFormat::Same, AudioJoinMethod::Auto, false, "/o/x.mp3")).unwrap_err().contains("at least two"));
        assert!(build(&params(v.clone(), AudioFormat::Same, AudioJoinMethod::Auto, false, "/o/x.m4a")).unwrap_err().contains("must end in .mp3"));
        assert!(build(&params(v.clone(), AudioFormat::Same, AudioJoinMethod::Auto, false, "/v/a.mp3")).unwrap_err().contains("overwrite an input"));
        let mut pr = params(v.clone(), AudioFormat::Mp3, AudioJoinMethod::Reencode, false, "/o/x.mp3");
        pr.audio.bitrate_k = 512;
        assert!(build(&pr).unwrap_err().contains("320"));
        let mut pr = params(v, AudioFormat::Same, AudioJoinMethod::Auto, false, "/o/x.mp3");
        pr.audio.gain_db = 99.0;
        assert!(build(&pr).is_err());
    }


    #[test]
    fn mp3_vbr_uses_quality_and_omits_bitrate() {
        let v = vec![inp("a.wav", 3.0, "pcm_s16le", 44100, 2), inp("b.mp3", 4.0, "mp3", 44100, 2)];
        let mut pr = params(v, AudioFormat::Mp3, AudioJoinMethod::Auto, false, "/o/x.mp3");
        pr.mp3 = Mp3Settings { mode: Mp3RateMode::Vbr, quality: 2 };
        let pl = pr.plan();
        assert!(!pl.copy);
        assert_eq!(pl.mp3.codec_label(pr.audio.bitrate_k), "MP3 V2, about 190 kbps average");
        assert!(pl.summary(&pr.audio).starts_with("Re-encode (MP3 V2, about 190 kbps average, 44100 Hz stereo):"), "{}", pl.summary(&pr.audio));
        let b = build(&pr).unwrap();
        assert!(has(&b.args, ["-c:a", "libmp3lame"]) && has(&b.args, ["-q:a", "2"]), "{:?}", b.args);
        assert!(!b.args.iter().any(|a| a == "-b:a"), "VBR must not set -b:a: {:?}", b.args);
        // other qualities, including the ends
        for q in [0u8, 4, 6, 9] {
            pr.mp3.quality = q;
            let a = build(&pr).unwrap().args;
            assert!(has(&a, ["-q:a", &q.to_string()]) && !a.iter().any(|x| x == "-b:a"), "q={q}: {a:?}");
        }
        // a CBR join on the same files still uses -b:a and not -q:a
        pr.mp3 = Mp3Settings::default();
        let a = build(&pr).unwrap().args;
        assert!(has(&a, ["-c:a", "libmp3lame"]) && has(&a, ["-b:a", "192k"]));
        assert!(!a.iter().any(|x| x == "-q:a"));
    }

    #[test]
    fn mp3_vbr_labels_and_checks() {
        assert_eq!(Mp3Settings::quality_label(0), "V0 (best, about 245 kbps average)");
        assert_eq!(Mp3Settings::quality_label(2), "V2 (about 190 kbps average)");
        assert_eq!(Mp3Settings::quality_label(4), "V4 (about 165 kbps average)");
        assert_eq!(Mp3Settings::quality_label(6), "V6 (about 130 kbps average)");
        assert_eq!(Mp3Settings::quality_label(9), "V9 (smallest, about 85 kbps average)");
        assert_eq!(Mp3Settings::default(), Mp3Settings { mode: Mp3RateMode::Cbr, quality: 2 });
        let v = vec![inp("a.mp3", 3.0, "mp3", 44100, 2), inp("b.mp3", 4.0, "mp3", 44100, 2)];
        let mut pr = params(v, AudioFormat::Mp3, AudioJoinMethod::Reencode, false, "/o/x.mp3");
        pr.mp3 = Mp3Settings { mode: Mp3RateMode::Vbr, quality: 2 };
        pr.audio.bitrate_k = 512; // ignored in VBR, must not fail the 320 cap
        assert!(build(&pr).is_ok());
        pr.mp3.quality = 10;
        assert!(build(&pr).unwrap_err().contains("0–9"));
    }

    #[test]
    fn extra_tracks_and_surround_warn() {
        let mut a = inp("a.mka", 3.0, "ac3", 48000, 6);
        a.audio_tracks = 2;
        let v = vec![a, inp("b.mp3", 4.0, "mp3", 44100, 2)];
        let b = build(&params(v, AudioFormat::M4a, AudioJoinMethod::Auto, false, "/o/x.m4a")).unwrap();
        assert!(b.warnings.iter().any(|w| w.contains("more than two channels")));
        assert!(b.warnings.iter().any(|w| w.contains("more than one audio track")));
    }

    #[test]
    fn chapters_follow_the_input_order_and_durations() {
        let v = vec![inp("one.m4a", 10.0004, "aac", 44100, 1), inp("two.m4a", 5.0004, "aac", 44100, 1)];
        let c = file_chapters_audio(&v);
        assert_eq!(c.iter().map(|c| (c.start_ms, c.end_ms, c.title.as_str())).collect::<Vec<_>>(), [(0, 10000, "one"), (10000, 15001, "two")]);
    }

    fn none_enc() -> Encoders {
        Encoders::default()
    }
    fn both_enc() -> Encoders {
        Encoders { libmp3lame: true, libopus: true, ..Default::default() }
    }

    #[test]
    fn warns_when_mp3_or_opus_encoder_is_missing() {
        let mp3 = "Your FFmpeg doesn't include the MP3 encoder (libmp3lame), so this job will fail. Pick another format or use an FFmpeg build that has it, such as the one the app can download.";
        let opus = "Your FFmpeg doesn't include the Opus encoder (libopus), so this job will fail. Pick another format or use an FFmpeg build that has it, such as the one the app can download.";
        assert_eq!(missing_encoder_warning(AudioFormat::Mp3, true, Some(&none_enc())).as_deref(), Some(mp3));
        assert_eq!(missing_encoder_warning(AudioFormat::Opus, true, Some(&none_enc())).as_deref(), Some(opus));
        assert_eq!(missing_encoder_warning(AudioFormat::Mp3, true, Some(&both_enc())), None);
        assert_eq!(missing_encoder_warning(AudioFormat::Opus, true, Some(&both_enc())), None);
        // lossless copy does not need the encoder
        assert_eq!(missing_encoder_warning(AudioFormat::Mp3, false, Some(&none_enc())), None);
        assert_eq!(missing_encoder_warning(AudioFormat::Opus, false, Some(&none_enc())), None);
        // unknown FFmpeg: no warning yet
        assert_eq!(missing_encoder_warning(AudioFormat::Mp3, true, None), None);
        // other formats never need libmp3lame / libopus
        for f in [AudioFormat::M4a, AudioFormat::Flac, AudioFormat::Wav, AudioFormat::Mka, AudioFormat::Same] {
            assert_eq!(missing_encoder_warning(f, true, Some(&none_enc())), None, "{f:?}");
        }
        // only the missing one warns
        let lame_only = Encoders { libmp3lame: true, libopus: false, ..Default::default() };
        assert_eq!(missing_encoder_warning(AudioFormat::Mp3, true, Some(&lame_only)), None);
        assert_eq!(missing_encoder_warning(AudioFormat::Opus, true, Some(&lame_only)).as_deref(), Some(opus));
    }
}

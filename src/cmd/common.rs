//! Building blocks shared by several modes: x264/AAC settings, audio gain +
//! compressor chains, colour-range conversion, deinterlacing, resize maths,
//! passthrough and MP4 subtitle compatibility.

use serde::{Deserialize, Serialize};

use super::ArgVec;
use crate::util::fmt_num;

/// x264 presets, index 0..=8 corresponds to the script's 1..9 menu.
pub const PRESETS: [&str; 9] = [
    "ultrafast", "superfast", "veryfast", "faster", "fast", "medium", "slow", "slower", "veryslow",
];
/// x264 tunes offered by the script.
pub const TUNES: [&str; 5] = ["film", "animation", "grain", "fastdecode", "zerolatency"];

/// Full-range -> limited-range conversion filter (script: `scale=in_range=full:out_range=tv`).
pub const RANGE_FILTER: &str = "scale=in_range=full:out_range=tv";
/// bwdif double-rate deinterlace used by the script.
pub const DEINTERLACE_FILTER: &str = "bwdif=mode=send_field:parity=auto:deint=interlaced";

/// Colour range tagged on a source file (ffprobe `color_range`), when known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorRange {
    /// TV / mpeg / limited.
    Limited,
    /// PC / jpeg / full.
    Full,
}

impl ColorRange {
    /// Parse an ffprobe `color_range` value. Unknown, unspecified, or empty is `None`.
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "tv" | "mpeg" | "limited" | "1" => Some(Self::Limited),
            "pc" | "jpeg" | "full" | "2" => Some(Self::Full),
            _ => None,
        }
    }
}

/// Source range: treat the input as TV (limited) range and keep it there. Used instead of
/// RANGE_FILTER when the source is already limited, so its levels are not squeezed again.
pub const KEEP_TV_FILTER: &str = "scale=in_range=tv:out_range=tv";
/// Keep a full-range (0-255) source full range: the levels are not touched and the output is
/// labelled full range (see color_tag_args_full).
pub const KEEP_FULL_FILTER: &str = "scale=in_range=full:out_range=full";

// RGB sources (a frameserved or rendered RGB AVI). FFmpeg ignores in_range when it converts RGB
// to YUV (checked with 7.1 and a current build), so the RGB levels are mapped with out_range only:
// out_range=tv squeezes 0-255 into 16-235, out_range=full copies the values as they are. in_range=full
// is still written so a later FFmpeg that honours it gives the same result. out_color_matrix=bt709
// makes the colours match the BT.709 label (FFmpeg uses BT.601 for RGB otherwise).
/// RGB 0-255 squeezed to TV range, BT.709.
pub const RGB_TO_TV_FILTER: &str = "scale=in_range=full:out_range=tv:out_color_matrix=bt709";
/// RGB 0-255 kept full range, BT.709.
pub const RGB_KEEP_FULL_FILTER: &str = "scale=in_range=full:out_range=full:out_color_matrix=bt709";
/// RGB that already carries video levels (16-235): values copied as they are, then marked TV range
/// so FFmpeg does not squeeze them again for the TV label.
pub const RGB_KEEP_TV_FILTER: &str = "scale=in_range=full:out_range=full:out_color_matrix=bt709,setparams=range=tv";
/// Mark the picture TV range without changing a value (frameserved video levels).
pub const RELABEL_TV_FILTER: &str = "setparams=range=tv";
/// Mark the picture full range without changing a value (frameserved full range).
pub const RELABEL_FULL_FILTER: &str = "setparams=range=pc";

/// What to do with a full-range file (the Source range choice on Re-encode and Batch re-encode,
/// saved with the preset). Nothing is chosen by default: Ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SourceRange {
    /// No choice yet. Files that report limited (TV) range or no range need none; a file that
    /// reports full range makes the form ask before it can run. (1.5.1 test builds called this "Auto".)
    #[default]
    #[serde(alias = "Auto")]
    Ask,
    /// Squeeze full range to TV levels (0-255 to 16-235) and label the output TV range.
    #[serde(alias = "ConvertFull")]
    ConvertTv,
    /// Keep the levels as they are and label the output full range.
    KeepFull,
    /// Treat the file as TV range: levels left as they are, output labelled TV range.
    KeepTv,
}

impl SourceRange {
    pub const ALL: [SourceRange; 4] = [SourceRange::Ask, SourceRange::ConvertTv, SourceRange::KeepFull, SourceRange::KeepTv];
    pub fn label(self) -> &'static str {
        match self {
            SourceRange::Ask => "No choice yet",
            SourceRange::ConvertTv => "Convert to TV range (16–235)",
            SourceRange::KeepFull => "Keep full range (0–255)",
            SourceRange::KeepTv => "Keep TV range as is",
        }
    }
}

/// What ffprobe says about a file's range (first video stream).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DetectedRange {
    /// Tagged full range (`pc`).
    Full,
    /// A `yuvj*` pixel format, which is full range by definition.
    FullYuvj,
    /// Tagged TV / limited range (`tv`).
    Limited,
    /// RGB pixels (e.g. an RGB AVI rendered or frameserved from an editor). Usually full range
    /// (0-255); editors set to video levels write 16-235 in RGB, which Keep TV range as is passes through.
    Rgb,
    /// YUV with no range tag.
    UntaggedYuv,
    /// Not probed (or no video stream).
    #[default]
    Unknown,
}

/// True for RGB / palette pixel formats (ffprobe `pix_fmt`).
pub fn is_rgb_pix_fmt(pix: &str) -> bool {
    let p = pix.trim().to_ascii_lowercase();
    p.starts_with("rgb") || p.starts_with("bgr") || p.starts_with("gbr") || p.starts_with("argb") || p.starts_with("abgr")
        || p.starts_with("0rgb") || p.starts_with("0bgr") || p.starts_with("x2rgb") || p.starts_with("x2bgr")
        || p.starts_with("pal8") || p.starts_with("bayer")
}

/// Classify a source from its ffprobe `color_range` tag and `pix_fmt`.
pub fn detect_range(tag: Option<ColorRange>, pix_fmt: Option<&str>) -> DetectedRange {
    let pix = pix_fmt.map(|p| p.trim().to_ascii_lowercase()).filter(|p| !p.is_empty() && p != "unknown");
    if pix.as_deref().map(is_rgb_pix_fmt).unwrap_or(false) {
        return DetectedRange::Rgb;
    }
    if pix.as_deref().map(|p| p.starts_with("yuvj")).unwrap_or(false) {
        return DetectedRange::FullYuvj;
    }
    match tag {
        Some(ColorRange::Full) => DetectedRange::Full,
        Some(ColorRange::Limited) => DetectedRange::Limited,
        None if pix.is_some() => DetectedRange::UntaggedYuv,
        None => DetectedRange::Unknown,
    }
}

impl DetectedRange {
    /// True when the file is full range (or RGB, which is usually full range): the case that needs a choice.
    pub fn is_full(self) -> bool {
        matches!(self, DetectedRange::Full | DetectedRange::FullYuvj | DetectedRange::Rgb)
    }
    /// The plain-words status line shown with the Source range row: what ffprobe found.
    pub fn status(self) -> &'static str {
        match self {
            DetectedRange::Full | DetectedRange::FullYuvj => "This video is Full range (0–255)",
            DetectedRange::Rgb => "This video is RGB, which is usually Full range (0–255)",
            DetectedRange::Limited => "This video is Limited (TV) range (16–235)",
            DetectedRange::UntaggedYuv => "Range not tagged – treated as TV range",
            DetectedRange::Unknown => "Range not checked yet",
        }
    }
}

/// The range step that goes into the command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RangeAction {
    /// No range filter and no colour tags (video copy, or a file that was not probed).
    #[default]
    None,
    /// RANGE_FILTER + BT.709 limited tags: full range is squeezed to TV levels.
    Convert,
    /// KEEP_TV_FILTER + BT.709 limited tags: already TV range, levels left as they are.
    KeepTv,
    /// KEEP_FULL_FILTER + BT.709 full-range tags: full range kept and labelled full range.
    KeepFull,
    /// RGB source: RGB_TO_TV_FILTER + BT.709 limited tags (0-255 squeezed to TV levels).
    ConvertRgb,
    /// RGB source carrying video levels: RGB_KEEP_TV_FILTER + BT.709 limited tags (16-235 passed through).
    KeepTvRgb,
    /// RGB source: RGB_KEEP_FULL_FILTER + BT.709 full-range tags.
    KeepFullRgb,
}

impl RangeAction {
    /// The output is kept at full range and labelled full range.
    pub fn keeps_full(self) -> bool {
        matches!(self, RangeAction::KeepFull | RangeAction::KeepFullRgb)
    }
}

/// What the Source range setting does with one file, with a plain sentence for the form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangeDecision {
    pub action: RangeAction,
    pub note: String,
    /// True when the note is a gentle warning (a choice that disagrees with the file).
    pub warn: bool,
    /// The file is full range and no choice was made: the form cannot run until one is picked.
    pub needs_choice: bool,
}

/// Decide the range step for one file. The probe only reports what it finds: a file that says it
/// is TV (limited) range is never squeezed again, and a file with no tag is treated as TV range.
/// A full-range (or RGB) file waits for the user's choice (Ask = needs_choice).
pub fn decide_range(setting: SourceRange, detected: DetectedRange) -> RangeDecision {
    use DetectedRange as D;
    let d = |action, note: &str, warn, needs_choice| RangeDecision { action, note: note.to_string(), warn, needs_choice };
    match detected {
        D::Unknown => d(RangeAction::None, "Range not checked, so nothing is changed.", false, false),
        D::Limited => d(RangeAction::KeepTv, "Already TV range, so the levels are left as they are.", false, false),
        D::Rgb => match setting {
            SourceRange::Ask => d(RangeAction::None, "Choose what to do with this video's levels before running.", true, true),
            SourceRange::ConvertTv => d(RangeAction::ConvertRgb, "Converted from full range to TV levels (your choice). The new file is labelled TV range.", false, false),
            SourceRange::KeepFull => d(RangeAction::KeepFullRgb, "Full range kept as it is (your choice). The new file is labelled full range.", false, false),
            SourceRange::KeepTv => d(RangeAction::KeepTvRgb, "Treated as video levels (16–235), passed through and labelled TV range. Right for an editor set to video levels; on a true full-range file, dark scenes look crushed.", true, false),
        },
        D::Full | D::FullYuvj => match setting {
            SourceRange::Ask => d(RangeAction::None, "Choose what to do with this video's levels before running.", true, true),
            SourceRange::ConvertTv => d(RangeAction::Convert, "Converted from full range to TV levels (your choice). The new file is labelled TV range.", false, false),
            SourceRange::KeepFull => d(RangeAction::KeepFull, "Full range kept as it is (your choice). The new file is labelled full range.", false, false),
            SourceRange::KeepTv => d(RangeAction::KeepTv, "This file says it is full range. Treating it as TV range can make dark scenes look crushed.", true, false),
        },
        // no tag: treated as TV range (most video is), unless the user chose Convert to TV range on purpose
        D::UntaggedYuv => match setting {
            SourceRange::ConvertTv => d(RangeAction::Convert, "No range tag; converted from full range to TV levels as you chose.", false, false),
            _ => d(RangeAction::KeepTv, "No range tag, so it is treated as TV range and the levels are left as they are (most video is).", false, false),
        },
    }
}

/// BT.709 limited-range tags (script: Get-ColorRangeMetadataArgs).
pub fn color_tag_args() -> Vec<String> {
    ["-color_range", "tv", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

/// BT.709 full-range tags, for output that is kept at full range (0-255).
pub fn color_tag_args_full() -> Vec<String> {
    ["-color_range", "pc", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

/// Turn the limited-range tags of an encoder argument list into full-range ones.
pub fn retag_full_range(args: &mut [String]) {
    for i in 0..args.len().saturating_sub(1) {
        if args[i] == "-color_range" && args[i + 1] == "tv" {
            args[i + 1] = "pc".into();
        }
    }
}

/// Which streams are copied instead of re-encoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Passthrough {
    /// Re-encode video and audio.
    #[default]
    None,
    /// Copy audio, re-encode video.
    Audio,
    /// Copy video, re-encode audio.
    Video,
    /// Copy both.
    Both,
}

impl Passthrough {
    pub const ALL: [Passthrough; 4] = [Passthrough::None, Passthrough::Audio, Passthrough::Video, Passthrough::Both];
    pub fn encodes_video(self) -> bool {
        matches!(self, Passthrough::None | Passthrough::Audio)
    }
    pub fn encodes_audio(self) -> bool {
        matches!(self, Passthrough::None | Passthrough::Video)
    }
    pub fn label(self) -> &'static str {
        match self {
            Passthrough::None => "None (re-encode video + audio)",
            Passthrough::Audio => "Audio (copy audio, re-encode video)",
            Passthrough::Video => "Video (copy video, re-encode audio)",
            Passthrough::Both => "Both (copy video + audio)",
        }
    }
}

/// x264 settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoEncode {
    pub crf: u32,
    pub preset: String,
    /// None = no -tune.
    pub tune: Option<String>,
    /// Codec (codecs branch). Missing in older presets = H.264, so they build the same command.
    pub codec: super::codecs::VideoCodec,
    /// HEVC/AV1: write 10-bit (yuv420p10le). Ignored for H.264.
    pub ten_bit: bool,
    /// AV1 (SVT-AV1) preset 0–13.
    pub svt_preset: u32,
    /// AV1 film grain synthesis 0 (off) – 50.
    pub film_grain: u32,
    pub film_grain_denoise: bool,
    /// Output frame rate ("" = same as source, the default). A positive number ("5", "29.97") or a
    /// fraction ("30000/1001"). Added as the `fps` filter at the end of the video filter chain, so
    /// FFmpeg drops or duplicates frames: duration, audio and sync stay the same (no speed change).
    pub output_fps: String,
}
impl Default for VideoEncode {
    fn default() -> Self {
        VideoEncode { crf: 22, preset: "slow".into(), tune: None, codec: Default::default(), ten_bit: true, svt_preset: 5, film_grain: 0, film_grain_denoise: false, output_fps: String::new() }
    }
}

/// Highest output frame rate accepted.
pub const MAX_OUTPUT_FPS: f64 = 1000.0;

/// Check an output frame rate: Ok(None) = same as source, Ok(Some(rate)) = the trimmed rate to pass
/// to FFmpeg, Err = a plain message (zero, negative, NaN, infinite, not a number, …).
pub fn parse_output_fps(s: &str) -> Result<Option<String>, String> {
    let t = s.trim();
    if t.is_empty() {
        return Ok(None);
    }
    let bad = || format!("Output frame rate “{t}” is not valid. Use a positive number like 5, 29.97 or 30000/1001, or leave it empty for the same as the source.");
    let value = if let Some((n, d)) = t.split_once('/') {
        let (n, d) = (n.trim().parse::<u64>().map_err(|_| bad())?, d.trim().parse::<u64>().map_err(|_| bad())?);
        if n == 0 || d == 0 {
            return Err(bad());
        }
        n as f64 / d as f64
    } else {
        if !t.chars().all(|c| c.is_ascii_digit() || c == '.') {
            return Err(bad()); // no signs, exponents, "inf" or "NaN"
        }
        t.parse::<f64>().map_err(|_| bad())?
    };
    if !value.is_finite() || value <= 0.0 {
        return Err(bad());
    }
    if value > MAX_OUTPUT_FPS {
        return Err(format!("Output frame rate {t} is too high (at most {MAX_OUTPUT_FPS} fps)."));
    }
    Ok(Some(t.replace(' ', "")))
}

/// The video filter chain with `fps=RATE` appended when an output frame rate is set (unchanged for
/// "same as source" or an invalid value, which the forms reject before building).
pub fn with_output_fps(filter: Option<&str>, v: &VideoEncode) -> Option<String> {
    let base = filter.filter(|f| !f.is_empty());
    match parse_output_fps(&v.output_fps) {
        Ok(Some(r)) => Some(match base {
            Some(f) => format!("{f},fps={r}"),
            None => format!("fps={r}"),
        }),
        _ => base.map(str::to_string),
    }
}

/// `-c:v libx264 -crf N -preset P -pix_fmt yuv420p [-vf F] [range tags] [-tune T]`
pub fn x264_args(v: &VideoEncode, filter: Option<&str>, range_tags: bool) -> Vec<String> {
    let mut a: Vec<String> = Vec::new();
    a.push_all(["-c:v", "libx264", "-crf"]);
    a.push(v.crf.to_string());
    a.push("-preset".into());
    a.push(v.preset.clone());
    a.push_all(["-pix_fmt", "yuv420p"]);
    if let Some(f) = with_output_fps(filter, v) {
        a.push("-vf".into());
        a.push(f);
    }
    if range_tags {
        a.extend(color_tag_args());
    }
    if let Some(t) = v.tune.as_ref().filter(|t| !t.is_empty()) {
        a.push_all(["-tune", t.as_str()]);
    }
    a
}

/// Compressor presets offered by the script.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CompressorPreset {
    #[default]
    None,
    Light,
    Medium,
    Strong,
    Advanced,
}
impl CompressorPreset {
    pub const ALL: [CompressorPreset; 5] = [
        CompressorPreset::None,
        CompressorPreset::Light,
        CompressorPreset::Medium,
        CompressorPreset::Strong,
        CompressorPreset::Advanced,
    ];
    pub fn label(self) -> &'static str {
        match self {
            CompressorPreset::None => "none",
            CompressorPreset::Light => "light",
            CompressorPreset::Medium => "medium",
            CompressorPreset::Strong => "strong",
            CompressorPreset::Advanced => "advanced…",
        }
    }
    pub fn help(self) -> &'static str {
        match self {
            CompressorPreset::None => "no compression, just use the gain",
            CompressorPreset::Light => "gentle control for a small boost",
            CompressorPreset::Medium => "balanced default for most speech and mixed content",
            CompressorPreset::Strong => "firmer peak control when pushing audio harder",
            CompressorPreset::Advanced => "set ratio, threshold, attack, release and make-up gain below",
        }
    }
}

/// acompressor parameters in user units (dB / ms).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CompressorParams {
    pub threshold_db: f64,
    pub ratio: f64,
    pub knee: f64,
    pub makeup_db: f64,
    pub attack_ms: f64,
    pub release_ms: f64,
}
impl Default for CompressorParams {
    fn default() -> Self {
        // Script defaults ($defaultCompression*)
        CompressorParams { threshold_db: -18.0, ratio: 2.0, knee: 4.0, makeup_db: 2.0, attack_ms: 20.0, release_ms: 250.0 }
    }
}

impl CompressorParams {
    /// Resolve a preset to concrete parameters (`advanced` returns the user's values).
    pub fn for_preset(preset: CompressorPreset, advanced: &CompressorParams) -> Option<CompressorParams> {
        match preset {
            CompressorPreset::None => None,
            CompressorPreset::Light => Some(CompressorParams { threshold_db: -16.0, ratio: 1.5, knee: 6.0, makeup_db: 1.0, attack_ms: 25.0, release_ms: 300.0 }),
            CompressorPreset::Medium => Some(CompressorParams { threshold_db: -18.0, ratio: 2.0, knee: 4.0, makeup_db: 2.0, attack_ms: 20.0, release_ms: 250.0 }),
            CompressorPreset::Strong => Some(CompressorParams { threshold_db: -20.0, ratio: 3.0, knee: 3.0, makeup_db: 2.0, attack_ms: 10.0, release_ms: 180.0 }),
            CompressorPreset::Advanced => Some(*advanced),
        }
    }

    /// Same limits as the script's advanced prompts.
    pub fn validate(&self) -> Result<(), String> {
        if !(-60.0..=0.0).contains(&self.threshold_db) {
            return Err(format!("Invalid compression threshold: {} dB (must be -60..0)", self.threshold_db));
        }
        if !(1.0..=20.0).contains(&self.ratio) {
            return Err(format!("Invalid compression ratio: {} (must be 1..20)", self.ratio));
        }
        if !(1.0..=8.0).contains(&self.knee) {
            return Err(format!("Invalid knee value: {} (must be 1..8)", self.knee));
        }
        if !(-12.0..=12.0).contains(&self.makeup_db) {
            return Err(format!("Invalid makeup gain: {} dB (must be -12..12)", self.makeup_db));
        }
        if !(0.01..=2000.0).contains(&self.attack_ms) {
            return Err(format!("Invalid attack time: {} ms (must be 0.01..2000)", self.attack_ms));
        }
        if !(1.0..=9000.0).contains(&self.release_ms) {
            return Err(format!("Invalid release time: {} ms (must be 1..9000)", self.release_ms));
        }
        Ok(())
    }

    /// The acompressor filter string, formatted exactly like the script.
    pub fn filter(&self) -> String {
        format!(
            "acompressor=mode=downward:threshold={}:ratio={}:knee={}:attack={}:release={}:makeup={}",
            fmt_num(db_to_linear(self.threshold_db)),
            fmt_num(self.ratio),
            fmt_num(self.knee),
            fmt_num(self.attack_ms),
            fmt_num(self.release_ms),
            fmt_num(db_to_linear(self.makeup_db)),
        )
    }
}

pub fn db_to_linear(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

/// FFmpeg `alimiter` `limit` range is 0.0625..1, i.e. -24..0 dB.
pub const LIMITER_CEILING_MIN: f64 = -24.0;
pub const LIMITER_CEILING_MAX: f64 = 0.0;
pub const LIMITER_RELEASE_MIN: f64 = 1.0;
pub const LIMITER_RELEASE_MAX: f64 = 8000.0;
/// Small lookahead attack (ms); FFmpeg allows 0.1..80, default 5.
pub const LIMITER_ATTACK_MS: f64 = 1.0;
pub const LIMITER_RELEASE_DEFAULT_MS: f64 = 50.0;

/// Hard peak limiter (FFmpeg `alimiter`). Off by default. Missing in older presets = off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PeakLimiter {
    pub enabled: bool,
    /// Ceiling in dB (0 = full scale). Default -1.0.
    pub ceiling_db: f64,
    /// Release in milliseconds (advanced). Default 50.
    pub release_ms: f64,
}

impl Default for PeakLimiter {
    fn default() -> Self {
        PeakLimiter { enabled: false, ceiling_db: -1.0, release_ms: LIMITER_RELEASE_DEFAULT_MS }
    }
}

impl PeakLimiter {
    pub fn is_on(&self) -> bool {
        self.enabled
    }

    pub fn clamped_ceiling(&self) -> f64 {
        self.ceiling_db.clamp(LIMITER_CEILING_MIN, LIMITER_CEILING_MAX)
    }

    pub fn clamped_release(&self) -> f64 {
        self.release_ms.clamp(LIMITER_RELEASE_MIN, LIMITER_RELEASE_MAX)
    }

    pub fn warnings(&self) -> Vec<String> {
        if !self.enabled {
            return vec![];
        }
        let mut w = Vec::new();
        if self.ceiling_db < LIMITER_CEILING_MIN || self.ceiling_db > LIMITER_CEILING_MAX {
            w.push(format!(
                "Limiter ceiling {} dB is outside the allowed range ({:.0}..{:.0}); using {} dB.",
                fmt_num(self.ceiling_db),
                LIMITER_CEILING_MIN,
                LIMITER_CEILING_MAX,
                fmt_num(self.clamped_ceiling())
            ));
        }
        if self.release_ms < LIMITER_RELEASE_MIN || self.release_ms > LIMITER_RELEASE_MAX {
            w.push(format!(
                "Limiter release {} ms is outside the allowed range ({:.0}..{:.0}); using {} ms.",
                fmt_num(self.release_ms),
                LIMITER_RELEASE_MIN,
                LIMITER_RELEASE_MAX,
                fmt_num(self.clamped_release())
            ));
        }
        w
    }

    /// `alimiter=limit=<linear>:attack=<small>:release=<ms>:level=disabled`
    pub fn filter(&self) -> String {
        format!(
            "alimiter=limit={}:attack={}:release={}:level=disabled",
            fmt_num(db_to_linear(self.clamped_ceiling())),
            fmt_num(LIMITER_ATTACK_MS),
            fmt_num(self.clamped_release()),
        )
    }
}

/// AAC settings plus optional gain/compressor/loudness/limiter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioEncode {
    pub bitrate_k: u32,
    pub gain_db: f64,
    pub compressor: CompressorPreset,
    /// Used when `compressor == Advanced`.
    pub advanced: CompressorParams,
    /// Two-pass EBU R128 loudness (off by default; missing in older presets = off).
    pub loudness: super::loudnorm::LoudnessNorm,
    /// Hard peak limiter (off by default; missing in older presets = off).
    pub limiter: PeakLimiter,
    /// Codec (codecs branch). Missing in older presets = AAC.
    pub codec: super::codecs::AudioCodec,
    /// AC3 bitrate (kbps).
    pub ac3_bitrate_k: u32,
    /// Most channels in any source audio track (from ffprobe; not saved). AC3 downmixes > 5.1.
    #[serde(skip)]
    pub source_channels: Option<u32>,
    /// First audio stream sample rate (from ffprobe; not saved). Used for loudnorm aresample.
    #[serde(skip)]
    pub source_sample_rate: Option<u32>,
    /// Mix every channel down to one mono channel (`-ac 1`). Off by default; missing in older presets = off.
    #[serde(default)]
    pub mono: bool,
}
impl Default for AudioEncode {
    fn default() -> Self {
        AudioEncode { bitrate_k: 192, gain_db: 0.0, compressor: CompressorPreset::None, advanced: CompressorParams::default(), loudness: Default::default(), limiter: Default::default(), codec: Default::default(), ac3_bitrate_k: 448, source_channels: None, source_sample_rate: None, mono: false }
    }
}

impl AudioEncode {
    pub fn validate(&self) -> Result<(), String> {
        if !(-30.0..=30.0).contains(&self.gain_db) {
            return Err(format!("Invalid audio gain: {} (must be -30..+30 dB)", self.gain_db));
        }
        if self.bitrate_k == 0 {
            return Err("Audio bitrate must be > 0".into());
        }
        if let Some(c) = CompressorParams::for_preset(self.compressor, &self.advanced) {
            c.validate()?;
        }
        Ok(())
    }

    /// Sample rate used for loudnorm `aresample` (source rate, or 48 kHz if unknown).
    pub fn loudnorm_sample_rate(&self) -> u32 {
        super::loudnorm::sample_rate_or_default(self.source_sample_rate)
    }

    /// `volume`, `acompressor`, loudnorm placeholder, `alimiter`, `aresample` — or None when nothing to do.
    ///
    /// Order: Gain (skipped when loudness is on), compressor, loudness, limiter, then aresample
    /// (only when loudness is on; the loudnorm step is a placeholder until the measure pass).
    pub fn filter_chain(&self) -> Option<String> {
        let mut parts = Vec::new();
        if self.gain_db != 0.0 && !self.loudness.is_on() {
            parts.push(format!("volume={}dB", fmt_num(self.gain_db)));
        }
        if let Some(c) = CompressorParams::for_preset(self.compressor, &self.advanced) {
            parts.push(c.filter());
        }
        if self.loudness.is_on() {
            parts.push(super::loudnorm::LOUDNORM_APPLY_TOKEN.to_string());
        }
        if self.limiter.is_on() {
            parts.push(self.limiter.filter());
        }
        if self.loudness.is_on() {
            parts.push(format!("aresample={}", self.loudnorm_sample_rate()));
        }
        if parts.is_empty() {
            None
        } else {
            Some(parts.join(","))
        }
    }

    /// One-line summary of the active audio filters, in signal-chain order.
    /// Returns `Signal chain: none` when nothing is applied.
    pub fn signal_chain_summary(&self) -> String {
        let mut steps = Vec::new();
        if self.gain_db != 0.0 && !self.loudness.is_on() {
            let g = fmt_num(self.gain_db);
            let signed = if self.gain_db > 0.0 { format!("+{g}") } else { g };
            steps.push(format!("Gain {signed} dB"));
        }
        if self.compressor != CompressorPreset::None {
            let name = match self.compressor {
                CompressorPreset::Light => "Light",
                CompressorPreset::Medium => "Medium",
                CompressorPreset::Strong => "Strong",
                CompressorPreset::Advanced => "Advanced",
                CompressorPreset::None => "none",
            };
            steps.push(format!("Compressor {name}"));
        }
        if self.loudness.is_on() {
            steps.push(format!("Loudness {} LUFS", fmt_num(self.loudness.clamped().0)));
        }
        if self.limiter.is_on() {
            steps.push(format!("Limiter {} dB", fmt_num(self.limiter.clamped_ceiling())));
        }
        if steps.is_empty() {
            "Signal chain: none".into()
        } else {
            format!("Signal chain: {}", steps.join(" -> "))
        }
    }

    /// `-c:a aac -b:a Nk`
    pub fn aac_args(&self) -> Vec<String> {
        let mut a: Vec<String> = vec!["-c:a".into(), "aac".into(), "-b:a".into(), format!("{}k", self.bitrate_k)];
        if self.mono {
            a.push_all(["-ac", "1"]);
        }
        a
    }
}

/// Join non-empty filter parts with ','.
pub fn join_filters(parts: &[Option<String>]) -> Option<String> {
    let v: Vec<&str> = parts.iter().flatten().map(|s| s.as_str()).filter(|s| !s.is_empty()).collect();
    if v.is_empty() {
        None
    } else {
        Some(v.join(","))
    }
}

/// Target size after a "new vertical resolution" resize.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResizeSize {
    pub width: u32,
    pub height: u32,
    /// Source used a non-square sample aspect; the scale filter is followed by `setsar=1`.
    pub anamorphic: bool,
}

impl ResizeSize {
    /// Square-pixel resize (same `scale=W:H` as before, no `setsar`).
    pub fn pixels(width: u32, height: u32) -> Self {
        ResizeSize { width, height, anamorphic: false }
    }

    pub fn filter(&self) -> String {
        if self.anamorphic {
            format!("scale={}:{},setsar=1", self.width, self.height)
        } else {
            format!("scale={}:{}", self.width, self.height)
        }
    }

    /// Short display-aspect label such as "4:3", when anamorphic correction applies.
    pub fn display_label(&self, src_w: u32, src_h: u32, sar: Option<(u32, u32)>, dar: Option<(u32, u32)>) -> Option<String> {
        if !self.anamorphic {
            return None;
        }
        display_aspect_label(src_w, src_h, sar, dar)
    }
}

/// Parse ffprobe `sample_aspect_ratio` / `display_aspect_ratio` ("8:9", "4:3", "N/A").
pub fn parse_aspect_ratio(s: &str) -> Option<(u32, u32)> {
    let s = s.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("n/a") || s == "0:1" || s == "0/0" {
        return None;
    }
    let (n, d) = s.split_once(':').or_else(|| s.split_once('/'))?;
    let n: u32 = n.trim().parse().ok()?;
    let d: u32 = d.trim().parse().ok()?;
    (n > 0 && d > 0).then_some((n, d))
}

fn reduce_ratio(n: u64, d: u64) -> Option<(u32, u32)> {
    if n == 0 || d == 0 {
        return None;
    }
    let g = {
        let mut a = n;
        let mut b = d;
        while b != 0 {
            let t = b;
            b = a % b;
            a = t;
        }
        a
    };
    let n = n / g;
    let d = d / g;
    if n > u32::MAX as u64 || d > u32::MAX as u64 {
        // Fall back to a short label later; still a valid aspect as f64.
        return None;
    }
    Some((n as u32, d as u32))
}

/// Human-readable DAR such as "4:3".
pub fn display_aspect_label(width: u32, height: u32, sar: Option<(u32, u32)>, dar: Option<(u32, u32)>) -> Option<String> {
    if let Some((n, d)) = dar.filter(|(n, d)| *n > 0 && *d > 0) {
        let (n, d) = reduce_ratio(n as u64, d as u64).unwrap_or((n, d));
        return Some(format!("{n}:{d}"));
    }
    if let Some((sn, sd)) = sar.filter(|(n, d)| *n > 0 && *d > 0 && n != d) {
        if let Some((n, d)) = reduce_ratio(width as u64 * sn as u64, height as u64 * sd as u64) {
            return Some(format!("{n}:{d}"));
        }
    }
    None
}

/// Display aspect (width/height) and whether the source is anamorphic (non-square SAR,
/// or a DAR that does not match the pixel aspect).
pub fn display_aspect(width: u32, height: u32, sar: Option<(u32, u32)>, dar: Option<(u32, u32)>) -> (f64, bool) {
    let pixel = width as f64 / height as f64;
    if let Some((n, d)) = sar.filter(|(n, d)| *n > 0 && *d > 0 && n != d) {
        return ((width as f64 * n as f64) / (height as f64 * d as f64), true);
    }
    if let Some((n, d)) = dar.filter(|(n, d)| *n > 0 && *d > 0) {
        let display = n as f64 / d as f64;
        if (display - pixel).abs() > 0.01 {
            return (display, true);
        }
    }
    (pixel, false)
}

/// Resize using the *display* aspect when the source is anamorphic (e.g. 720×480
/// NTSC 4:3 -> 1440×1080). Square-pixel or missing SAR matches [`resize_dims`].
pub fn resize_to(
    width: u32,
    height: u32,
    sar: Option<(u32, u32)>,
    dar: Option<(u32, u32)>,
    target_height: u32,
) -> Result<ResizeSize, String> {
    let (aspect, anamorphic) = display_aspect(width, height, sar, dar);
    if width == 0 || height == 0 {
        return Err(format!("Invalid source resolution {width}x{height}"));
    }
    if !(1..=4320).contains(&target_height) {
        return Err(format!("Invalid vertical resolution: {target_height} (1..4320)"));
    }
    let mut h = target_height;
    if !h.is_multiple_of(2) {
        h += 1;
    }
    let mut w = (h as f64 * aspect).round_ties_even() as u32;
    if !w.is_multiple_of(2) {
        w += 1;
    }
    if w == 0 {
        return Err(format!("Invalid resolution: {w}x{h}"));
    }
    Ok(ResizeSize { width: w, height: h, anamorphic })
}

/// Resize keeping the *pixel* aspect with even dimensions, exactly like the script:
/// odd target height is bumped +1, width = Round(h * w/h) (banker's rounding like
/// .NET Math.Round), bumped +1 if odd. Used for square-pixel sources and goldens.
pub fn resize_dims(width: u32, height: u32, target_height: u32) -> Result<(u32, u32), String> {
    if width == 0 || height == 0 {
        return Err(format!("Invalid source resolution {}x{}", width, height));
    }
    if !(1..=4320).contains(&target_height) {
        return Err(format!("Invalid vertical resolution: {} (1..4320)", target_height));
    }
    let mut h = target_height;
    if !h.is_multiple_of(2) {
        h += 1;
    }
    let aspect = width as f64 / height as f64;
    let mut w = (h as f64 * aspect).round_ties_even() as u32;
    if !w.is_multiple_of(2) {
        w += 1;
    }
    if w == 0 {
        return Err(format!("Invalid resolution: {}x{}", w, h));
    }
    Ok((w, h))
}

/// Whether to deinterlace one file. None = follow what ffprobe finds (deinterlace only
/// interlaced video); Some(b) = the user ticked or unticked the box, which always wins.
pub fn deinterlace_wanted(choice: Option<bool>, interlaced: bool) -> bool {
    choice.unwrap_or(interlaced)
}

/// Old saves had a "deinterlace" box that was on by default and only acted on interlaced files,
/// plus "Deinterlace anyway". Turn them into the new choice: the untouched default (on, no
/// "anyway") follows what ffprobe finds; unticked stays off; "anyway" stays on.
pub fn legacy_deinterlace_choice(deinterlace: Option<bool>, anyway: Option<bool>) -> Option<bool> {
    match (deinterlace, anyway) {
        (Some(false), _) => Some(false),
        (_, Some(true)) => Some(true),
        _ => None,
    }
}

/// What ffprobe says about interlacing, in plain words, for the line under the Deinterlace box.
pub fn interlace_found(field_order: Option<&str>, by_scan: bool) -> String {
    if by_scan {
        return "Found: interlaced (seen when scanning some frames).".into();
    }
    match field_order.map(|f| f.trim().to_ascii_lowercase()).as_deref() {
        Some("progressive") => "Found: progressive (not interlaced).".into(),
        Some("tt") | Some("tb") => "Found: interlaced, top field first.".into(),
        Some("bb") | Some("bt") => "Found: interlaced, bottom field first.".into(),
        Some(o) if !o.is_empty() && o != "unknown" => format!("Found: interlaced ({o})."),
        _ => "Found: the file does not say whether it is interlaced, so it is treated as progressive.".into(),
    }
}

/// ffprobe `field_order` -> interlaced? (script: present and not progressive/unknown)
pub fn is_interlaced(field_order: Option<&str>) -> bool {
    match field_order {
        Some(f) => !f.is_empty() && f != "progressive" && f != "unknown",
        None => false,
    }
}

/// Subtitle codecs that can go into MP4 (converted to mov_text). Same list as the script.
pub const MP4_TEXT_SUB_CODECS: &[&str] = &["subrip", "srt", "ass", "ssa", "webvtt", "text", "mov_text", "tx3g"];

pub fn mp4_sub_compatible(codec: &str) -> bool {
    MP4_TEXT_SUB_CODECS.contains(&codec)
}

/// Faststart args (only meaningful for MP4/MOV outputs).
pub fn faststart_args() -> Vec<String> {
    vec!["-movflags".into(), "+faststart".into()]
}

/// When a saved preset omitted `faststart`, those modes used to default to on. New jobs default to off.
pub fn missing_faststart() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_range_parse() {
        assert_eq!(ColorRange::parse("tv"), Some(ColorRange::Limited));
        assert_eq!(ColorRange::parse("MPEG"), Some(ColorRange::Limited));
        assert_eq!(ColorRange::parse("limited"), Some(ColorRange::Limited));
        assert_eq!(ColorRange::parse("1"), Some(ColorRange::Limited));
        assert_eq!(ColorRange::parse("pc"), Some(ColorRange::Full));
        assert_eq!(ColorRange::parse("JPEG"), Some(ColorRange::Full));
        assert_eq!(ColorRange::parse("full"), Some(ColorRange::Full));
        assert_eq!(ColorRange::parse("2"), Some(ColorRange::Full));
        assert_eq!(ColorRange::parse("unknown"), None);
        assert_eq!(ColorRange::parse("unspecified"), None);
        assert_eq!(ColorRange::parse(""), None);
        assert_eq!(ColorRange::parse("n/a"), None);
    }

    #[test]
    fn compressor_presets_match_script() {
        let adv = CompressorParams::default();
        assert!(CompressorParams::for_preset(CompressorPreset::None, &adv).is_none());
        let m = CompressorParams::for_preset(CompressorPreset::Medium, &adv).unwrap();
        assert_eq!(
            m.filter(),
            "acompressor=mode=downward:threshold=0.125893:ratio=2:knee=4:attack=20:release=250:makeup=1.258925"
        );
        let l = CompressorParams::for_preset(CompressorPreset::Light, &adv).unwrap();
        assert_eq!(
            l.filter(),
            "acompressor=mode=downward:threshold=0.158489:ratio=1.5:knee=6:attack=25:release=300:makeup=1.122018"
        );
        let s = CompressorParams::for_preset(CompressorPreset::Strong, &adv).unwrap();
        assert_eq!(
            s.filter(),
            "acompressor=mode=downward:threshold=0.1:ratio=3:knee=3:attack=10:release=180:makeup=1.258925"
        );
    }

    #[test]
    fn compressor_validation_limits() {
        let mut c = CompressorParams::default();
        assert!(c.validate().is_ok());
        c.threshold_db = 1.0;
        assert!(c.validate().is_err());
        c = CompressorParams { ratio: 25.0, ..Default::default() };
        assert!(c.validate().is_err());
        c = CompressorParams { knee: 0.5, ..Default::default() };
        assert!(c.validate().is_err());
        c = CompressorParams { attack_ms: 0.0, ..Default::default() };
        assert!(c.validate().is_err());
        c = CompressorParams { release_ms: 9001.0, ..Default::default() };
        assert!(c.validate().is_err());
    }

    #[test]
    fn audio_chain() {
        let mut a = AudioEncode::default();
        assert_eq!(a.filter_chain(), None);
        a.gain_db = 3.5;
        assert_eq!(a.filter_chain().unwrap(), "volume=3.5dB");
        a.compressor = CompressorPreset::Strong;
        assert!(a.filter_chain().unwrap().starts_with("volume=3.5dB,acompressor=mode=downward:threshold=0.1:"));
        a.gain_db = -40.0;
        assert!(a.validate().is_err());
        assert_eq!(AudioEncode::default().aac_args(), vec!["-c:a", "aac", "-b:a", "192k"]);
        // Loudness on: gain is skipped; apply placeholder then aresample at the end.
        let mut l = AudioEncode::default();
        l.gain_db = 3.5;
        l.loudness.enabled = true;
        l.loudness.target_lufs = -16.0;
        assert_eq!(l.filter_chain().unwrap(), format!("{},aresample=48000", super::super::loudnorm::LOUDNORM_APPLY_TOKEN));
        l.compressor = CompressorPreset::Strong;
        let chain = l.filter_chain().unwrap();
        assert!(chain.starts_with("acompressor="), "{chain}");
        assert!(chain.contains(&format!(",{},", super::super::loudnorm::LOUDNORM_APPLY_TOKEN)), "{chain}");
        assert!(chain.ends_with(",aresample=48000"), "{chain}");
        assert!(!chain.contains("volume="), "{chain}");
        assert_eq!(AudioEncode::default().signal_chain_summary(), "Signal chain: none");
    }

    #[test]
    fn limiter_filter_and_chain_order() {
        assert_eq!(fmt_num(db_to_linear(-1.0)), "0.891251");
        assert_eq!(fmt_num(db_to_linear(0.0)), "1");
        let mut a = AudioEncode::default();
        a.limiter.enabled = true;
        a.limiter.ceiling_db = -1.0;
        assert_eq!(a.limiter.filter(), "alimiter=limit=0.891251:attack=1:release=50:level=disabled");
        assert_eq!(a.filter_chain().unwrap(), "alimiter=limit=0.891251:attack=1:release=50:level=disabled");
        assert_eq!(a.signal_chain_summary(), "Signal chain: Limiter -1 dB");
        // Gain -> compressor -> loudness -> limiter -> aresample (gain skipped when loudness is on).
        a.gain_db = 3.0;
        a.compressor = CompressorPreset::Medium;
        a.loudness.enabled = true;
        a.loudness.target_lufs = -14.0;
        let chain = a.filter_chain().unwrap();
        assert!(!chain.contains("volume="), "{chain}");
        assert!(chain.starts_with("acompressor="), "{chain}");
        assert!(chain.contains(&format!(",{},alimiter=limit=0.891251:attack=1:release=50:level=disabled,aresample=48000", super::super::loudnorm::LOUDNORM_APPLY_TOKEN)), "{chain}");
        assert_eq!(a.signal_chain_summary(), "Signal chain: Compressor Medium -> Loudness -14 LUFS -> Limiter -1 dB");
        // Gain + limiter, no loudness: hard limit with boost.
        let mut b = AudioEncode::default();
        b.gain_db = 3.0;
        b.limiter.enabled = true;
        b.limiter.ceiling_db = -1.0;
        assert_eq!(b.filter_chain().unwrap(), "volume=3dB,alimiter=limit=0.891251:attack=1:release=50:level=disabled");
        assert_eq!(b.signal_chain_summary(), "Signal chain: Gain +3 dB -> Limiter -1 dB");
        b.limiter.ceiling_db = 2.0;
        let w = b.limiter.warnings();
        assert!(w.iter().any(|s| s.contains("0 dB") || s.contains("0")), "{w:?}");
        assert_eq!(b.limiter.clamped_ceiling(), 0.0);
    }

    #[test]
    fn resize_math() {
        assert_eq!(resize_dims(1920, 1080, 720).unwrap(), (1280, 720));
        assert_eq!(resize_dims(1920, 1080, 719).unwrap(), (1280, 720)); // odd height bumped
        assert_eq!(resize_dims(1366, 768, 720).unwrap(), (1282, 720)); // 1280.625 -> 1281 -> even 1282
        assert_eq!(resize_dims(720, 480, 1080).unwrap(), (1620, 1080));
        // Square-pixel / missing SAR must match resize_dims (goldens).
        assert_eq!(resize_to(720, 480, None, None, 1080).unwrap(), ResizeSize::pixels(1620, 1080));
        assert_eq!(resize_to(1920, 1080, Some((1, 1)), Some((16, 9)), 720).unwrap(), ResizeSize::pixels(1280, 720));
        // 720x480 NTSC 4:3 (SAR 8:9) -> 1440x1080, anamorphic.
        let ntsc = resize_to(720, 480, Some((8, 9)), Some((4, 3)), 1080).unwrap();
        assert_eq!(ntsc, ResizeSize { width: 1440, height: 1080, anamorphic: true });
        assert_eq!(ntsc.filter(), "scale=1440:1080,setsar=1");
        assert_eq!(display_aspect_label(720, 480, Some((8, 9)), Some((4, 3))).as_deref(), Some("4:3"));
        assert_eq!(parse_aspect_ratio("8:9"), Some((8, 9)));
        assert_eq!(parse_aspect_ratio("N/A"), None);
        assert_eq!(parse_aspect_ratio("1:1"), Some((1, 1)));
        // banker's rounding: 4x3 -> h=2 gives 2.666.. -> 3 -> 4
        assert_eq!(resize_dims(4, 3, 2).unwrap(), (4, 2));
        // exact .5 tie rounds to even: w/h = 5/4, h=2 -> 2.5 -> 2
        assert_eq!(resize_dims(5, 4, 2).unwrap(), (2, 2));
        assert!(resize_dims(1920, 1080, 0).is_err());
        assert!(resize_dims(1920, 1080, 5000).is_err());
    }

    #[test]
    fn x264() {
        let v = VideoEncode { crf: 20, preset: "fast".into(), tune: Some("film".into()), ..Default::default() };
        assert_eq!(
            x264_args(&v, Some("bwdif"), true),
            vec!["-c:v", "libx264", "-crf", "20", "-preset", "fast", "-pix_fmt", "yuv420p", "-vf", "bwdif",
                 "-color_range", "tv", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709",
                 "-tune", "film"]
        );
        let v = VideoEncode::default();
        assert_eq!(x264_args(&v, None, false), vec!["-c:v", "libx264", "-crf", "22", "-preset", "slow", "-pix_fmt", "yuv420p"]);
    }

    #[test]
    fn interlace_flag() {
        assert!(is_interlaced(Some("tt")));
        assert!(is_interlaced(Some("tb")));
        assert!(!is_interlaced(Some("progressive")));
        assert!(!is_interlaced(Some("unknown")));
        assert!(!is_interlaced(None));
    }

    #[test]
    fn filters_join() {
        assert_eq!(join_filters(&[None, Some("".into())]), None);
        assert_eq!(join_filters(&[Some(DEINTERLACE_FILTER.into()), Some(RANGE_FILTER.into())]).unwrap(),
                   format!("{},{}", DEINTERLACE_FILTER, RANGE_FILTER));
    }

    #[test]
    fn mp4_subs() {
        assert!(mp4_sub_compatible("subrip"));
        assert!(mp4_sub_compatible("ass"));
        assert!(!mp4_sub_compatible("hdmv_pgs_subtitle"));
        assert!(!mp4_sub_compatible("dvd_subtitle"));
    }

    #[test]
    fn passthrough_flags() {
        assert!(Passthrough::None.encodes_video() && Passthrough::None.encodes_audio());
        assert!(Passthrough::Audio.encodes_video() && !Passthrough::Audio.encodes_audio());
        assert!(!Passthrough::Video.encodes_video() && Passthrough::Video.encodes_audio());
        assert!(!Passthrough::Both.encodes_video() && !Passthrough::Both.encodes_audio());
    }

    #[test]
    fn convert_to_mono_adds_ac_1_only_when_on() {
        let off = AudioEncode::default();
        assert!(!off.mono);
        assert_eq!(off.aac_args(), vec!["-c:a", "aac", "-b:a", "192k"]);
        let on = AudioEncode { mono: true, ..Default::default() };
        assert_eq!(on.aac_args(), vec!["-c:a", "aac", "-b:a", "192k", "-ac", "1"]);
        // older presets without the field load with mono off
        let old: AudioEncode = serde_json::from_str(r#"{"bitrate_k":160}"#).unwrap();
        assert!(!old.mono);
    }
}

#[cfg(test)]
mod source_range_tests {
    use super::*;

    #[test]
    fn detect_range_branches() {
        use DetectedRange as D;
        assert_eq!(detect_range(Some(ColorRange::Limited), Some("yuv420p")), D::Limited);
        assert_eq!(detect_range(Some(ColorRange::Full), Some("yuv420p")), D::Full);
        assert_eq!(detect_range(None, Some("yuvj420p")), D::FullYuvj);
        // yuvj is full range even when the tag says otherwise
        assert_eq!(detect_range(Some(ColorRange::Limited), Some("yuvj422p")), D::FullYuvj);
        assert_eq!(detect_range(None, Some("yuv420p")), D::UntaggedYuv);
        assert_eq!(detect_range(None, Some("yuv420p10le")), D::UntaggedYuv);
        for rgb in ["rgb24", "bgr24", "bgra", "gbrp", "gbrp10le", "argb", "rgba", "0rgb", "pal8"] {
            assert_eq!(detect_range(None, Some(rgb)), D::Rgb, "{rgb}");
            assert_eq!(detect_range(Some(ColorRange::Limited), Some(rgb)), D::Rgb, "{rgb} tagged tv is still RGB");
        }
        assert_eq!(detect_range(None, None), D::Unknown);
        assert_eq!(detect_range(None, Some("")), D::Unknown);
        assert_eq!(detect_range(Some(ColorRange::Limited), None), D::Limited);
        assert_eq!(detect_range(Some(ColorRange::Full), None), D::Full);
    }

    #[test]
    fn nothing_is_chosen_for_a_full_range_file_until_the_user_picks() {
        use DetectedRange as D;
        for d in [D::Full, D::FullYuvj, D::Rgb] {
            let r = decide_range(SourceRange::Ask, d);
            assert!(r.needs_choice && r.warn, "{d:?}");
            assert_eq!(r.action, RangeAction::None, "no range step until the user picks ({d:?})");
        }
        // limited / untagged / not probed need no pick; limited and untagged are left as they are
        for (d, act) in [(D::Limited, RangeAction::KeepTv), (D::UntaggedYuv, RangeAction::KeepTv), (D::Unknown, RangeAction::None)] {
            let r = decide_range(SourceRange::Ask, d);
            assert!(!r.needs_choice && !r.warn, "{d:?}");
            assert_eq!(r.action, act, "{d:?}");
        }
        assert!(decide_range(SourceRange::Ask, D::Limited).note.contains("Already TV range"));
    }

    #[test]
    fn a_choice_is_applied_to_full_range_files_without_asking() {
        use DetectedRange as D;
        for d in [D::Full, D::FullYuvj, D::Rgb] {
            let rgb = d == D::Rgb;
            let c = decide_range(SourceRange::ConvertTv, d);
            let want = if rgb { RangeAction::ConvertRgb } else { RangeAction::Convert };
            assert_eq!((c.action, c.needs_choice, c.warn), (want, false, false), "{d:?}");
            let k = decide_range(SourceRange::KeepFull, d);
            let want = if rgb { RangeAction::KeepFullRgb } else { RangeAction::KeepFull };
            assert_eq!((k.action, k.needs_choice, k.warn), (want, false, false), "{d:?}");
            assert!(k.action.keeps_full());
            let t = decide_range(SourceRange::KeepTv, d);
            let want = if rgb { RangeAction::KeepTvRgb } else { RangeAction::KeepTv };
            assert_eq!((t.action, t.needs_choice, t.warn), (want, false, true), "treating full as TV warns ({d:?})");
            assert!(!t.action.keeps_full());
        }
        assert!(decide_range(SourceRange::KeepTv, D::Rgb).note.contains("video levels"));
    }

    #[test]
    fn a_file_that_says_tv_range_is_never_squeezed_or_relabelled_full() {
        use DetectedRange as D;
        for s in SourceRange::ALL {
            let r = decide_range(s, D::Limited);
            assert_eq!((r.action, r.needs_choice, r.warn), (RangeAction::KeepTv, false, false), "{s:?}");
        }
        // untagged video is treated as TV range; only an explicit Convert squeezes it
        assert_eq!(decide_range(SourceRange::ConvertTv, D::UntaggedYuv).action, RangeAction::Convert);
        for s in [SourceRange::Ask, SourceRange::KeepFull, SourceRange::KeepTv] {
            assert_eq!(decide_range(s, D::UntaggedYuv).action, RangeAction::KeepTv, "{s:?}");
        }
        // not probed: never a range step
        for s in SourceRange::ALL {
            assert_eq!(decide_range(s, D::Unknown).action, RangeAction::None, "{s:?}");
        }
    }

    #[test]
    fn the_status_line_says_what_was_found() {
        use DetectedRange as D;
        assert_eq!(D::Full.status(), "This video is Full range (0–255)");
        assert_eq!(D::FullYuvj.status(), D::Full.status());
        assert_eq!(D::Limited.status(), "This video is Limited (TV) range (16–235)");
        assert_eq!(D::UntaggedYuv.status(), "Range not tagged – treated as TV range");
        assert!(D::Rgb.status().contains("Full range") && D::Rgb.is_full() && !D::Limited.is_full());
    }

    #[test]
    fn source_range_serde_old_names_and_default() {
        assert_eq!(SourceRange::default(), SourceRange::Ask);
        for r in SourceRange::ALL {
            let j = serde_json::to_string(&r).unwrap();
            assert_eq!(serde_json::from_str::<SourceRange>(&j).unwrap(), r);
        }
        // names saved by the 1.5.1 test builds
        assert_eq!(serde_json::from_str::<SourceRange>("\"Auto\"").unwrap(), SourceRange::Ask);
        assert_eq!(serde_json::from_str::<SourceRange>("\"ConvertFull\"").unwrap(), SourceRange::ConvertTv);
        assert_eq!(KEEP_TV_FILTER, "scale=in_range=tv:out_range=tv");
        assert_eq!(KEEP_FULL_FILTER, "scale=in_range=full:out_range=full");
    }

    #[test]
    fn full_range_tags_replace_only_the_range() {
        let mut a: Vec<String> = ["-vf", "x"].iter().map(|s| s.to_string()).chain(color_tag_args()).collect();
        retag_full_range(&mut a);
        let full = color_tag_args_full();
        assert_eq!(&a[2..], &full[..]);
        assert_eq!(full[1], "pc");
        assert_eq!(&full[2..], &color_tag_args()[2..]);
    }

    #[test]
    fn deinterlace_follows_ffprobe_unless_the_user_chose() {
        assert!(deinterlace_wanted(None, true));
        assert!(!deinterlace_wanted(None, false), "progressive is never double-rated by default");
        assert!(!deinterlace_wanted(Some(false), true));
        assert!(deinterlace_wanted(Some(true), false));
        for f in ["tt", "bb", "tb", "bt"] {
            assert!(is_interlaced(Some(f)), "{f}");
        }
        for f in [Some("progressive"), Some("unknown"), Some(""), None] {
            assert!(!is_interlaced(f), "{f:?}");
        }
    }

    #[test]
    fn old_deinterlace_boxes_become_the_new_choice() {
        assert_eq!(legacy_deinterlace_choice(None, None), None);
        assert_eq!(legacy_deinterlace_choice(Some(true), Some(false)), None, "the old default follows ffprobe");
        assert_eq!(legacy_deinterlace_choice(Some(false), Some(false)), Some(false));
        assert_eq!(legacy_deinterlace_choice(Some(false), Some(true)), Some(false), "off stayed off even with anyway");
        assert_eq!(legacy_deinterlace_choice(Some(true), Some(true)), Some(true));
    }

    #[test]
    fn the_interlace_line_says_what_was_found() {
        assert!(interlace_found(Some("progressive"), false).contains("progressive"));
        assert!(interlace_found(Some("tt"), false).contains("top field first"));
        assert!(interlace_found(Some("bt"), false).contains("bottom field first"));
        assert!(interlace_found(None, false).contains("does not say"));
        assert!(interlace_found(Some("unknown"), false).contains("does not say"));
        assert!(interlace_found(Some("progressive"), true).contains("interlaced"));
    }
}

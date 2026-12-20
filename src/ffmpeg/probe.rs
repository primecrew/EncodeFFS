//! ffprobe JSON parsing (pure) and invocation.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use serde::Deserialize;

use crate::cmd::common::{is_interlaced, ColorRange};
use crate::cmd::reencode::StreamRef;
use crate::cmd::subs::SubStreamInfo;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct StreamInfo {
    pub index: u32,
    pub codec_type: String,
    pub codec_name: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration: Option<f64>,
    pub field_order: Option<String>,
    /// Sample aspect ratio from ffprobe (e.g. 8:9). None if missing or 1:1 is still stored when present.
    pub sar: Option<(u32, u32)>,
    /// Display aspect ratio from ffprobe (e.g. 4:3).
    pub dar: Option<(u32, u32)>,
    /// Set when a short `idet` frame scan found interlacing and ffprobe did not already report it.
    pub interlaced_by_scan: bool,
    pub sample_rate: Option<u32>,
    pub channels: Option<u32>,
    pub language: Option<String>,
    pub title: Option<String>,
    pub profile: Option<String>,
    pub pix_fmt: Option<String>,
    pub color_range: Option<String>,
    pub color_space: Option<String>,
    pub color_primaries: Option<String>,
    pub color_transfer: Option<String>,
    /// Average frame rate (frames/s) for video streams.
    pub fps: Option<f64>,
    pub bit_rate: Option<u64>,
    pub channel_layout: Option<String>,
    pub default: bool,
    pub forced: bool,
    /// Cover art stored as a video stream.
    pub attached_pic: bool,
    /// Bit depth from ffprobe (`bits_per_raw_sample`), when reported and not zero.
    pub bits_per_raw_sample: Option<u32>,
    /// Attachment file name (from the `filename` tag), when present.
    pub filename: Option<String>,
    /// Attachment MIME type (from the `mimetype` tag), when present.
    pub mimetype: Option<String>,
    /// Names of per-stream side data (HDR10 mastering metadata, Dolby Vision, and so on).
    pub side_data: Vec<String>,
    /// Codec level as ffprobe reports it (H.264 40 = 4.0, HEVC 120 = 4.0, MPEG-2 8 = Main).
    pub level: Option<i64>,
    /// `r_frame_rate`: the lowest rate that can represent every timestamp exactly.
    pub r_fps: Option<f64>,
    /// `avg_frame_rate`: frames divided by duration.
    pub avg_fps: Option<f64>,
    /// Rotation in degrees from the Display Matrix side data (or the old `rotate` tag), when present and not 0.
    pub rotation: Option<f64>,
    /// Audio bit depth from ffprobe (`bits_per_sample`), when reported and not zero.
    pub bits_per_sample: Option<u32>,
}

impl StreamInfo {
    /// User-facing name: the title when set, otherwise "Track N (stereo, 48 kHz)".
    pub fn audio_label(&self, track_1based: usize) -> String {
        if let Some(t) = self.title.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            return t.to_string();
        }
        let ch = match self.channels {
            Some(1) => "mono".to_string(),
            Some(2) => "stereo".to_string(),
            Some(n) => format!("{n} ch"),
            None => "audio".to_string(),
        };
        let rate = match self.sample_rate {
            Some(r) if r % 1000 == 0 => format!(", {} kHz", r / 1000),
            Some(r) => format!(", {:.1} kHz", r as f64 / 1000.0),
            None => String::new(),
        };
        format!("Track {track_1based} ({ch}{rate})")
    }
}

/// A chapter already present in the file (seconds).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProbeChapter {
    pub start: f64,
    pub end: f64,
    pub title: String,
}

/// A program in a container that has them (MPEG-TS, some broadcast files). Not DVD/Blu-ray angles.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProbeProgram {
    pub id: i64,
    pub name: Option<String>,
    pub provider: Option<String>,
    pub nb_streams: usize,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MediaInfo {
    pub streams: Vec<StreamInfo>,
    pub format_duration: Option<f64>,
    pub chapters: Vec<ProbeChapter>,
    pub format_name: Option<String>,
    pub format_long_name: Option<String>,
    pub size: Option<u64>,
    pub bit_rate: Option<u64>,
    /// Container title tag, when the file has one.
    pub title: Option<String>,
    /// `major_brand` tag (isom, mp42, qt, …), used to tell MP4 from QuickTime.
    pub brand: Option<String>,
    /// `compatible_brands` tag, split into individual fourccs (normalised).
    pub compatible_brands: Vec<String>,
    /// Programs (MPEG-TS and similar). Empty for MP4 and Matroska.
    pub programs: Vec<ProbeProgram>,
    /// Every container-level tag (format.tags), keys as ffprobe reports them, sorted by key.
    /// Matroska reports them in capitals (TITLE, DESCRIPTION …); MP4 in lower case.
    pub format_tags: BTreeMap<String, String>,
}

/// The facts the re-encode modes need (script: Get-VideoInfo).
#[derive(Debug, Clone, PartialEq)]
pub struct VideoSummary {
    pub duration_s: f64,
    pub width: u32,
    pub height: u32,
    pub audio_count: usize,
    pub field_order: Option<String>,
    pub interlaced: bool,
    /// True when interlacing was found by the idet frame scan, not by ffprobe field_order.
    pub interlaced_by_scan: bool,
    pub sar: Option<(u32, u32)>,
    pub dar: Option<(u32, u32)>,
}

#[derive(Deserialize)]
struct RawProbe {
    #[serde(default)]
    streams: Vec<RawStream>,
    format: Option<RawFormat>,
    #[serde(default)]
    chapters: Vec<RawChapter>,
    #[serde(default)]
    programs: Vec<RawProgram>,
}
#[derive(Deserialize)]
struct RawFormat {
    duration: Option<serde_json::Value>,
    format_name: Option<String>,
    format_long_name: Option<String>,
    size: Option<serde_json::Value>,
    bit_rate: Option<serde_json::Value>,
    #[serde(default)]
    tags: HashMap<String, String>,
}
#[derive(Deserialize, Default)]
struct RawProgram {
    program_id: Option<i64>,
    program_num: Option<i64>,
    nb_streams: Option<i64>,
    #[serde(default)]
    tags: HashMap<String, String>,
    #[serde(default)]
    streams: Vec<RawStream>,
}
#[derive(Deserialize, Default)]
struct RawSideData {
    side_data_type: Option<String>,
    #[serde(default)]
    rotation: Option<serde_json::Value>,
}
#[derive(Deserialize)]
struct RawChapter {
    start_time: Option<serde_json::Value>,
    end_time: Option<serde_json::Value>,
    #[serde(default)]
    tags: HashMap<String, String>,
}
#[derive(Deserialize, Default)]
struct RawDisposition {
    #[serde(default)]
    default: i64,
    #[serde(default)]
    forced: i64,
    #[serde(default)]
    attached_pic: i64,
}
#[derive(Deserialize)]
struct RawStream {
    index: Option<u32>,
    codec_type: Option<String>,
    codec_name: Option<String>,
    width: Option<serde_json::Value>,
    height: Option<serde_json::Value>,
    duration: Option<serde_json::Value>,
    field_order: Option<String>,
    sample_aspect_ratio: Option<String>,
    display_aspect_ratio: Option<String>,
    sample_rate: Option<serde_json::Value>,
    channels: Option<serde_json::Value>,
    #[serde(default)]
    tags: HashMap<String, String>,
    profile: Option<String>,
    pix_fmt: Option<String>,
    color_range: Option<String>,
    color_space: Option<String>,
    color_primaries: Option<String>,
    color_transfer: Option<String>,
    avg_frame_rate: Option<String>,
    r_frame_rate: Option<String>,
    bit_rate: Option<serde_json::Value>,
    channel_layout: Option<String>,
    bits_per_raw_sample: Option<serde_json::Value>,
    bits_per_sample: Option<serde_json::Value>,
    level: Option<i64>,
    #[serde(default)]
    side_data_list: Vec<RawSideData>,
    #[serde(default)]
    disposition: RawDisposition,
}

/// "30000/1001" -> 29.97; "0/0" -> None.
pub fn parse_rate(s: &str) -> Option<f64> {
    let (n, d) = s.split_once('/').unwrap_or((s, "1"));
    let (n, d): (f64, f64) = (n.trim().parse().ok()?, d.trim().parse().ok()?);
    (n > 0.0 && d > 0.0).then(|| n / d)
}

/// ffprobe emits numbers sometimes as JSON numbers, sometimes as strings ("10.000000", "N/A").
fn num(v: &Option<serde_json::Value>) -> Option<f64> {
    match v {
        Some(serde_json::Value::Number(n)) => n.as_f64(),
        Some(serde_json::Value::String(s)) => s.trim().parse().ok(),
        _ => None,
    }
}

fn tag(tags: &HashMap<String, String>, key: &str) -> Option<String> {
    tags.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.clone()).filter(|v| !v.is_empty())
}

pub fn parse_probe_json(json: &str) -> Result<MediaInfo, String> {
    let raw: RawProbe = serde_json::from_str(json).map_err(|e| format!("Could not parse ffprobe output: {e}"))?;
    let streams = raw
        .streams
        .into_iter()
        .enumerate()
        .map(|(i, s)| StreamInfo {
            index: s.index.unwrap_or(i as u32),
            codec_type: s.codec_type.unwrap_or_default(),
            codec_name: s.codec_name.unwrap_or_default(),
            width: num(&s.width).map(|v| v as u32),
            height: num(&s.height).map(|v| v as u32),
            duration: num(&s.duration),
            field_order: s.field_order,
            sar: s.sample_aspect_ratio.as_deref().and_then(crate::cmd::common::parse_aspect_ratio),
            dar: s.display_aspect_ratio.as_deref().and_then(crate::cmd::common::parse_aspect_ratio),
            interlaced_by_scan: false,
            sample_rate: num(&s.sample_rate).map(|v| v as u32),
            channels: num(&s.channels).map(|v| v as u32),
            language: tag(&s.tags, "language"),
            title: tag(&s.tags, "title"),
            profile: s.profile,
            pix_fmt: s.pix_fmt,
            color_range: s.color_range.filter(|v| !v.trim().is_empty()),
            color_space: s.color_space.filter(|v| !v.trim().is_empty()),
            color_primaries: s.color_primaries.filter(|v| !v.trim().is_empty()),
            color_transfer: s.color_transfer.filter(|v| !v.trim().is_empty()),
            fps: s.avg_frame_rate.as_deref().and_then(parse_rate).or_else(|| s.r_frame_rate.as_deref().and_then(parse_rate)),
            bit_rate: num(&s.bit_rate).map(|v| v as u64),
            channel_layout: s.channel_layout,
            default: s.disposition.default != 0,
            forced: s.disposition.forced != 0,
            attached_pic: s.disposition.attached_pic != 0,
            bits_per_raw_sample: num(&s.bits_per_raw_sample).map(|v| v as u32).filter(|b| *b > 0),
            filename: tag(&s.tags, "filename"),
            mimetype: tag(&s.tags, "mimetype"),
            side_data: s
                .side_data_list
                .iter()
                .filter_map(|d| d.side_data_type.clone())
                .filter(|t| !t.trim().is_empty())
                .collect(),
            level: s.level.filter(|l| *l > 0 && *l < 1000),
            r_fps: s.r_frame_rate.as_deref().and_then(parse_rate),
            avg_fps: s.avg_frame_rate.as_deref().and_then(parse_rate),
            rotation: s
                .side_data_list
                .iter()
                .filter(|d| d.side_data_type.as_deref().is_some_and(|t| t.eq_ignore_ascii_case("Display Matrix")))
                .find_map(|d| num(&d.rotation))
                .or_else(|| tag(&s.tags, "rotate").and_then(|t| t.trim().parse::<f64>().ok()))
                .filter(|r| r.abs() > 0.01),
            bits_per_sample: num(&s.bits_per_sample).map(|v| v as u32).filter(|b| *b > 0),
        })
        .collect();
    let chapters = raw
        .chapters
        .into_iter()
        .map(|c| ProbeChapter { start: num(&c.start_time).unwrap_or(0.0), end: num(&c.end_time).unwrap_or(0.0), title: tag(&c.tags, "title").unwrap_or_default() })
        .collect();
    let programs = raw
        .programs
        .into_iter()
        .map(|p| {
            let nested = p.streams.len();
            ProbeProgram {
                id: p.program_num.or(p.program_id).unwrap_or(0),
                name: tag(&p.tags, "service_name").or_else(|| tag(&p.tags, "title")).or_else(|| tag(&p.tags, "name")),
                provider: tag(&p.tags, "service_provider"),
                nb_streams: p.nb_streams.map(|n| n as usize).filter(|n| *n > 0).unwrap_or(nested),
            }
        })
        .filter(|p| p.id != 0 || p.name.is_some() || p.nb_streams > 0)
        .collect();
    let f = raw.format;
    Ok(MediaInfo {
        streams,
        format_duration: f.as_ref().and_then(|f| num(&f.duration)),
        chapters,
        format_name: f.as_ref().and_then(|f| f.format_name.clone()),
        format_long_name: f.as_ref().and_then(|f| f.format_long_name.clone()),
        size: f.as_ref().and_then(|f| num(&f.size)).map(|v| v as u64),
        bit_rate: f.as_ref().and_then(|f| num(&f.bit_rate)).map(|v| v as u64),
        title: f.as_ref().and_then(|f| tag(&f.tags, "title")),
        brand: f.as_ref().and_then(|f| tag(&f.tags, "major_brand")),
        compatible_brands: f.as_ref().and_then(|f| tag(&f.tags, "compatible_brands")).map(|t| parse_compatible_brands(&t)).unwrap_or_default(),
        programs,
        format_tags: f.as_ref().map(|f| f.tags.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default(),
    })
}

/// Trim padding spaces and lowercase a brand fourcc: "qt  " → "qt".
pub fn normalize_brand(s: &str) -> String {
    s.trim().trim_matches(' ').to_ascii_lowercase()
}

/// Split a `compatible_brands` tag into fourccs. FFmpeg may emit "isomiso2mp41" or "isom iso2 mp41".
pub fn parse_compatible_brands(s: &str) -> Vec<String> {
    let s = s.trim();
    if s.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<String> = Vec::new();
    let push = |out: &mut Vec<String>, part: &str| {
        let b = normalize_brand(part);
        if !b.is_empty() && !out.iter().any(|x| x == &b) {
            out.push(b);
        }
    };
    if s.contains(char::is_whitespace) || s.contains(',') {
        for part in s.split(|c: char| c.is_whitespace() || c == ',') {
            push(&mut out, part);
        }
    } else if s.is_ascii() && s.len() >= 8 && s.len() % 4 == 0 {
        for chunk in s.as_bytes().chunks(4) {
            push(&mut out, std::str::from_utf8(chunk).unwrap_or(""));
        }
    } else {
        push(&mut out, s);
    }
    out
}

fn is_isobmff(info: &MediaInfo) -> bool {
    let n = info.format_name.as_deref().unwrap_or("").to_ascii_lowercase();
    n.contains("mp4")
        || n.contains("mov")
        || n.contains("3gp")
        || n.contains("3g2")
        || n.contains("m4a")
        || n.contains("m4v")
        || n.contains("ismv")
        || n.contains("mj2")
        || n.contains("ipod")
        || n.contains("psp")
        || info.brand.as_deref().map(normalize_brand).is_some_and(|b| !b.is_empty())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IsoFlavour {
    Mp4,
    QuickTime,
    M4a,
    M4v,
    ThreeGp,
    ThreeG2,
    F4v,
    F4a,
    Family,
}

fn iso_flavour(brand: &str) -> IsoFlavour {
    let b = brand.trim();
    if b == "qt" {
        return IsoFlavour::QuickTime;
    }
    if matches!(b, "m4a" | "m4b" | "m4p") {
        return IsoFlavour::M4a;
    }
    if b == "m4v" {
        return IsoFlavour::M4v;
    }
    if b.starts_with("3gp") || b.starts_with("3ge") || b.starts_with("3gg") {
        return IsoFlavour::ThreeGp;
    }
    if b.starts_with("3g2") {
        return IsoFlavour::ThreeG2;
    }
    if matches!(b, "f4v" | "f4p") {
        return IsoFlavour::F4v;
    }
    if matches!(b, "f4a" | "f4b") {
        return IsoFlavour::F4a;
    }
    if matches!(
        b,
        "isom" | "iso2" | "iso3" | "iso4" | "iso5" | "iso6" | "iso7" | "iso8" | "iso9"
            | "mp41" | "mp42" | "mp71" | "mp21" | "avc1" | "avc3" | "avc4" | "hev1" | "hvc1" | "av01" | "vp09"
            | "dash" | "cmfc" | "cmfs" | "dby1" | "piff" | "msnv" | "isoa"
    ) {
        return IsoFlavour::Mp4;
    }
    IsoFlavour::Family
}

fn isobmff_label(brand: &str) -> String {
    match iso_flavour(brand) {
        IsoFlavour::Mp4 => format!("MP4 (brand {brand})"),
        IsoFlavour::QuickTime => format!("QuickTime MOV (brand {brand})"),
        IsoFlavour::M4a => format!("M4A audio (brand {brand})"),
        IsoFlavour::M4v => format!("M4V (iTunes MP4) (brand {brand})"),
        IsoFlavour::ThreeGp => format!("3GP (brand {brand})"),
        IsoFlavour::ThreeG2 => format!("3GP2 (brand {brand})"),
        IsoFlavour::F4v => format!("F4V (brand {brand})"),
        IsoFlavour::F4a => format!("F4A audio (brand {brand})"),
        IsoFlavour::Family => format!("MP4 family (brand {brand})"),
    }
}

/// Brand-aware short name for plain-English sentences: "MP4", "QuickTime MOV", "M4A audio".
pub fn isobmff_short(info: &MediaInfo) -> Option<String> {
    if !is_isobmff(info) {
        return None;
    }
    let b = info.brand.as_deref().map(normalize_brand).filter(|b| !b.is_empty())?;
    Some(
        match iso_flavour(&b) {
            IsoFlavour::Mp4 => "MP4",
            IsoFlavour::QuickTime => "QuickTime MOV",
            IsoFlavour::M4a => "M4A audio",
            IsoFlavour::M4v => "M4V (iTunes MP4)",
            IsoFlavour::ThreeGp => "3GP",
            IsoFlavour::ThreeG2 => "3GP2",
            IsoFlavour::F4v => "F4V",
            IsoFlavour::F4a => "F4A audio",
            IsoFlavour::Family => "MP4-family",
        }
        .to_string(),
    )
}

/// User-facing container name, using `major_brand` when ffprobe's long name would be "QuickTime / MOV" for every MP4.
pub fn container_label(info: &MediaInfo) -> String {
    if is_isobmff(info) {
        if let Some(b) = info.brand.as_deref().map(normalize_brand).filter(|b| !b.is_empty()) {
            return isobmff_label(&b);
        }
        return info
            .format_long_name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| info.format_name.clone())
            .unwrap_or_else(|| "MP4 / QuickTime".into());
    }
    info.format_long_name
        .clone()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| info.format_name.clone())
        .unwrap_or_else(|| "Video file".into())
}

/// Shorter name for one-line summaries: "Matroska" rather than "Matroska / WebM". ISO-BMFF still uses the brand label.
pub fn container_label_short(info: &MediaInfo) -> String {
    if is_isobmff(info) {
        return container_label(info);
    }
    let name = info.format_name.as_deref().unwrap_or("").to_ascii_lowercase();
    let long = info.format_long_name.as_deref().unwrap_or("");
    if name == "webm" || (name.contains("webm") && !name.contains("matroska")) || long.to_ascii_lowercase().starts_with("webm") {
        "WebM".into()
    } else if name.contains("matroska") {
        "Matroska".into()
    } else if name.contains("mpegts") || name == "ts" {
        "MPEG-TS".into()
    } else if name == "avi" {
        "AVI".into()
    } else if name.contains("ogg") {
        "Ogg".into()
    } else if name.contains("wav") {
        "WAV".into()
    } else if !long.is_empty() {
        long.to_string()
    } else if !name.is_empty() {
        name.to_string()
    } else {
        "Video file".into()
    }
}

/// "isom, iso2, avc1, mp41", when the file lists compatible brands.
pub fn compatible_brands_label(info: &MediaInfo) -> Option<String> {
    if info.compatible_brands.is_empty() {
        None
    } else {
        Some(info.compatible_brands.join(", "))
    }
}

fn flavour_phrase(brand: &str) -> String {
    match iso_flavour(brand) {
        IsoFlavour::Mp4 => "an MP4 file".into(),
        IsoFlavour::QuickTime => "a QuickTime MOV file".into(),
        IsoFlavour::M4a => "an M4A audio file".into(),
        IsoFlavour::M4v => "an M4V (iTunes MP4) file".into(),
        IsoFlavour::ThreeGp => "a 3GP file".into(),
        IsoFlavour::ThreeG2 => "a 3GP2 file".into(),
        IsoFlavour::F4v => "an F4V file".into(),
        IsoFlavour::F4a => "an F4A audio file".into(),
        IsoFlavour::Family => format!("an MP4-family file (brand {brand})"),
    }
}

fn expected_exts(f: IsoFlavour) -> &'static [&'static str] {
    match f {
        IsoFlavour::QuickTime => &["mov", "qt"],
        IsoFlavour::Mp4 => &["mp4", "m4v", "m4a", "m4b", "m4p"],
        IsoFlavour::M4a => &["m4a", "m4b", "m4p"],
        IsoFlavour::M4v => &["m4v", "mp4"],
        IsoFlavour::ThreeGp => &["3gp", "3gpp"],
        IsoFlavour::ThreeG2 => &["3g2", "3gp2"],
        IsoFlavour::F4v => &["f4v", "f4p"],
        IsoFlavour::F4a => &["f4a", "f4b"],
        IsoFlavour::Family => &["mp4", "m4v", "m4a", "m4b", "m4p"],
    }
}

fn remux_to_mp4_helps(f: IsoFlavour) -> bool {
    matches!(f, IsoFlavour::QuickTime | IsoFlavour::ThreeGp | IsoFlavour::ThreeG2 | IsoFlavour::F4v | IsoFlavour::Family)
}

/// When the file name's extension does not match the brand (for example a QuickTime MOV named .mp4).
/// This is information only: it does not block anything.
pub fn container_mismatch_note(path: &Path, info: &MediaInfo) -> Option<String> {
    if !is_isobmff(info) {
        return None;
    }
    let brand = info.brand.as_deref().map(normalize_brand).filter(|b| !b.is_empty())?;
    let ext = crate::util::ext_lower(path);
    if ext.is_empty() {
        return None;
    }
    let flavour = iso_flavour(&brand);
    if expected_exts(flavour).iter().any(|e| *e == ext) {
        return None;
    }
    let mut note = format!("This file is named .{ext} but is really {}.", flavour_phrase(&brand));
    note.push_str(" Some players may not like that.");
    if remux_to_mp4_helps(flavour) {
        note.push_str(" The Remux job with MP4 output rewrites it as a standard MP4 without re-encoding.");
    }
    Some(note)
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

impl MediaInfo {
    /// A container tag by name, ignoring case (so "title" finds Matroska's TITLE). None when missing or empty.
    pub fn format_tag(&self, key: &str) -> Option<&str> {
        self.format_tags.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.as_str()).filter(|v| !v.is_empty())
    }

    pub fn of_type<'a>(&'a self, t: &'a str) -> impl Iterator<Item = &'a StreamInfo> + 'a {
        self.streams.iter().filter(move |s| s.codec_type == t)
    }
    /// First real video stream (cover art is skipped).
    pub fn video(&self) -> Option<&StreamInfo> {
        self.of_type("video").find(|s| !s.attached_pic)
    }
    pub fn has_chapters(&self) -> bool {
        !self.chapters.is_empty()
    }
    pub fn audio_count(&self) -> usize {
        self.of_type("audio").count()
    }
    pub fn has_attachments(&self) -> bool {
        self.of_type("attachment").next().is_some()
    }
    /// Duration: video stream duration, else container duration (rounded to 0.01 s like the script).
    pub fn duration(&self) -> Option<f64> {
        self.video().and_then(|v| v.duration).or(self.format_duration).map(round2).filter(|d| *d > 0.0)
    }
    /// Container duration, falling back to any stream (used for audio-only files).
    pub fn any_duration(&self) -> Option<f64> {
        self.format_duration.or_else(|| self.streams.iter().filter_map(|s| s.duration).fold(None, |a, b| Some(a.map_or(b, |a: f64| a.max(b))))).map(round2).filter(|d| *d > 0.0)
    }
    pub fn subtitle_refs(&self) -> Vec<StreamRef> {
        self.of_type("subtitle").map(|s| StreamRef { index: s.index, codec: s.codec_name.clone() }).collect()
    }
    pub fn subtitle_infos(&self) -> Vec<SubStreamInfo> {
        self.of_type("subtitle")
            .map(|s| SubStreamInfo { index: s.index, codec: s.codec_name.clone(), language: s.language.clone(), title: s.title.clone() })
            .collect()
    }
    pub fn first_audio_sample_rate(&self) -> Option<u32> {
        self.of_type("audio").next().and_then(|a| a.sample_rate)
    }

    /// 0-based index among audio streams of the track FFmpeg picks without `-map`
    /// (the first with default disposition, otherwise the first audio stream).
    pub fn default_audio_index(&self) -> Option<usize> {
        let a: Vec<_> = self.of_type("audio").collect();
        if a.is_empty() {
            None
        } else {
            Some(a.iter().position(|s| s.default).unwrap_or(0))
        }
    }

    /// The Nth audio stream (0-based among audio streams, not the container index).
    pub fn audio_at(&self, audio_index: usize) -> Option<&StreamInfo> {
        self.of_type("audio").nth(audio_index)
    }

    /// Tagged colour range of the first real video stream, when ffprobe reported a known value.
    pub fn video_color_range(&self) -> Option<ColorRange> {
        self.video().and_then(|v| v.color_range.as_deref().and_then(ColorRange::parse))
    }

    /// What the colour range of the first real video stream looks like (tag + pixel format),
    /// for the Source range row (Re-encode and Batch re-encode).
    pub fn video_range_detected(&self) -> crate::cmd::common::DetectedRange {
        match self.video() {
            Some(v) => crate::cmd::common::detect_range(v.color_range.as_deref().and_then(ColorRange::parse), v.pix_fmt.as_deref()),
            None => crate::cmd::common::DetectedRange::Unknown,
        }
    }

    /// Script's Get-VideoInfo validation.
    pub fn video_summary(&self) -> Result<VideoSummary, String> {
        let v = self.video().ok_or("No video stream found")?;
        let duration_s = self.duration().ok_or("Invalid duration: could not determine a positive duration")?;
        let (w, h) = (v.width.unwrap_or(0), v.height.unwrap_or(0));
        if w == 0 || h == 0 {
            return Err(format!("Invalid resolution: width={w}, height={h}"));
        }
        Ok(VideoSummary {
            duration_s,
            width: w,
            height: h,
            audio_count: self.audio_count(),
            field_order: v.field_order.clone(),
            interlaced: is_interlaced(v.field_order.as_deref()) || v.interlaced_by_scan,
            interlaced_by_scan: v.interlaced_by_scan && !is_interlaced(v.field_order.as_deref()),
            sar: v.sar,
            dar: v.dar,
        })
    }
}

/// Arguments for one ffprobe call that returns everything the modes need.
pub fn probe_args(path: &Path) -> Vec<String> {
    let mut a = vec![
        "-v".into(),
        "error".into(),
        "-show_format".into(),
        "-show_streams".into(),
        "-show_chapters".into(),
        "-show_programs".into(),
        "-of".into(),
        "json".into(),
    ];
    // FFmpeg 9.1+ no longer selects the avisynth demuxer from a .avs extension alone.
    if crate::util::ext_lower(path) == "avs" {
        a.push("-f".into());
        a.push("avisynth".into());
    }
    a.push(path.to_string_lossy().into_owned());
    a
}

/// Run ffprobe (no console window) and parse the result, without the frame scan for interlacing.
pub fn probe_basic(ffprobe: &Path, file: &Path) -> Result<MediaInfo, String> {
    let out = super::hidden_command(ffprobe)
        .args(probe_args(file))
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("Could not run ffprobe ({}): {e}", ffprobe.display()))?;
    if !out.status.success() {
        return Err(format!(
            "ffprobe failed for {}: {}",
            file.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    parse_probe_json(&String::from_utf8_lossy(&out.stdout))
}

/// Run ffprobe (no console window) and parse the result, then look for interlacing when ffprobe does not say.
pub fn probe(ffprobe: &Path, file: &Path) -> Result<MediaInfo, String> {
    let mut info = probe_basic(ffprobe, file)?;
    maybe_scan_interlace(ffprobe, file, &mut info);
    Ok(info)
}

/// When ffprobe does not already report interlaced video, run a short `idet` sample.
/// A failed or missing scan leaves the ffprobe result unchanged.
fn maybe_scan_interlace(ffprobe: &Path, file: &Path, info: &mut MediaInfo) {
    let Some(v) = info.streams.iter().find(|s| s.codec_type == "video" && !s.attached_pic) else {
        return;
    };
    if is_interlaced(v.field_order.as_deref()) {
        return;
    }
    let Some(ffmpeg) = super::idet::ffmpeg_sibling(ffprobe) else {
        return;
    };
    let Some(counts) = super::idet::scan_interlace(&ffmpeg, file) else {
        return;
    };
    if counts.is_interlaced() {
        if let Some(v) = info.streams.iter_mut().find(|s| s.codec_type == "video" && !s.attached_pic) {
            v.interlaced_by_scan = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MKV: &str = r#"{
      "programs": [],
      "streams": [
        {"index":0,"codec_name":"h264","codec_type":"video","width":1920,"height":1080,"field_order":"tt","tags":{"DURATION":"00:00:10.000"}},
        {"index":1,"codec_name":"aac","codec_type":"audio","sample_rate":"48000","channels":2,"tags":{"language":"eng"}},
        {"index":2,"codec_name":"opus","codec_type":"audio","sample_rate":"48000","channels":2},
        {"index":3,"codec_name":"subrip","codec_type":"subtitle","tags":{"language":"ger","title":"Forced"}},
        {"index":4,"codec_name":"ttf","codec_type":"attachment"}
      ],
      "format": {"duration":"10.033000"}
    }"#;

    #[test]
    fn parse_mkv() {
        let m = parse_probe_json(MKV).unwrap();
        let s = m.video_summary().unwrap();
        assert_eq!(s.duration_s, 10.03);
        assert_eq!((s.width, s.height, s.audio_count), (1920, 1080, 2));
        assert!(s.interlaced);
        assert!(m.has_attachments());
        assert_eq!(m.first_audio_sample_rate(), Some(48000));
        let subs = m.subtitle_infos();
        assert_eq!(subs[0].index, 3);
        assert_eq!(subs[0].describe(), "Stream 3: codec=subrip, language=ger, title=Forced");
    }

    #[test]
    fn stream_duration_preferred() {
        let j = r#"{"streams":[{"index":0,"codec_type":"video","width":640,"height":480,"duration":"5.004","field_order":"progressive"}],"format":{"duration":"6"}}"#;
        let s = parse_probe_json(j).unwrap().video_summary().unwrap();
        assert_eq!(s.duration_s, 5.0);
        assert!(!s.interlaced);
    }

    #[test]
    fn errors() {
        assert!(parse_probe_json("{}").unwrap().video_summary().is_err());
        let j = r#"{"streams":[{"index":0,"codec_type":"video","width":0,"height":0,"duration":"5"}]}"#;
        assert!(parse_probe_json(j).unwrap().video_summary().is_err());
        assert!(parse_probe_json("not json").is_err());
    }

    #[test]
    fn audio_only_duration() {
        let j = r#"{"streams":[{"index":0,"codec_type":"audio","sample_rate":"44100"}],"format":{"duration":"12.345"}}"#;
        assert_eq!(parse_probe_json(j).unwrap().any_duration(), Some(12.35));
    }

    #[test]
    fn chapters_fps_format() {
        let j = r#"{"streams":[
            {"index":0,"codec_type":"video","codec_name":"h264","profile":"High","width":1280,"height":720,"pix_fmt":"yuv420p","avg_frame_rate":"30000/1001","r_frame_rate":"30000/1001","disposition":{"default":1,"forced":0,"attached_pic":0}},
            {"index":1,"codec_type":"video","codec_name":"mjpeg","width":300,"height":300,"avg_frame_rate":"0/0","disposition":{"attached_pic":1}},
            {"index":2,"codec_type":"audio","codec_name":"aac","channel_layout":"stereo","bit_rate":"192000"}],
          "chapters":[{"start_time":"0.000000","end_time":"2.500000","tags":{"title":"x=y;z#w\\v ü"}},{"start_time":"2.5","end_time":"4"}],
          "format":{"duration":"4.000","format_name":"mov,mp4,m4a,3gp,3g2,mj2","format_long_name":"QuickTime / MOV","size":"12345","bit_rate":"999"}}"#;
        let m = parse_probe_json(j).unwrap();
        assert_eq!(m.chapters.len(), 2);
        assert_eq!(m.chapters[0], ProbeChapter { start: 0.0, end: 2.5, title: "x=y;z#w\\v ü".into() });
        assert_eq!(m.chapters[1].title, "");
        assert!(m.has_chapters());
        let v = m.video().unwrap();
        assert_eq!(v.index, 0, "cover art skipped");
        assert!((v.fps.unwrap() - 29.97).abs() < 0.01);
        assert!(v.default);
        assert_eq!(m.streams[2].bit_rate, Some(192000));
        assert_eq!((m.size, m.bit_rate, m.format_long_name.as_deref()), (Some(12345), Some(999), Some("QuickTime / MOV")));
        assert_eq!(parse_rate("25"), Some(25.0));
        assert_eq!(parse_rate("0/0"), None);
    }

    #[test]
    fn default_audio_index_and_label() {
        let none = r#"{"streams":[
            {"index":0,"codec_type":"video","width":2,"height":2},
            {"index":1,"codec_type":"audio","codec_name":"aac","sample_rate":"48000","channels":2,"tags":{"title":"Game"}},
            {"index":2,"codec_type":"audio","codec_name":"aac","sample_rate":"44100","channels":1,"disposition":{"default":1},"tags":{"title":"Mic"}}
        ]}"#;
        let m = parse_probe_json(none).unwrap();
        assert_eq!(m.default_audio_index(), Some(1));
        assert_eq!(m.audio_at(1).unwrap().sample_rate, Some(44100));
        assert_eq!(m.audio_at(1).unwrap().audio_label(2), "Mic");
        let untitled = StreamInfo { channels: Some(2), sample_rate: Some(48000), ..Default::default() };
        assert_eq!(untitled.audio_label(2), "Track 2 (stereo, 48 kHz)");
        let odd = StreamInfo { channels: Some(6), sample_rate: Some(44100), ..Default::default() };
        assert_eq!(odd.audio_label(3), "Track 3 (6 ch, 44.1 kHz)");
        let first_only = parse_probe_json(MKV).unwrap();
        assert_eq!(first_only.default_audio_index(), Some(0), "no default flag -> first audio");
        assert_eq!(first_only.audio_at(0).unwrap().audio_label(1), "Track 1 (stereo, 48 kHz)");
    }

    #[test]
    fn color_tags_are_parsed_and_unknown_is_untagged() {
        let tv = r#"{"streams":[{"index":0,"codec_type":"video","width":640,"height":360,"duration":"1","color_range":"tv","color_space":"bt709","color_primaries":"bt709","color_transfer":"bt709"}]}"#;
        let m = parse_probe_json(tv).unwrap();
        let v = m.video().unwrap();
        assert_eq!(v.color_range.as_deref(), Some("tv"));
        assert_eq!(v.color_space.as_deref(), Some("bt709"));
        assert_eq!(v.color_primaries.as_deref(), Some("bt709"));
        assert_eq!(v.color_transfer.as_deref(), Some("bt709"));
        assert_eq!(m.video_color_range(), Some(ColorRange::Limited));

        let pc = r#"{"streams":[{"index":0,"codec_type":"video","width":640,"height":360,"duration":"1","color_range":"pc"}]}"#;
        assert_eq!(parse_probe_json(pc).unwrap().video_color_range(), Some(ColorRange::Full));

        let unknown = r#"{"streams":[{"index":0,"codec_type":"video","width":640,"height":360,"duration":"1","color_range":"unknown"}]}"#;
        assert_eq!(parse_probe_json(unknown).unwrap().video_color_range(), None);

        let missing = r#"{"streams":[{"index":0,"codec_type":"video","width":640,"height":360,"duration":"1"}]}"#;
        assert_eq!(parse_probe_json(missing).unwrap().video_color_range(), None);

        let args = probe_args(Path::new("clip.mp4"));
        for flag in ["-show_format", "-show_streams", "-show_chapters", "-show_programs"] {
            assert!(args.iter().any(|a| a == flag), "missing {flag} in {args:?}");
        }
        assert!(!args.windows(2).any(|w| w == ["-f", "avisynth"]), "{args:?}");
        let avs = probe_args(Path::new(r"C:\Temp\ffenc_frameserve_1.avs"));
        assert!(avs.windows(2).any(|w| w == ["-f", "avisynth"]), "{avs:?}");
        assert_eq!(avs.last().map(String::as_str), Some(r"C:\Temp\ffenc_frameserve_1.avs"));
        assert!(probe_args(Path::new("script.AVS")).windows(2).any(|w| w == ["-f", "avisynth"]));
    }
    #[test]
    fn parse_sar_dar_and_scan_flag() {
        let json = r#"{
          "streams": [
            {"index":0,"codec_name":"mpeg2video","codec_type":"video","width":720,"height":480,
             "field_order":"unknown","sample_aspect_ratio":"8:9","display_aspect_ratio":"4:3"}
          ],
          "format": {"duration":"10.0"}
        }"#;
        let mut m = parse_probe_json(json).unwrap();
        let v = m.video().unwrap();
        assert_eq!(v.sar, Some((8, 9)));
        assert_eq!(v.dar, Some((4, 3)));
        assert!(!v.interlaced_by_scan);
        let s = m.video_summary().unwrap();
        assert!(!s.interlaced);
        m.streams[0].interlaced_by_scan = true;
        let s = m.video_summary().unwrap();
        assert!(s.interlaced);
        assert!(s.interlaced_by_scan);
    }

    #[test]
    fn title_bit_depth_programs_and_side_data() {
        let j = r#"{
          "programs":[
            {"program_id":1,"program_num":1,"nb_streams":2,"tags":{"service_name":"News","service_provider":"BBC"}},
            {"program_id":2,"program_num":2,"nb_streams":1,"tags":{"service_name":"Weather"}}
          ],
          "streams":[
            {"index":0,"codec_type":"video","codec_name":"hevc","width":3840,"height":2160,"duration":"1",
             "bits_per_raw_sample":"10","pix_fmt":"yuv420p10le","color_transfer":"smpte2084",
             "side_data_list":[{"side_data_type":"Mastering display metadata"}]},
            {"index":1,"codec_type":"attachment","codec_name":"ttf","tags":{"filename":"Arial.ttf","mimetype":"application/x-truetype-font"}}
          ],
          "format":{"duration":"1","format_name":"mpegts","format_long_name":"MPEG-TS (MPEG-2 Transport Stream)",
                    "tags":{"title":"Evening news"}}
        }"#;
        let m = parse_probe_json(j).unwrap();
        assert_eq!(m.title.as_deref(), Some("Evening news"));
        assert_eq!(m.programs.len(), 2);
        assert_eq!(m.programs[0], ProbeProgram { id: 1, name: Some("News".into()), provider: Some("BBC".into()), nb_streams: 2 });
        assert_eq!(m.programs[1].name.as_deref(), Some("Weather"));
        let v = m.video().unwrap();
        assert_eq!(v.bits_per_raw_sample, Some(10));
        assert_eq!(v.side_data, ["Mastering display metadata"]);
        assert_eq!(v.color_transfer.as_deref(), Some("smpte2084"));
        let att = m.of_type("attachment").next().unwrap();
        assert_eq!(att.filename.as_deref(), Some("Arial.ttf"));
        assert_eq!(att.mimetype.as_deref(), Some("application/x-truetype-font"));
        assert_eq!(parse_probe_json(r#"{"streams":[],"format":{}}"#).unwrap().title, None);
        assert!(parse_probe_json(r#"{"programs":[],"streams":[]}"#).unwrap().programs.is_empty());
    }

    fn iso(brand: &str, compat: &str) -> MediaInfo {
        let tags = if compat.is_empty() {
            format!(r#"{{"major_brand":"{brand}"}}"#)
        } else {
            format!(r#"{{"major_brand":"{brand}","compatible_brands":"{compat}"}}"#)
        };
        parse_probe_json(&format!(
            r#"{{"streams":[{{"index":0,"codec_type":"video","width":2,"height":2}}],"format":{{"format_name":"mov,mp4,m4a,3gp,3g2,mj2","format_long_name":"QuickTime / MOV","tags":{tags}}}}}"#
        ))
        .unwrap()
    }

    #[test]
    fn iso_bmff_container_uses_major_brand() {
        assert_eq!(normalize_brand("qt  "), "qt");
        assert_eq!(normalize_brand(" isom "), "isom");
        assert_eq!(parse_compatible_brands("isomiso2avc1mp41"), ["isom", "iso2", "avc1", "mp41"]);
        assert_eq!(parse_compatible_brands("isom iso2 mp41"), ["isom", "iso2", "mp41"]);
        assert_eq!(parse_compatible_brands("qt  isom"), ["qt", "isom"]);

        assert_eq!(container_label(&iso("isom", "")), "MP4 (brand isom)");
        assert_eq!(container_label(&iso("iso2", "")), "MP4 (brand iso2)");
        assert_eq!(container_label(&iso("iso6", "")), "MP4 (brand iso6)");
        assert_eq!(container_label(&iso("mp41", "")), "MP4 (brand mp41)");
        assert_eq!(container_label(&iso("mp42", "")), "MP4 (brand mp42)");
        assert_eq!(container_label(&iso("avc1", "")), "MP4 (brand avc1)");
        assert_eq!(container_label(&iso("dash", "")), "MP4 (brand dash)");
        assert_eq!(container_label(&iso("qt  ", "")), "QuickTime MOV (brand qt)");
        assert_eq!(container_label(&iso("qt", "qt  ")), "QuickTime MOV (brand qt)");
        assert_eq!(container_label(&iso("M4A ", "")), "M4A audio (brand m4a)");
        assert_eq!(container_label(&iso("M4V", "")), "M4V (iTunes MP4) (brand m4v)");
        assert_eq!(container_label(&iso("3gp4", "")), "3GP (brand 3gp4)");
        assert_eq!(container_label(&iso("3g2a", "")), "3GP2 (brand 3g2a)");
        assert_eq!(container_label(&iso("f4v", "")), "F4V (brand f4v)");
        assert_eq!(container_label(&iso("xyz1", "")), "MP4 family (brand xyz1)");

        let no_brand = parse_probe_json(r#"{"streams":[],"format":{"format_name":"mov,mp4,m4a,3gp,3g2,mj2","format_long_name":"QuickTime / MOV"}}"#).unwrap();
        assert_eq!(container_label(&no_brand), "QuickTime / MOV");
        assert_eq!(container_label_short(&no_brand), "QuickTime / MOV");

        let mkv = parse_probe_json(r#"{"streams":[],"format":{"format_name":"matroska,webm","format_long_name":"Matroska / WebM"}}"#).unwrap();
        assert_eq!(container_label(&mkv), "Matroska / WebM");
        assert_eq!(container_label_short(&mkv), "Matroska");

        let with = iso("isom", "isomiso2avc1mp41");
        assert_eq!(compatible_brands_label(&with).as_deref(), Some("isom, iso2, avc1, mp41"));
        assert_eq!(container_label_short(&with), "MP4 (brand isom)");
    }

    #[test]
    fn extension_mismatch_note_is_plain_and_does_not_block() {
        let qt = iso("qt  ", "qt  ");
        let note = container_mismatch_note(Path::new("clip.mp4"), &qt).unwrap();
        assert_eq!(
            note,
            "This file is named .mp4 but is really a QuickTime MOV file. Some players may not like that. The Remux job with MP4 output rewrites it as a standard MP4 without re-encoding."
        );
        assert!(container_mismatch_note(Path::new("clip.mov"), &qt).is_none());
        assert!(container_mismatch_note(Path::new("clip.qt"), &qt).is_none());

        let mp4 = iso("mp42", "isomiso2mp42");
        assert!(container_mismatch_note(Path::new("a.mp4"), &mp4).is_none());
        assert!(container_mismatch_note(Path::new("a.m4v"), &mp4).is_none());
        let mov_name = container_mismatch_note(Path::new("a.mov"), &mp4).unwrap();
        assert_eq!(mov_name, "This file is named .mov but is really an MP4 file. Some players may not like that.");
        assert!(!mov_name.contains("Remux"), "{mov_name}");

        let three = iso("3gp4", "");
        let n = container_mismatch_note(Path::new("clip.mp4"), &three).unwrap();
        assert!(n.starts_with("This file is named .mp4 but is really a 3GP file."), "{n}");
        assert!(n.contains("The Remux job with MP4 output"), "{n}");

        let mkv = parse_probe_json(r#"{"streams":[],"format":{"format_name":"matroska,webm"}}"#).unwrap();
        assert!(container_mismatch_note(Path::new("a.mp4"), &mkv).is_none());
        assert!(container_mismatch_note(Path::new("a.mp4"), &iso("isom", "")).is_none());
    }

}

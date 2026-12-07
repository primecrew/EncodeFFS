//! File › Analyze / check video (the integrity check): a read-only, full decode of every stream.
//!
//! The check runs `ffmpeg … -map 0:N … -f null -`, which decodes the streams and throws the
//! result away. There is no output file, so nothing is ever written, renamed or modified.
//! This module has the command lines, the parsing and grouping of FFmpeg's messages, the
//! verdict, and the worker that runs the process. The window is in `ui/integrity.rs`.
//!
//! What it can say: the file reads and decodes cleanly (or where it does not). What it cannot
//! say: whether a particular player, TV or app will play it.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::ffmpeg::probe::{MediaInfo, StreamInfo};

/// How many raw FFmpeg lines are kept for "Show FFmpeg's raw messages" (the rest are only counted).
pub const MAX_RAW_LINES: usize = 2000;
/// How many distinct places (seconds) are remembered per group.
const MAX_SPOTS: usize = 6;
/// The file may be this much shorter than it says before it counts as "ends early".
const SHORT_MIN_SECS: f64 = 3.0;
const SHORT_FRACTION: f64 = 0.03;

// ------------------------------------------------------------------ command lines

fn is_avs(path: &Path) -> bool {
    crate::util::ext_lower(path) == "avs"
}

fn base_args(file: &Path) -> Vec<String> {
    let mut a: Vec<String> = ["-hide_banner", "-nostdin", "-nostats", "-loglevel", "repeat+level+warning", "-progress", "pipe:1"].iter().map(|s| s.to_string()).collect();
    // FFmpeg 9.1+ no longer picks the avisynth reader from the .avs extension alone.
    if is_avs(file) {
        a.push("-f".into());
        a.push("avisynth".into());
    }
    a.push("-i".into());
    a.push(file.to_string_lossy().into_owned());
    a
}

fn tail_args(a: &mut Vec<String>) {
    // `-f null -` decodes and discards: no output file of any kind.
    a.push("-f".into());
    a.push("null".into());
    a.push("-".into());
}

/// Streams the video-and-audio pass reads (everything that ffprobe says is video or audio).
pub fn main_streams(info: &MediaInfo, skip: &[u32]) -> Vec<u32> {
    info.streams.iter().filter(|s| matches!(s.codec_type.as_str(), "video" | "audio") && !skip.contains(&s.index)).map(|s| s.index).collect()
}

/// Streams the subtitle pass reads.
pub fn subtitle_streams(info: &MediaInfo, skip: &[u32]) -> Vec<u32> {
    info.streams.iter().filter(|s| s.codec_type == "subtitle" && !skip.contains(&s.index)).map(|s| s.index).collect()
}

/// Video and audio: decode every frame and sample. `None` when the file has neither.
pub fn main_args(file: &Path, info: &MediaInfo, skip: &[u32]) -> Option<Vec<String>> {
    let idx = main_streams(info, skip);
    if idx.is_empty() {
        return None;
    }
    let mut a = base_args(file);
    for i in idx {
        a.push("-map".into());
        a.push(format!("0:{i}"));
    }
    tail_args(&mut a);
    Some(a)
}

/// Text subtitle formats FFmpeg can decode and convert to text (a real decode).
pub fn is_text_subtitle(codec: &str) -> bool {
    matches!(codec, "subrip" | "srt" | "ass" | "ssa" | "mov_text" | "webvtt" | "text" | "subviewer" | "subviewer1" | "microdvd" | "mpl2" | "jacosub" | "realtext" | "sami" | "stl" | "vplayer" | "pjs" | "ttml")
}

/// Subtitles go in their own pass: the progress clock FFmpeg reports is the *slowest* stream, and
/// subtitle streams only have a few entries, so mixed in they would freeze the progress bar.
/// Text subtitles are decoded; picture subtitles (PGS, DVD, DVB) are read but not decoded.
pub fn subtitle_args(file: &Path, info: &MediaInfo, skip: &[u32]) -> Option<Vec<String>> {
    let idx = subtitle_streams(info, skip);
    if idx.is_empty() {
        return None;
    }
    let mut a = base_args(file);
    for i in &idx {
        a.push("-map".into());
        a.push(format!("0:{i}"));
    }
    for (n, i) in idx.iter().enumerate() {
        let codec = info.streams.iter().find(|s| s.index == *i).map(|s| s.codec_name.as_str()).unwrap_or("");
        a.push(format!("-c:s:{n}"));
        a.push(if is_text_subtitle(codec) { "srt" } else { "copy" }.into());
    }
    tail_args(&mut a);
    Some(a)
}

// ------------------------------------------------------------------ what is in the file (plain info)

fn subtitle_kind(codec: &str) -> &'static str {
    match codec {
        "subrip" | "srt" => "SubRip text (SRT)",
        "ass" => "ASS styled text",
        "ssa" => "SSA styled text",
        "mov_text" => "MP4 text (mov_text)",
        "webvtt" => "WebVTT text",
        "text" => "plain text",
        "hdmv_pgs_subtitle" => "picture subtitles (PGS, Blu-ray)",
        "dvd_subtitle" => "picture subtitles (VobSub, DVD)",
        "dvb_subtitle" => "picture subtitles (DVB)",
        "xsub" => "picture subtitles (XSUB)",
        "eia_608" | "cc_dec" => "closed captions",
        _ => "",
    }
}

pub(crate) fn rate_text(f: f64) -> String {
    let r = (f * 1000.0).round() / 1000.0;
    if (r - r.round()).abs() < 1e-9 {
        format!("{}", r.round() as i64)
    } else {
        format!("{r}")
    }
}

fn lang(s: &StreamInfo) -> String {
    match s.language.as_deref().filter(|l| !l.is_empty() && *l != "und") {
        Some(l) => format!(", language {l}"),
        None => String::new(),
    }
}

/// One plain line per stream: codec, resolution, language, subtitle format. Information only.
pub fn stream_lines(info: &MediaInfo) -> Vec<String> {
    let (mut v, mut a, mut s) = (0, 0, 0);
    let mut out = Vec::new();
    for st in &info.streams {
        match st.codec_type.as_str() {
            "video" if st.attached_pic => {
                let size = match (st.width, st.height) {
                    (Some(w), Some(h)) => format!(", {w} x {h}"),
                    _ => String::new(),
                };
                out.push(format!("Cover picture: {}{size}", st.codec_name));
            }
            "video" => {
                v += 1;
                let mut l = format!("Video {v}: {}", st.codec_name);
                if let Some(p) = st.profile.as_deref().filter(|p| !p.is_empty()) {
                    l.push_str(&format!(" ({p})"));
                }
                if let (Some(w), Some(h)) = (st.width, st.height) {
                    l.push_str(&format!(", {w} x {h}"));
                }
                if let Some(f) = st.fps.filter(|f| *f > 0.0) {
                    l.push_str(&format!(", {} fps", rate_text(f)));
                }
                l.push_str(&lang(st));
                out.push(l);
            }
            "audio" => {
                a += 1;
                let mut l = format!("Audio {a}: {}", st.codec_name);
                if let Some(c) = st.channel_layout.as_deref().filter(|c| !c.is_empty()) {
                    l.push_str(&format!(", {c}"));
                } else if let Some(c) = st.channels {
                    l.push_str(&format!(", {c} ch"));
                }
                if let Some(r) = st.sample_rate {
                    l.push_str(&format!(", {} kHz", r as f64 / 1000.0));
                }
                l.push_str(&lang(st));
                out.push(l);
            }
            "subtitle" => {
                s += 1;
                let mut l = format!("Subtitle {s}: {}", st.codec_name);
                let k = subtitle_kind(&st.codec_name);
                if !k.is_empty() {
                    l.push_str(&format!(" – {k}"));
                }
                l.push_str(&lang(st));
                out.push(l);
            }
            "attachment" => out.push(format!("Attachment: {}", if st.codec_name.is_empty() { "file" } else { &st.codec_name })),
            "data" => out.push(format!("Data stream: {}", if st.codec_name.is_empty() { "unknown" } else { &st.codec_name })),
            _ => {}
        }
    }
    out
}

/// "video stream 1 (h264)", "audio stream 2 (ac3)": a stream's name in plain words.
pub fn stream_name(info: &MediaInfo, index: u32) -> String {
    let Some(st) = info.streams.iter().find(|s| s.index == index) else {
        return format!("stream {index}");
    };
    let kind = match st.codec_type.as_str() {
        "video" if st.attached_pic => "cover picture",
        "video" => "video stream",
        "audio" => "audio stream",
        "subtitle" => "subtitle stream",
        "attachment" => "attachment",
        _ => "data stream",
    };
    let nth = info.streams.iter().filter(|s| s.codec_type == st.codec_type && s.attached_pic == st.attached_pic).position(|s| s.index == index).map(|n| n + 1).unwrap_or(1);
    if st.codec_name.is_empty() {
        format!("{kind} {nth}")
    } else {
        format!("{kind} {nth} ({})", st.codec_name)
    }
}

// ------------------------------------------------------------------ detailed file report (plain words)

/// A heading and its lines, for the window and for "Copy video information".
#[derive(Debug, Clone, PartialEq)]
pub struct InfoSection {
    pub title: String,
    pub lines: Vec<String>,
    /// When true the UI starts with the list folded (many chapters).
    pub fold: bool,
}

/// The detailed file report shown under "Show video information".
#[derive(Debug, Clone, PartialEq, Default)]
pub struct InfoReport {
    pub summary: String,
    pub general: Vec<(String, String)>,
    pub sections: Vec<InfoSection>,
    /// Present for ordinary video files (MP4, MKV and the like) or when the file has programs.
    pub angles: Option<String>,
    /// Extension vs brand (for example a QuickTime MOV named .mp4). Information only; does not block.
    pub notes: Vec<String>,
}

impl InfoReport {
    pub fn from_info(info: &MediaInfo) -> Self {
        Self::from_info_path(info, None)
    }

    pub fn from_info_path(info: &MediaInfo, path: Option<&Path>) -> Self {
        let mut r = InfoReport { summary: info_summary(info), general: info_general(info), sections: Vec::new(), angles: angles_line(info), notes: Vec::new() };
        if let Some(p) = path {
            if let Some(n) = crate::ffmpeg::probe::container_mismatch_note(p, info) {
                r.notes.push(n);
            }
        }
        r.sections.extend(video_sections(info));
        r.sections.push(list_section("Audio tracks", audio_lines(info)));
        r.sections.push(list_section("Subtitle tracks", subtitle_info_lines(info)));
        let ch = chapter_lines(info);
        r.sections.push(InfoSection { title: format!("Chapters ({})", info.chapters.len()), lines: ch.clone(), fold: ch.len() > 8 });
        let att = attachment_lines(info);
        if !att.is_empty() {
            r.sections.push(InfoSection { title: format!("Attachments ({})", att.len()), lines: att, fold: false });
        }
        let data = data_lines(info);
        if !data.is_empty() {
            r.sections.push(InfoSection { title: format!("Data streams ({})", data.len()), lines: data, fold: false });
        }
        r
    }

    /// The whole report as plain text, for the copy button.
    pub fn text(&self) -> String {
        let mut o = String::new();
        o.push_str(&self.summary);
        o.push('\n');
        if !self.general.is_empty() {
            o.push('\n');
            for (k, v) in &self.general {
                o.push_str(&format!("{k}: {v}\n"));
            }
        }
        if !self.notes.is_empty() {
            o.push('\n');
            for n in &self.notes {
                o.push_str(n);
                o.push('\n');
            }
        }
        for s in &self.sections {
            o.push('\n');
            o.push_str(&s.title);
            o.push('\n');
            if s.lines.is_empty() {
                o.push_str("  none\n");
            } else {
                for l in &s.lines {
                    o.push_str("  ");
                    o.push_str(l);
                    o.push('\n');
                }
            }
        }
        if let Some(a) = &self.angles {
            o.push('\n');
            o.push_str(a);
            o.push('\n');
        }
        o
    }
}

/// One-line summary, for example "Matroska, 1:00, 1 video, 2 audio, 2 subtitle tracks".
pub fn info_summary(info: &MediaInfo) -> String {
    let mut parts = vec![container_short(info)];
    if let Some(d) = info.any_duration() {
        parts.push(fmt_clock(d));
    }
    let v = info.of_type("video").filter(|s| !s.attached_pic).count();
    let a = info.audio_count();
    let s = info.of_type("subtitle").count();
    let mut items: Vec<(usize, &'static str)> = Vec::new();
    if v > 0 {
        items.push((v, "video"));
    }
    if a > 0 {
        items.push((a, "audio"));
    }
    if s > 0 {
        items.push((s, "subtitle"));
    }
    if items.is_empty() {
        if info.of_type("video").any(|s| s.attached_pic) {
            parts.push("cover picture only".into());
        } else if !info.streams.is_empty() {
            parts.push("no video, audio or subtitle tracks".into());
        } else {
            parts.push("no streams found".into());
        }
    } else {
        let mut bits = Vec::new();
        for (i, (n, kind)) in items.iter().enumerate() {
            let last = i + 1 == items.len();
            let word = if last { if *n == 1 { "track" } else { "tracks" } } else { "" };
            if word.is_empty() {
                bits.push(format!("{n} {kind}"));
            } else {
                bits.push(format!("{n} {kind} {word}"));
            }
        }
        parts.push(bits.join(", "));
    }
    parts.join(", ")
}

fn container_short(info: &MediaInfo) -> String {
    crate::ffmpeg::probe::container_label_short(info)
}

pub(crate) fn info_general(info: &MediaInfo) -> Vec<(String, String)> {
    let mut g = Vec::new();
    let container = crate::ffmpeg::probe::container_label(info);
    if !container.is_empty() {
        g.push(("Container".into(), container));
    }
    if let Some(b) = crate::ffmpeg::probe::compatible_brands_label(info) {
        g.push(("Compatible brands".into(), b));
    }
    if let Some(d) = info.any_duration() {
        g.push(("Length".into(), fmt_clock(d)));
    }
    if let Some(b) = info.size {
        g.push(("Size".into(), fmt_bytes(b)));
    }
    if let Some(b) = info.bit_rate.filter(|b| *b > 0) {
        g.push(("Overall bitrate".into(), fmt_bitrate(b)));
    }
    if let Some(t) = info.title.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        g.push(("Title".into(), t.to_string()));
    }
    g
}

fn list_section(kind: &str, lines: Vec<String>) -> InfoSection {
    InfoSection { title: format!("{kind} ({})", lines.len()), lines, fold: false }
}

fn video_sections(info: &MediaInfo) -> Vec<InfoSection> {
    let tracks: Vec<_> = info.of_type("video").filter(|s| !s.attached_pic).collect();
    let covers: Vec<_> = info.of_type("video").filter(|s| s.attached_pic).collect();
    let mut out = Vec::new();
    let mut lines = Vec::new();
    for (n, s) in tracks.iter().enumerate() {
        lines.extend(video_lines(n + 1, s));
    }
    out.push(InfoSection { title: format!("Video tracks ({})", tracks.len()), lines, fold: false });
    if !covers.is_empty() {
        let mut lines = Vec::new();
        for (n, s) in covers.iter().enumerate() {
            let mut l = format!("Cover picture {}: {}", n + 1, codec_label(&s.codec_name, None));
            if let (Some(w), Some(h)) = (s.width, s.height) {
                l.push_str(&format!(", {w} × {h}"));
            }
            lines.push(l);
        }
        out.push(InfoSection { title: format!("Cover pictures ({})", covers.len()), lines, fold: false });
    }
    out
}

fn video_lines(n: usize, s: &StreamInfo) -> Vec<String> {
    let mut head = format!("Video {n}: {}", codec_label(&s.codec_name, s.profile.as_deref()));
    if let (Some(w), Some(h)) = (s.width, s.height) {
        head.push_str(&format!(", {w} × {h}"));
    }
    if let Some(f) = s.fps.filter(|f| *f > 0.0) {
        head.push_str(&format!(", {} fps", rate_text(f)));
    }
    if let Some(depth) = bit_depth(s) {
        if let Some(p) = s.pix_fmt.as_deref().filter(|p| !p.is_empty()) {
            head.push_str(&format!(", {depth}-bit {p}"));
        } else {
            head.push_str(&format!(", {depth}-bit"));
        }
    } else if let Some(p) = s.pix_fmt.as_deref().filter(|p| !p.is_empty()) {
        head.push_str(&format!(", {p}"));
    }
    if let Some(b) = s.bit_rate.filter(|b| *b > 0) {
        head.push_str(&format!(", {}", fmt_bitrate(b)));
    }
    let flags = flag_text(s);
    if !flags.is_empty() {
        head.push_str(", ");
        head.push_str(&flags);
    }
    let mut lines = vec![head];
    if let Some(t) = s.title.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        lines.push(format!("Title: {t}"));
    }
    if let Some(c) = colour_text(s) {
        lines.push(c);
    }
    lines
}

fn audio_lines(info: &MediaInfo) -> Vec<String> {
    info.of_type("audio")
        .enumerate()
        .map(|(n, s)| {
            let mut parts: Vec<String> = Vec::new();
            if let Some(t) = s.title.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
                parts.push(t.to_string());
            }
            if let Some(l) = language_name(s.language.as_deref()) {
                parts.push(l);
            }
            parts.push(codec_label(&s.codec_name, s.profile.as_deref()));
            if let Some(c) = channel_text(s) {
                parts.push(c);
            }
            if let Some(r) = s.sample_rate.filter(|r| *r > 0) {
                parts.push(sample_rate_text(r));
            }
            if let Some(b) = s.bit_rate.filter(|b| *b > 0) {
                parts.push(fmt_bitrate(b));
            }
            let flags = flag_text(s);
            if !flags.is_empty() {
                parts.push(flags);
            }
            format!("Audio {}: {}", n + 1, parts.join(", "))
        })
        .collect()
}

fn subtitle_info_lines(info: &MediaInfo) -> Vec<String> {
    info.of_type("subtitle")
        .enumerate()
        .map(|(n, s)| {
            let mut parts: Vec<String> = Vec::new();
            if let Some(t) = s.title.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
                parts.push(t.to_string());
            }
            if let Some(l) = language_name(s.language.as_deref()) {
                parts.push(l);
            }
            parts.push(subtitle_format(&s.codec_name));
            let flags = flag_text(s);
            if !flags.is_empty() {
                parts.push(flags);
            }
            format!("Subtitle {}: {}", n + 1, parts.join(", "))
        })
        .collect()
}

pub(crate) fn chapter_lines(info: &MediaInfo) -> Vec<String> {
    info.chapters
        .iter()
        .enumerate()
        .map(|(n, c)| {
            let title = if c.title.trim().is_empty() { format!("Chapter {}", n + 1) } else { c.title.replace('\n', " ") };
            format!("{}  {title}", fmt_clock(c.start))
        })
        .collect()
}

pub(crate) fn attachment_lines(info: &MediaInfo) -> Vec<String> {
    info.of_type("attachment")
        .enumerate()
        .map(|(n, s)| {
            let name = s.filename.as_deref().map(str::trim).filter(|n| !n.is_empty());
            let kind = if s.codec_name.eq_ignore_ascii_case("ttf") || s.mimetype.as_deref().unwrap_or("").contains("font") || s.mimetype.as_deref().unwrap_or("").contains("truetype") || s.mimetype.as_deref().unwrap_or("").contains("opentype") || s.mimetype.as_deref().unwrap_or("").contains("woff") {
                "font"
            } else if s.codec_name.is_empty() {
                "file"
            } else {
                s.codec_name.as_str()
            };
            match name {
                Some(nme) => format!("Attachment {}: {nme} ({kind})", n + 1),
                None => format!("Attachment {}: {kind}", n + 1),
            }
        })
        .collect()
}

pub(crate) fn data_lines(info: &MediaInfo) -> Vec<String> {
    info.of_type("data")
        .enumerate()
        .map(|(n, s)| {
            let c = if s.codec_name.is_empty() { "unknown" } else { s.codec_name.as_str() };
            format!("Data {}: {c}", n + 1)
        })
        .collect()
}

/// DVD-style angles are not a feature of MP4 or Matroska. MPEG-TS programs are listed when present.
pub(crate) fn angles_line(info: &MediaInfo) -> Option<String> {
    if !info.programs.is_empty() {
        let mut bits = Vec::new();
        for p in &info.programs {
            let mut l = format!("program {}", p.id);
            if let Some(n) = p.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
                l = format!("{n} (program {})", p.id);
            }
            if let Some(pr) = p.provider.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
                l.push_str(&format!(", {pr}"));
            }
            if p.nb_streams > 0 {
                l.push_str(&format!(", {} stream{}", p.nb_streams, if p.nb_streams == 1 { "" } else { "s" }));
            }
            bits.push(l);
        }
        let n = info.programs.len();
        return Some(format!("Programs ({n}): {}", bits.join("; ")));
    }
    let name = info.format_name.as_deref().unwrap_or("").to_ascii_lowercase();
    if name.contains("mpegts") || name == "ts" || name.contains("mpeg") || name == "vob" || name.contains("dvd") {
        return Some("Programs: none found in this file.".into());
    }
    if name.contains("matroska") || name.contains("webm") || name.contains("mp4") || name.contains("mov") || name.contains("3gp") || name == "avi" || name.contains("ismv") || name.is_empty() {
        return Some("Angles: not used in this kind of file".into());
    }
    None
}

pub(crate) fn codec_label(name: &str, profile: Option<&str>) -> String {
    let n = match name {
        "h264" => "H.264",
        "hevc" | "h265" => "H.265 (HEVC)",
        "av1" => "AV1",
        "mpeg2video" => "MPEG-2",
        "mpeg4" => "MPEG-4",
        "vp9" => "VP9",
        "vp8" => "VP8",
        "prores" => "ProRes",
        "ffv1" => "FFV1",
        "aac" => "AAC",
        "ac3" => "AC-3",
        "eac3" => "E-AC-3",
        "truehd" => "TrueHD",
        "dts" => "DTS",
        "dca" => "DTS",
        "flac" => "FLAC",
        "alac" => "ALAC",
        "mp3" => "MP3",
        "opus" => "Opus",
        "vorbis" => "Vorbis",
        "pcm_s16le" | "pcm_s24le" | "pcm_s32le" | "pcm_s16be" => "PCM",
        "" => "unknown",
        other => other,
    };
    match profile.map(str::trim).filter(|p| !p.is_empty() && !p.eq_ignore_ascii_case("unknown")) {
        Some(p) => format!("{n} ({p})"),
        None => n.to_string(),
    }
}

pub(crate) fn bit_depth(s: &StreamInfo) -> Option<u32> {
    if let Some(b) = s.bits_per_raw_sample.filter(|b| *b > 0) {
        return Some(b);
    }
    let p = s.pix_fmt.as_deref()?.to_ascii_lowercase();
    for (pat, n) in [("p16", 16), ("16le", 16), ("16be", 16), ("p14", 14), ("p12", 12), ("12le", 12), ("p10", 10), ("10le", 10), ("10be", 10), ("p9", 9), ("9le", 9)] {
        if p.contains(pat) {
            return Some(n);
        }
    }
    if p.contains("yuv") || p.contains("nv12") || p.contains("nv21") || p.contains("rgb") || p.contains("bgr") || p.contains("gbr") {
        return Some(8);
    }
    None
}

pub(crate) fn colour_text(s: &StreamInfo) -> Option<String> {
    let mut parts = Vec::new();
    match s.color_range.as_deref().map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("tv") | Some("limited") => parts.push("limited (TV)".into()),
        Some("pc") | Some("full") => parts.push("full (PC)".into()),
        Some("unknown") | Some("unspecified") | Some("") | None => {}
        Some(o) => parts.push(format!("range {o}")),
    }
    if let Some(p) = named_colour(s.color_primaries.as_deref(), false) {
        parts.push(format!("primaries {p}"));
    }
    if let Some(t) = named_colour(s.color_transfer.as_deref(), true) {
        parts.push(format!("transfer {t}"));
    } else if let Some(c) = named_colour(s.color_space.as_deref(), false) {
        // matrix only, when transfer was not reported
        parts.push(format!("matrix {c}"));
    }
    if let Some(h) = hdr_flag(s) {
        parts.push(format!("flagged as {h}"));
    }
    if parts.is_empty() {
        None
    } else {
        Some(format!("Colour: {}", parts.join(", ")))
    }
}

pub(crate) fn named_colour(v: Option<&str>, _transfer: bool) -> Option<String> {
    let v = v?.trim();
    if v.is_empty() || v.eq_ignore_ascii_case("unknown") || v.eq_ignore_ascii_case("unspecified") || v.eq_ignore_ascii_case("reserved") {
        return None;
    }
    let k = v.to_ascii_lowercase().replace('_', "-").replace('.', "");
    let name = match k.as_str() {
        "bt709" | "bt-709" => "BT.709",
        "bt2020" | "bt-2020" | "bt2020-10" | "bt2020-12" | "bt2020-10bit" | "bt2020-12bit" => "BT.2020",
        "bt601" | "bt-601" | "smpte170m" | "bt470bg" | "bt470m" => "BT.601",
        "smpte240m" => "SMPTE 240M",
        "smpte428" => "SMPTE 428",
        "smpte431" | "smpte432" | "display-p3" => "Display P3",
        "smpte2084" | "smpte-st-2084" | "pq" => "PQ (HDR10)",
        "arib-std-b67" | "hlg" => "HLG",
        "iec61966-2-1" => "sRGB",
        "gamma22" => "gamma 2.2",
        "gamma28" => "gamma 2.8",
        "linear" => "linear",
        "log" | "log-sqrt" => "log",
        _ => v,
    };
    Some(name.to_string())
}

pub(crate) fn hdr_flag(s: &StreamInfo) -> Option<&'static str> {
    let sides = s.side_data.join(" ").to_ascii_lowercase();
    let trc = s.color_transfer.as_deref().unwrap_or("").to_ascii_lowercase().replace('_', "-");
    if sides.contains("dolby vision") {
        return Some("Dolby Vision");
    }
    if sides.contains("hdr10+") || sides.contains("smpte2094") || sides.contains("smpte 2094") {
        return Some("HDR10+");
    }
    if trc.contains("arib-std-b67") || trc.contains("hlg") {
        return Some("HLG");
    }
    if trc.contains("smpte2084") || trc.contains("smpte-st-2084") || sides.contains("mastering display") || sides.contains("content light level") {
        return Some("HDR10");
    }
    None
}

pub(crate) fn channel_text(s: &StreamInfo) -> Option<String> {
    if let Some(c) = s.channel_layout.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
        let plain = match c {
            "mono" => "mono",
            "stereo" => "stereo",
            "5.1" | "5.1(side)" | "5.1(back)" => "5.1",
            "7.1" | "7.1(wide)" | "7.1(wide-side)" => "7.1",
            "quad" => "quad",
            "3.0" | "3.0(back)" => "3.0",
            other => other,
        };
        return Some(plain.to_string());
    }
    match s.channels {
        Some(1) => Some("mono".into()),
        Some(2) => Some("stereo".into()),
        Some(n) => Some(format!("{n} channels")),
        None => None,
    }
}

pub(crate) fn sample_rate_text(r: u32) -> String {
    if r % 1000 == 0 {
        format!("{} kHz", r / 1000)
    } else if r % 100 == 0 {
        format!("{:.1} kHz", r as f64 / 1000.0)
    } else {
        format!("{:.2} kHz", r as f64 / 1000.0)
    }
}

pub(crate) fn fmt_bytes(b: u64) -> String {
    let b = b as f64;
    if b >= 1024.0 * 1024.0 * 1024.0 {
        format!("{:.2} GiB", b / 1024.0 / 1024.0 / 1024.0)
    } else if b >= 1024.0 * 1024.0 {
        format!("{:.1} MiB", b / 1024.0 / 1024.0)
    } else if b >= 1024.0 {
        format!("{:.0} KiB", b / 1024.0)
    } else {
        format!("{b} B")
    }
}

pub(crate) fn fmt_bitrate(bps: u64) -> String {
    if bps >= 1_000_000 {
        format!("{:.1} Mb/s", bps as f64 / 1e6)
    } else {
        format!("{} kb/s", (bps as f64 / 1e3).round())
    }
}

pub(crate) fn flag_text(s: &StreamInfo) -> String {
    let mut f = Vec::new();
    if s.default {
        f.push("default");
    }
    if s.forced {
        f.push("forced");
    }
    f.join(", ")
}

pub(crate) fn language_name(code: Option<&str>) -> Option<String> {
    let c = code?.trim();
    if c.is_empty() || c.eq_ignore_ascii_case("und") {
        return None;
    }
    let k = c.to_ascii_lowercase();
    let name = match k.as_str() {
        "eng" | "en" => "English",
        "spa" | "es" | "esp" => "Spanish",
        "fra" | "fre" | "fr" => "French",
        "deu" | "ger" | "de" => "German",
        "ita" | "it" => "Italian",
        "por" | "pt" => "Portuguese",
        "rus" | "ru" => "Russian",
        "jpn" | "ja" => "Japanese",
        "kor" | "ko" => "Korean",
        "zho" | "chi" | "zh" | "cmn" => "Chinese",
        "nld" | "dut" | "nl" => "Dutch",
        "pol" | "pl" => "Polish",
        "swe" | "sv" => "Swedish",
        "nor" | "nob" | "nno" | "no" => "Norwegian",
        "dan" | "da" => "Danish",
        "fin" | "fi" => "Finnish",
        "hun" | "hu" => "Hungarian",
        "ces" | "cze" | "cs" => "Czech",
        "ell" | "gre" | "el" => "Greek",
        "tur" | "tr" => "Turkish",
        "ara" | "ar" => "Arabic",
        "heb" | "he" => "Hebrew",
        "hin" | "hi" => "Hindi",
        "tha" | "th" => "Thai",
        "vie" | "vi" => "Vietnamese",
        "ind" | "id" => "Indonesian",
        "msa" | "may" | "ms" => "Malay",
        "ron" | "rum" | "ro" => "Romanian",
        "ukr" | "uk" => "Ukrainian",
        "bul" | "bg" => "Bulgarian",
        "hrv" | "hr" => "Croatian",
        "srp" | "sr" => "Serbian",
        "slk" | "slo" | "sk" => "Slovak",
        "slv" | "sl" => "Slovenian",
        "cat" | "ca" => "Catalan",
        "isl" | "ice" | "is" => "Icelandic",
        "est" | "et" => "Estonian",
        "lav" | "lv" => "Latvian",
        "lit" | "lt" => "Lithuanian",
        "fil" | "tgl" | "tl" => "Filipino",
        _ => return Some(c.to_string()),
    };
    Some(name.to_string())
}

/// Subtitle format in plain words: "text SRT", "styled ASS", "picture PGS", "VobSub".
pub fn subtitle_format(codec: &str) -> String {
    match codec {
        "subrip" | "srt" => "text SRT".into(),
        "ass" => "styled ASS".into(),
        "ssa" => "styled SSA".into(),
        "mov_text" => "text (MP4)".into(),
        "webvtt" => "text WebVTT".into(),
        "text" => "plain text".into(),
        "hdmv_pgs_subtitle" => "picture PGS".into(),
        "dvd_subtitle" => "VobSub".into(),
        "dvb_subtitle" => "picture DVB".into(),
        "xsub" => "picture XSUB".into(),
        "eia_608" | "cc_dec" => "closed captions".into(),
        "" => "unknown".into(),
        other => other.to_string(),
    }
}

/// "1:23" or "1:02:03" (position in the video).
pub fn fmt_clock(secs: f64) -> String {
    let t = secs.max(0.0).round() as u64;
    let (h, m, s) = (t / 3600, t / 60 % 60, t % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// "about 3 min left", "less than a minute left".
pub fn fmt_remaining(secs: f64) -> String {
    let s = secs.max(0.0);
    if s < 45.0 {
        "less than a minute left".into()
    } else if s < 3600.0 {
        format!("about {} min left", (s / 60.0).round().max(1.0) as u64)
    } else {
        let m = (s / 60.0).round() as u64;
        format!("about {} h {:02} min left", m / 60, m % 60)
    }
}

// ------------------------------------------------------------------ FFmpeg's messages

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Warning,
    Error,
}

/// One tagged line from `-loglevel level+warning`, split into context, level and text.
#[derive(Debug, Clone, PartialEq)]
pub struct LogLine {
    pub level: Level,
    /// The bracketed parts before the level, e.g. `mov,mp4,m4a,3gp,3g2,mj2 @ 0x55…`.
    pub context: Vec<String>,
    pub text: String,
}

/// `[mov,mp4 @ 0x5…] [error] stream 1, offset 0x104eff: partial file` → context, level, text.
/// Lines without a level tag (not log messages) give `None`.
pub fn parse_log_line(line: &str) -> Option<LogLine> {
    let mut rest = line.trim();
    let mut context = Vec::new();
    loop {
        let r = rest.trim_start();
        if !r.starts_with('[') {
            return None;
        }
        let end = r.find(']')?;
        let tag = &r[1..end];
        rest = &r[end + 1..];
        let level = match tag {
            "error" | "fatal" | "panic" => Some(Level::Error),
            "warning" => Some(Level::Warning),
            _ => None,
        };
        if let Some(level) = level {
            return Some(LogLine { level, context, text: rest.trim().to_string() });
        }
        if tag == "info" || tag == "verbose" || tag == "debug" || tag == "trace" || tag == "quiet" {
            return None;
        }
        context.push(tag.to_string());
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// The header or index (the part that says where everything is) is damaged.
    Header,
    /// The file ends early.
    Truncated,
    Video,
    Audio,
    Subtitle,
    /// Damaged data in a stream FFmpeg did not name.
    Damaged,
    /// Out-of-order or jumping timestamps.
    Timestamps,
    /// FFmpeg can't decode a stream (so it was not checked).
    CantDecode,
    Other,
}

impl Kind {
    pub fn title(self) -> &'static str {
        match self {
            Kind::Header => "Damaged file structure (header or index)",
            Kind::Truncated => "The file ends early",
            Kind::Video => "Damaged video frames",
            Kind::Audio => "Damaged audio",
            Kind::Subtitle => "Damaged subtitles",
            Kind::Damaged => "Damaged data",
            Kind::Timestamps => "Broken timestamps",
            Kind::CantDecode => "Streams FFmpeg could not check",
            Kind::Other => "Other messages from FFmpeg",
        }
    }
    pub fn explain(self) -> &'static str {
        match self {
            Kind::Header => "FFmpeg had trouble reading the file's header or index, the part that says where everything is. The file may not open in some programs, or may not be seekable.",
            Kind::Truncated => "The file stops before its end, for example from an interrupted download or copy.",
            Kind::Video => "Some video data could not be decoded. Expect glitches, green or grey blocks, or frozen picture at these spots.",
            Kind::Audio => "Some audio data could not be decoded. Expect clicks, dropouts or silence at these spots.",
            Kind::Subtitle => "Some subtitle data could not be read.",
            Kind::Damaged => "Some data in the file is damaged.",
            Kind::Timestamps => "The time stamps are out of order or jump. Players may stutter, skip or lose sound sync.",
            Kind::CantDecode => "This FFmpeg cannot decode these streams, so they were not checked.",
            Kind::Other => "FFmpeg printed messages that are not one of the usual kinds. See the raw messages.",
        }
    }
    /// Red problems (damage). Timestamps and un-checkable streams are amber notes.
    pub fn is_damage(self) -> bool {
        !matches!(self, Kind::Timestamps | Kind::CantDecode | Kind::Other)
    }
}

/// How one message was understood.
#[derive(Debug, Clone, PartialEq)]
pub struct Classified {
    pub kind: Kind,
    /// Stream index (as ffprobe numbers them), when the message names one.
    pub stream: Option<u32>,
    /// Counted nowhere (wrapper lines such as "Error opening input file", or harmless notes).
    pub ignore: bool,
}

const VIDEO_DECODERS: &[&str] = &["h264", "hevc", "vp8", "vp9", "av1", "libdav1d", "libaom-av1", "mpeg1video", "mpeg2video", "mpeg4", "msmpeg4v1", "msmpeg4v2", "msmpeg4v3", "mjpeg", "vc1", "wmv1", "wmv2", "wmv3", "theora", "prores", "dnxhd", "cfhd", "ffv1", "huffyuv", "h263", "h263p", "flv", "rv10", "rv20", "rv30", "rv40", "svq1", "svq3", "cinepak", "indeo3", "indeo4", "indeo5", "libvpx", "libvpx-vp9", "png", "gif", "bmp", "tiff", "webp"];
const AUDIO_DECODERS: &[&str] = &["aac", "aac_latm", "mp3", "mp3float", "mp2", "mp2float", "mp1", "ac3", "ac3_fixed", "eac3", "dca", "flac", "vorbis", "libvorbis", "opus", "libopus", "alac", "truehd", "mlp", "wmav1", "wmav2", "wmapro", "wmalossless", "amrnb", "amrwb", "cook", "atrac3", "ape", "wavpack", "tta", "pcm_s16le", "pcm_s24le", "pcm_s32le", "pcm_f32le", "pcm_u8", "pcm_s16be", "pcm_alaw", "pcm_mulaw"];

fn number_after(s: &str, pat: &str) -> Option<u32> {
    let i = s.find(pat)? + pat.len();
    let digits: String = s[i..].chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

/// The stream a message talks about, from its text or its `vist#0:1/h264`-style context.
fn stream_of(line: &LogLine) -> Option<u32> {
    let t = line.text.to_ascii_lowercase();
    for pat in ["stream #0:", "stream = ", "in stream ", "input stream #0:", "stream #"] {
        if let Some(n) = number_after(&t, pat) {
            return Some(n);
        }
    }
    for c in &line.context {
        for pre in ["vist#0:", "aist#0:", "sist#0:", "dist#0:"] {
            if let Some(n) = number_after(c, pre) {
                return Some(n);
            }
        }
    }
    // "stream 1, offset 0x…: partial file"
    if let Some(n) = number_after(&t, "stream ") {
        return Some(n);
    }
    None
}

/// "video", "audio" or "subtitle" from the stream number, else from the decoder name in the context.
fn media_of(line: &LogLine, stream: Option<u32>, info: Option<&MediaInfo>) -> Option<&'static str> {
    if let (Some(i), Some(info)) = (stream, info) {
        if let Some(s) = info.streams.iter().find(|s| s.index == i) {
            return match s.codec_type.as_str() {
                "video" => Some("video"),
                "audio" => Some("audio"),
                "subtitle" => Some("subtitle"),
                _ => None,
            };
        }
    }
    for c in &line.context {
        if c.starts_with("vist#") {
            return Some("video");
        }
        if c.starts_with("aist#") {
            return Some("audio");
        }
        if c.starts_with("sist#") {
            return Some("subtitle");
        }
        let name = c.split('@').next().unwrap_or("").trim();
        let name = name.strip_prefix("dec:").unwrap_or(name);
        if VIDEO_DECODERS.contains(&name) {
            return Some("video");
        }
        if AUDIO_DECODERS.contains(&name) {
            return Some("audio");
        }
    }
    None
}

const IGNORE: &[&str] = &["deprecated pixel format used", "estimating duration from bitrate", "error opening input file", "error opening input files", "conversion failed", "last message repeated"];
const TRUNCATED: &[&str] = &["partial file", "file ended prematurely", "unexpected end of file", "truncated", "end of file", "incomplete frame"];
const HEADER: &[&str] = &["moov atom", "ebml", "error reading header", "error opening input", "could not find codec parameters", "exceeds containing master element", "contradictionary", "stsc", "stco", "stts", "stss", "detected only with low score"];
const TIMESTAMPS: &[&str] = &["non-monotonic", "non monotonic", "non-monotonous", "timestamp discontinuity", "invalid dts", "invalid pts", "timestamps are unset", "dts out of order", "pts has no value", "out of order", "past duration"];
const CANT_DECODE: &[&str] = &["decoder (codec", "unknown decoder", "not found for input stream", "unsupported codec", "codec not currently supported"];
const DAMAGE: &[&str] = &[
    "corrupt", "decoding error", "error while decoding", "invalid nal", "missing picture", "error splitting", "conceal", "cabac", "slice", "non-existing pps", "non-existing sps", "mmco", "illegal", "overread", "damaged", "no frame", "frame size", "header missing", "invalid block", "invalid frame", "channel element", "marker", "out of range", "vlc", "invalid data", "mb_type", "qscale", "dc coef", "ac-tex", "top block", "left block", "reserved bit", "number of bands", "sample rate index", "rematrixing", "reference", "not allowed", "invalid ",
];

/// Understand one FFmpeg message. `info` lets a stream number become "video", "audio" or "subtitle".
pub fn classify(line: &LogLine, info: Option<&MediaInfo>) -> Classified {
    let t = line.text.to_ascii_lowercase();
    let stream = stream_of(line);
    let has = |list: &[&str]| list.iter().any(|p| t.contains(p));
    if has(IGNORE) {
        return Classified { kind: Kind::Other, stream, ignore: true };
    }
    let kind = if has(CANT_DECODE) {
        Kind::CantDecode
    } else if has(TRUNCATED) {
        Kind::Truncated
    } else if has(HEADER) {
        Kind::Header
    } else if has(TIMESTAMPS) {
        Kind::Timestamps
    } else if has(DAMAGE) || (line.level == Level::Error && stream.is_some()) {
        match media_of(line, stream, info) {
            Some("video") => Kind::Video,
            Some("audio") => Kind::Audio,
            Some("subtitle") => Kind::Subtitle,
            _ => Kind::Damaged,
        }
    } else {
        Kind::Other
    };
    Classified { kind, stream, ignore: false }
}

// ------------------------------------------------------------------ grouping

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub kind: Kind,
    pub count: usize,
    /// How many of the messages were errors (the rest were warnings).
    pub errors: usize,
    pub streams: BTreeSet<u32>,
    pub first_at: Option<f64>,
    pub last_at: Option<f64>,
    /// A few distinct places (whole seconds), in the order they were seen.
    pub spots: Vec<u64>,
    /// First message text, as an example.
    pub example: String,
}

/// Collects FFmpeg's messages while the check runs.
#[derive(Debug, Clone, Default)]
pub struct Collector {
    info: Option<MediaInfo>,
    groups: BTreeMap<Kind, Group>,
    raw: Vec<String>,
    raw_dropped: usize,
    /// Streams FFmpeg said it can't decode.
    cant_decode: BTreeSet<u32>,
}

impl Collector {
    pub fn new(info: Option<MediaInfo>) -> Self {
        Collector { info, ..Default::default() }
    }

    /// One line from FFmpeg's stderr, seen when the check was at `at` seconds into the video.
    /// `subtitles`: this is the subtitle pass, where un-parsable failures are notes, not damage.
    pub fn push(&mut self, line: &str, at: Option<f64>, subtitles: bool) {
        let line = line.trim_end_matches(['\r', '\n']);
        if line.trim().is_empty() {
            return;
        }
        if self.raw.len() < MAX_RAW_LINES {
            match at.filter(|a| *a > 0.0) {
                Some(a) => self.raw.push(format!("[at {}] {line}", fmt_clock(a))),
                None => self.raw.push(line.to_string()),
            }
        } else {
            self.raw_dropped += 1;
        }
        let Some(p) = parse_log_line(line) else { return };
        let mut c = classify(&p, self.info.as_ref());
        if c.ignore {
            return;
        }
        if subtitles && c.kind == Kind::Other && p.level == Level::Error {
            c.kind = Kind::CantDecode;
        }
        if c.kind == Kind::CantDecode {
            if let Some(s) = c.stream {
                self.cant_decode.insert(s);
            }
        }
        let g = self.groups.entry(c.kind).or_insert_with(|| Group { kind: c.kind, count: 0, errors: 0, streams: BTreeSet::new(), first_at: None, last_at: None, spots: Vec::new(), example: p.text.clone() });
        g.count += 1;
        if p.level == Level::Error {
            g.errors += 1;
        }
        if let Some(s) = c.stream {
            g.streams.insert(s);
        }
        if let Some(a) = at {
            g.first_at = Some(g.first_at.map_or(a, |f| f.min(a)));
            g.last_at = Some(g.last_at.map_or(a, |l| l.max(a)));
            let sec = a.max(0.0).round() as u64;
            if g.spots.len() < MAX_SPOTS && !g.spots.contains(&sec) {
                g.spots.push(sec);
            }
        }
    }

    /// Problems so far (for the live "n problems found so far" line).
    pub fn damage_count(&self) -> usize {
        self.groups.values().filter(|g| g.kind.is_damage() || (g.kind == Kind::Other && g.errors > 0)).map(|g| g.count).sum()
    }

    pub fn has(&self, kind: Kind) -> bool {
        self.groups.contains_key(&kind)
    }

    /// Streams FFmpeg said it can't decode.
    pub fn cant_decode_streams(&self) -> Vec<u32> {
        self.cant_decode.iter().copied().collect()
    }

    pub fn raw_lines(&self) -> &[String] {
        &self.raw
    }
}

// ------------------------------------------------------------------ verdict

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Green.
    Clean,
    /// Amber: nothing looks damaged, but there are notes.
    Notes,
    /// Red.
    Problems,
    /// The user cancelled; nothing can be said.
    Cancelled,
    /// FFmpeg could not be started.
    CouldNotRun,
}

/// Duration the file says it has, against what was actually decoded.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DurationCheck {
    pub expected: f64,
    pub decoded: f64,
    /// Decoded clearly less than the file says (truncation).
    pub short: bool,
}

/// What the run itself saw (not FFmpeg's messages).
#[derive(Debug, Clone, Default)]
pub struct Outcome {
    pub cancelled: bool,
    pub spawn_error: Option<String>,
    /// Exit code of the last FFmpeg pass that ran (None: killed or never ran).
    pub exit_code: Option<i32>,
    /// How far video and audio were decoded, in seconds (0 when nothing was).
    pub decoded: f64,
    pub elapsed: f64,
    /// Streams that could not be checked.
    pub skipped: Vec<u32>,
}

#[derive(Debug, Clone)]
pub struct Report {
    pub verdict: Verdict,
    /// Most serious first.
    pub groups: Vec<Group>,
    pub duration: Option<DurationCheck>,
    pub raw: Vec<String>,
    pub raw_dropped: usize,
    pub elapsed: f64,
    pub skipped: Vec<u32>,
    /// Set for `CouldNotRun`, or when FFmpeg stopped without saying why.
    pub note: Option<String>,
}

/// The duration the file claims.
pub fn expected_duration(info: &MediaInfo) -> Option<f64> {
    info.any_duration().filter(|d| *d > 0.0)
}

/// How far the decoding got, from FFmpeg's clock (min over the streams) and the video frame count.
pub fn decoded_position(out_time: f64, frames: u64, fps: Option<f64>) -> f64 {
    let by_frames = match fps {
        Some(f) if f > 0.0 && frames > 0 => frames as f64 / f,
        _ => 0.0,
    };
    out_time.max(by_frames)
}

/// Frame rate of the first real video stream (cover pictures do not count).
pub fn main_fps(info: &MediaInfo) -> Option<f64> {
    info.streams.iter().find(|s| s.codec_type == "video" && !s.attached_pic).and_then(|s| s.fps).filter(|f| *f > 0.0)
}

/// Whether the file has real video (not only a cover picture).
pub fn has_video(info: &MediaInfo) -> bool {
    info.streams.iter().any(|s| s.codec_type == "video" && !s.attached_pic)
}

/// Compare the reported length with what was decoded.
pub fn duration_check(expected: Option<f64>, decoded: f64) -> Option<DurationCheck> {
    let expected = expected?;
    if decoded <= 0.0 {
        return None;
    }
    let short = expected - decoded > SHORT_MIN_SECS.max(expected * SHORT_FRACTION);
    Some(DurationCheck { expected, decoded, short })
}

impl Report {
    pub fn build(c: &Collector, o: &Outcome) -> Report {
        let info = c.info.as_ref();
        let mut groups: Vec<Group> = c.groups.values().cloned().collect();
        let mut note = None;
        if o.cancelled {
            return Report { verdict: Verdict::Cancelled, groups, duration: None, raw: c.raw.clone(), raw_dropped: c.raw_dropped, elapsed: o.elapsed, skipped: o.skipped.clone(), note };
        }
        if let Some(e) = &o.spawn_error {
            return Report { verdict: Verdict::CouldNotRun, groups, duration: None, raw: c.raw.clone(), raw_dropped: c.raw_dropped, elapsed: o.elapsed, skipped: Vec::new(), note: Some(e.clone()) };
        }
        // "File ended" is printed when the reader runs dry, which can be before the clock
        // catches up. The place where the file ends is where decoding stopped.
        if o.decoded > 0.0 {
            for g in groups.iter_mut().filter(|g| g.kind == Kind::Truncated) {
                g.first_at = Some(o.decoded);
                g.last_at = Some(o.decoded);
                g.spots = vec![o.decoded.round() as u64];
            }
        }
        let duration = if c.has(Kind::Header) { None } else { duration_check(info.and_then(expected_duration), o.decoded) };
        if let Some(d) = duration {
            if d.short && !c.has(Kind::Truncated) {
                groups.push(Group { kind: Kind::Truncated, count: 1, errors: 1, streams: BTreeSet::new(), first_at: Some(d.decoded), last_at: Some(d.decoded), spots: vec![d.decoded.round() as u64], example: "The decoded length is shorter than the length the file reports.".into() });
            }
        }
        let failed = o.exit_code.is_some_and(|c| c != 0);
        if failed && groups.is_empty() {
            let code = o.exit_code.unwrap_or(-1);
            note = Some(format!("FFmpeg stopped with an error (exit code {code}) without saying why."));
            groups.push(Group { kind: Kind::Other, count: 1, errors: 1, streams: BTreeSet::new(), first_at: None, last_at: None, spots: Vec::new(), example: note.clone().unwrap_or_default() });
        }
        groups.sort_by_key(|g| (!(g.kind.is_damage() || (g.kind == Kind::Other && g.errors > 0)), g.kind));
        let damage = groups.iter().any(|g| g.kind.is_damage() || (g.kind == Kind::Other && g.errors > 0));
        let verdict = if damage {
            Verdict::Problems
        } else if groups.is_empty() && o.skipped.is_empty() {
            Verdict::Clean
        } else {
            Verdict::Notes
        };
        Report { verdict, groups, duration, raw: c.raw.clone(), raw_dropped: c.raw_dropped, elapsed: o.elapsed, skipped: o.skipped.clone(), note }
    }

    /// The big line.
    pub fn headline(&self) -> String {
        match self.verdict {
            Verdict::Clean => "No errors found. This file decoded cleanly from start to finish.".into(),
            Verdict::Notes => "No damage found, but FFmpeg had some notes.".into(),
            Verdict::Problems => "Problems found. This file did not decode cleanly.".into(),
            Verdict::Cancelled => "Check cancelled. There is no result.".into(),
            Verdict::CouldNotRun => "The check could not run.".into(),
        }
    }

    /// One plain sentence for a group: "120 messages about damaged video frames (video stream 1)…".
    pub fn group_line(&self, g: &Group) -> String {
        let n = g.count;
        let msgs = if n == 1 { "1 message".to_string() } else { format!("{n} messages") };
        let mut s = format!("{} ({msgs})", g.kind.title());
        if let (Some(f), Some(l)) = (g.first_at, g.last_at) {
            if g.kind != Kind::Header && g.kind != Kind::CantDecode {
                if (l - f).abs() < 1.0 {
                    s.push_str(&format!(", at about {}", fmt_clock(f)));
                } else {
                    s.push_str(&format!(", from about {} to {}", fmt_clock(f), fmt_clock(l)));
                }
            }
        }
        s
    }

    /// The places seen, "Around 0:12, 0:15, 1:40 and more".
    pub fn spots_line(&self, g: &Group) -> Option<String> {
        if g.spots.len() < 2 || matches!(g.kind, Kind::Header | Kind::CantDecode) {
            return None;
        }
        let list: Vec<String> = g.spots.iter().map(|s| fmt_clock(*s as f64)).collect();
        let more = if g.count > g.spots.len() { " and more" } else { "" };
        Some(format!("Around {}{more}.", list.join(", ")))
    }

    /// Plain text of the whole result, for the clipboard.
    pub fn summary_text(&self, file_name: &str) -> String {
        let mut s = format!("Integrity check of {file_name}\n{}\n", self.headline());
        if let Some(d) = self.duration {
            s.push_str(&format!("The file says it is {} long; {} could be read.\n", fmt_clock(d.expected), fmt_clock(d.decoded)));
        }
        for g in &self.groups {
            s.push_str(&format!("- {}\n", self.group_line(g)));
            if let Some(l) = self.spots_line(g) {
                s.push_str(&format!("  {l}\n"));
            }
        }
        if let Some(n) = &self.note {
            s.push_str(&format!("{n}\n"));
        }
        s
    }

    /// The raw messages, one per line.
    pub fn raw_text(&self) -> String {
        let mut s = self.raw.join("\n");
        if self.raw_dropped > 0 {
            s.push_str(&format!("\n… and {} more lines not shown.", self.raw_dropped));
        }
        s
    }
}

// ------------------------------------------------------------------ running

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    VideoAudio,
    Subtitles,
}

/// What the window shows while the check runs.
#[derive(Debug, Clone)]
pub struct Live {
    pub pass: Pass,
    /// Position reached, seconds (video and audio pass).
    pub pos: f64,
    pub expected: Option<f64>,
    pub started: Instant,
    pub speed: Option<String>,
    pub damage_so_far: usize,
    pub finished: Option<Report>,
}

impl Live {
    pub fn fraction(&self) -> Option<f32> {
        crate::ffmpeg::progress::fraction(self.pos, self.expected)
    }
    /// Seconds left, once there is enough progress to guess.
    pub fn remaining(&self) -> Option<f64> {
        let f = self.fraction()? as f64;
        if self.pass != Pass::VideoAudio || f < 0.01 {
            return None;
        }
        let el = self.started.elapsed().as_secs_f64();
        (el > 1.5).then(|| el * (1.0 - f) / f)
    }
}

struct Shared {
    live: Live,
    coll: Collector,
    frames: u64,
    out_time: f64,
}

/// A running (or finished) check.
pub struct Handle {
    shared: Arc<Mutex<Shared>>,
    cancel: Arc<AtomicBool>,
}

impl Handle {
    pub fn snapshot(&self) -> Live {
        self.shared.lock().unwrap_or_else(|e| e.into_inner()).live.clone()
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }
    pub fn is_finished(&self) -> bool {
        self.shared.lock().unwrap_or_else(|e| e.into_inner()).live.finished.is_some()
    }
}

struct PassResult {
    spawn_error: Option<String>,
    exit_code: Option<i32>,
    cancelled: bool,
}

fn run_pass(ffmpeg: &Path, args: &[String], pass: Pass, shared: &Arc<Mutex<Shared>>, cancel: &Arc<AtomicBool>, fps: Option<f64>, wake: &Arc<dyn Fn() + Send + Sync>) -> PassResult {
    {
        let mut g = shared.lock().unwrap_or_else(|e| e.into_inner());
        g.live.pass = pass;
        g.frames = 0;
        g.out_time = 0.0;
    }
    let mut cmd = crate::ffmpeg::hidden_command(ffmpeg);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return PassResult { spawn_error: Some(format!("Could not start FFmpeg ({}): {e}", ffmpeg.display())), exit_code: None, cancelled: false },
    };
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let sh = shared.clone();
    let w = wake.clone();
    let t_out = std::thread::spawn(move || {
        let Some(out) = stdout else { return };
        let mut r = BufReader::new(out);
        let mut buf = Vec::new();
        while r.read_until(b'\n', &mut buf).map(|n| n > 0).unwrap_or(false) {
            let line = String::from_utf8_lossy(&buf).trim().to_string();
            buf.clear();
            let mut g = sh.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(v) = line.strip_prefix("frame=") {
                if let Ok(n) = v.trim().parse::<u64>() {
                    g.frames = n;
                }
            } else if let Some(ev) = crate::ffmpeg::progress::parse_line(&line) {
                match ev {
                    crate::ffmpeg::progress::ProgressEvent::OutTime(t) => g.out_time = t,
                    crate::ffmpeg::progress::ProgressEvent::Speed(s) => g.live.speed = Some(s),
                    crate::ffmpeg::progress::ProgressEvent::End => {}
                }
            }
            if g.live.pass == Pass::VideoAudio && (line.starts_with("progress=") || line.starts_with("out_time_us=")) {
                let p = decoded_position(g.out_time, g.frames, fps);
                if p > g.live.pos {
                    g.live.pos = p;
                }
            }
            let dmg = g.coll.damage_count();
            g.live.damage_so_far = dmg;
            drop(g);
            w();
        }
    });
    let sh = shared.clone();
    let w = wake.clone();
    let subs = pass == Pass::Subtitles;
    let t_err = std::thread::spawn(move || {
        let Some(err) = stderr else { return };
        let mut r = BufReader::new(err);
        let mut buf = Vec::new();
        while r.read_until(b'\n', &mut buf).map(|n| n > 0).unwrap_or(false) {
            let line = String::from_utf8_lossy(&buf).into_owned();
            buf.clear();
            let mut g = sh.lock().unwrap_or_else(|e| e.into_inner());
            let at = if subs { None } else { Some(decoded_position(g.out_time, g.frames, fps).max(g.live.pos)) };
            g.coll.push(&line, at, subs);
            let dmg = g.coll.damage_count();
            g.live.damage_so_far = dmg;
            drop(g);
            w();
        }
    });
    let mut cancelled = false;
    let status = loop {
        if cancel.load(Ordering::SeqCst) {
            cancelled = true;
            let _ = child.kill();
            break child.wait().ok();
        }
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) => std::thread::sleep(Duration::from_millis(60)),
            Err(_) => break None,
        }
    };
    // After a cancel the pipes may stay open a moment (if FFmpeg had a child); don't wait for them.
    if !cancelled {
        let _ = t_out.join();
        let _ = t_err.join();
    }
    PassResult { spawn_error: None, exit_code: if cancelled { None } else { status.and_then(|s| s.code()) }, cancelled }
}

/// Start the check on a background thread. `wake` is called when something changed (repaint).
/// Reads `file` only. Writes nothing.
pub fn start(ffmpeg: PathBuf, file: PathBuf, info: MediaInfo, wake: impl Fn() + Send + Sync + 'static) -> Handle {
    let expected = expected_duration(&info);
    let fps = if has_video(&info) { main_fps(&info) } else { None };
    let live = Live { pass: Pass::VideoAudio, pos: 0.0, expected, started: Instant::now(), speed: None, damage_so_far: 0, finished: None };
    let shared = Arc::new(Mutex::new(Shared { live, coll: Collector::new(Some(info.clone())), frames: 0, out_time: 0.0 }));
    let cancel = Arc::new(AtomicBool::new(false));
    let handle = Handle { shared: shared.clone(), cancel: cancel.clone() };
    let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(wake);
    std::thread::Builder::new()
        .name("integrity-check".into())
        .spawn(move || {
            let started = Instant::now();
            let mut out = Outcome::default();
            let mut skip: Vec<u32> = Vec::new();
            // video and audio; a stream FFmpeg can't decode is left out and the pass is repeated
            for _ in 0..6 {
                let Some(args) = main_args(&file, &info, &skip) else { break };
                let r = run_pass(&ffmpeg, &args, Pass::VideoAudio, &shared, &cancel, fps, &wake);
                out.spawn_error = r.spawn_error.clone();
                out.exit_code = r.exit_code;
                out.cancelled = r.cancelled;
                if r.spawn_error.is_some() || r.cancelled {
                    break;
                }
                let g = shared.lock().unwrap_or_else(|e| e.into_inner());
                let newly: Vec<u32> = g.coll.cant_decode_streams().into_iter().filter(|s| !skip.contains(s)).collect();
                let nothing_decoded = g.live.pos < 0.5;
                drop(g);
                if r.exit_code != Some(0) && nothing_decoded && !newly.is_empty() {
                    skip.extend(newly);
                    continue;
                }
                break;
            }
            // subtitles
            if out.spawn_error.is_none() && !out.cancelled {
                if let Some(args) = subtitle_args(&file, &info, &skip) {
                    let r = run_pass(&ffmpeg, &args, Pass::Subtitles, &shared, &cancel, fps, &wake);
                    out.cancelled = r.cancelled;
                    out.spawn_error = r.spawn_error;
                    if main_streams(&info, &skip).is_empty() {
                        out.exit_code = r.exit_code;
                    }
                }
            }
            let mut g = shared.lock().unwrap_or_else(|e| e.into_inner());
            out.decoded = g.live.pos;
            out.elapsed = started.elapsed().as_secs_f64();
            // streams that were left out, or that FFmpeg said it can't decode
            let mut skipped = skip.clone();
            for s in g.coll.cant_decode_streams() {
                if !skipped.contains(&s) {
                    skipped.push(s);
                }
            }
            out.skipped = skipped;
            // a pass that stopped only because of un-decodable streams is not a failure of the file
            if !out.skipped.is_empty() && !g.coll.has(Kind::Header) {
                out.exit_code = out.exit_code.filter(|c| *c == 0);
            }
            let report = Report::build(&g.coll, &out);
            g.live.finished = Some(report);
            drop(g);
            wake();
        })
        .expect("spawn integrity worker");
    handle
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffmpeg::probe::parse_probe_json;

    fn line(s: &str) -> LogLine {
        parse_log_line(s).unwrap_or_else(|| panic!("not a log line: {s}"))
    }

    fn info_json() -> MediaInfo {
        parse_probe_json(
            r#"{"streams":[
              {"index":0,"codec_type":"video","codec_name":"h264","profile":"High","width":1920,"height":1080,"avg_frame_rate":"25/1"},
              {"index":1,"codec_type":"audio","codec_name":"aac","channels":2,"channel_layout":"stereo","sample_rate":"48000","tags":{"language":"eng"}},
              {"index":2,"codec_type":"audio","codec_name":"ac3","channels":6,"channel_layout":"5.1(side)","sample_rate":"48000","tags":{"language":"spa"}},
              {"index":3,"codec_type":"subtitle","codec_name":"subrip","tags":{"language":"eng"}},
              {"index":4,"codec_type":"subtitle","codec_name":"hdmv_pgs_subtitle"}
            ],"format":{"duration":"100.0","format_name":"matroska,webm","format_long_name":"Matroska / WebM"}}"#,
        )
        .unwrap()
    }

    #[test]
    fn log_lines_split_into_context_level_and_text() {
        let l = line("[mov,mp4,m4a,3gp,3g2,mj2 @ 0x55912b7b5600] [error] stream 1, offset 0x104eff: partial file");
        assert_eq!(l.level, Level::Error);
        assert_eq!(l.context, vec!["mov,mp4,m4a,3gp,3g2,mj2 @ 0x55912b7b5600".to_string()]);
        assert_eq!(l.text, "stream 1, offset 0x104eff: partial file");
        let l = line("[vist#0:0/h264 @ 0x1] [dec:h264 @ 0x2] [warning] corrupt decoded frame");
        assert_eq!((l.level, l.context.len(), l.text.as_str()), (Level::Warning, 2, "corrupt decoded frame"));
        assert_eq!(line("[fatal] Error opening input files: Invalid data found when processing input").level, Level::Error);
        assert_eq!(line("[error] Error opening input file x.mp4.").text, "Error opening input file x.mp4.");
        assert!(parse_log_line("frame=  100 fps=0.0").is_none());
        assert!(parse_log_line("[info] hello").is_none());
        assert!(parse_log_line("").is_none());
    }

    #[test]
    fn real_ffmpeg_messages_are_understood() {
        let info = info_json();
        let k = |s: &str| classify(&line(s), Some(&info));
        assert_eq!(k("[mov,mp4,m4a,3gp,3g2,mj2 @ 0x5] [error] moov atom not found").kind, Kind::Header);
        assert_eq!(k("[in#0 @ 0x5] [error] Error opening input: Invalid data found when processing input").kind, Kind::Header);
        assert_eq!(k("[matroska,webm @ 0x5] [error] Element at 0x96f8a ending at 0x9532338 exceeds containing master element ending at 0xaa9b8").kind, Kind::Header);
        assert_eq!(k("[mov,mp4,m4a,3gp,3g2,mj2 @ 0x5] [error] stream 1, offset 0x104eff: partial file").kind, Kind::Truncated);
        assert_eq!(k("[matroska,webm @ 0x5] [error] File ended prematurely").kind, Kind::Truncated);
        assert_eq!(k("[vist#0:0/h264 @ 0x1] [dec:h264 @ 0x2] [warning] corrupt decoded frame").kind, Kind::Video);
        assert_eq!(k("[h264 @ 0x5] [error] Invalid NAL unit size (10112 > 3564).").kind, Kind::Video);
        assert_eq!(k("[h264 @ 0x5] [error] missing picture in access unit with size 3568").kind, Kind::Video);
        assert_eq!(k("[mov,mp4,m4a,3gp,3g2,mj2 @ 0x5] [warning] Packet corrupt (stream = 0, dts = 126976).").kind, Kind::Video);
        assert_eq!(k("[in#0/mov,mp4,m4a,3gp,3g2,mj2 @ 0x5] [warning] corrupt input packet in stream 1").kind, Kind::Audio);
        assert_eq!(k("[aac @ 0x5] [error] Number of bands (45) exceeds limit (40).").kind, Kind::Audio);
        assert_eq!(k("[mp3float @ 0x5] [error] Header missing").kind, Kind::Audio);
        assert_eq!(k("[matroska,webm @ 0x5] [warning] Non-monotonic DTS in stream 0").kind, Kind::Timestamps);
        assert_eq!(k("[mpegts @ 0x5] [warning] timestamp discontinuity for stream #0:1 (id=257, type=audio): 100, new offset= 5").kind, Kind::Timestamps);
        assert_eq!(k("[vist#0:5/xyz @ 0x1] [error] Decoder (codec xyz) not found for input stream #0:5").kind, Kind::CantDecode);
        assert_eq!(k("[in#0 @ 0x5] [warning] some odd thing nobody knows").kind, Kind::Other);
        assert!(k("[error] Error opening input file trunc.mp4.").ignore);
        assert!(k("[fatal] Error opening input files: Invalid data found when processing input").ignore);
        assert!(k("[swscaler @ 0x5] [warning] deprecated pixel format used, make sure you did set range correctly").ignore);
    }

    #[test]
    fn stream_numbers_and_types() {
        let info = info_json();
        let c = classify(&line("[in#0/matroska,webm @ 0x5] [warning] corrupt input packet in stream 2"), Some(&info));
        assert_eq!((c.kind, c.stream), (Kind::Audio, Some(2)));
        let c = classify(&line("[vist#0:0/h264 @ 0x1] [error] Error while decoding stream #0:0: Invalid data found when processing input"), Some(&info));
        assert_eq!((c.kind, c.stream), (Kind::Video, Some(0)));
        // without the file's stream list, the decoder name decides
        let c = classify(&line("[aac @ 0x5] [error] Reserved bit set."), None);
        assert_eq!(c.kind, Kind::Audio);
        let c = classify(&line("[nothingknown @ 0x5] [error] Invalid data somewhere"), None);
        assert_eq!(c.kind, Kind::Damaged);
    }

    #[test]
    fn groups_count_and_remember_places() {
        let mut c = Collector::new(Some(info_json()));
        for t in [10.0, 10.2, 12.0, 83.0, 84.0, 85.0, 200.0, 300.0] {
            c.push("[vist#0:0/h264 @ 0x1] [dec:h264 @ 0x2] [warning] corrupt decoded frame\n", Some(t), false);
        }
        c.push("[h264 @ 0x5] [error] Invalid NAL unit size (1 > 0).", Some(12.0), false);
        c.push("[error] Error opening input file x.mp4.", None, false);
        let r = Report::build(&c, &Outcome { exit_code: Some(0), decoded: 100.0, ..Default::default() });
        assert_eq!(r.verdict, Verdict::Problems);
        assert_eq!(r.groups.len(), 1, "wrapper lines are not counted");
        let g = &r.groups[0];
        assert_eq!((g.kind, g.count, g.errors), (Kind::Video, 9, 1));
        assert_eq!((g.first_at, g.last_at), (Some(10.0), Some(300.0)));
        assert_eq!(g.spots, vec![10, 12, 83, 84, 85, 200]);
        assert_eq!(r.group_line(g), "Damaged video frames (9 messages), from about 0:10 to 5:00");
        assert_eq!(r.spots_line(g).unwrap(), "Around 0:10, 0:12, 1:23, 1:24, 1:25, 3:20 and more.");
        assert_eq!(r.raw.len(), 10);
        assert!(r.raw[0].starts_with("[at 0:10] [vist#0:0/h264"));
        assert_eq!(c.damage_count(), 9);
    }

    #[test]
    fn verdicts() {
        let info = info_json();
        let clean = Collector::new(Some(info.clone()));
        let ok = Outcome { exit_code: Some(0), decoded: 100.0, ..Default::default() };
        let r = Report::build(&clean, &ok);
        assert_eq!(r.verdict, Verdict::Clean);
        assert_eq!(r.headline(), "No errors found. This file decoded cleanly from start to finish.");
        assert!(r.duration.is_some_and(|d| !d.short));

        // a harmless-looking timestamp warning is amber, not red
        let mut c = Collector::new(Some(info.clone()));
        c.push("[matroska,webm @ 0x5] [warning] Non-monotonic DTS in stream 0", Some(5.0), false);
        assert_eq!(Report::build(&c, &ok).verdict, Verdict::Notes);

        // an unknown warning is amber; an unknown error is red
        let mut c = Collector::new(Some(info.clone()));
        c.push("[in#0 @ 0x5] [warning] some odd thing", Some(1.0), false);
        assert_eq!(Report::build(&c, &ok).verdict, Verdict::Notes);
        c.push("[in#0 @ 0x5] [error] some odd failure", Some(1.0), false);
        assert_eq!(Report::build(&c, &ok).verdict, Verdict::Problems);

        // decoded much less than the file says: truncated, even with no message
        let r = Report::build(&clean, &Outcome { exit_code: Some(0), decoded: 40.0, ..Default::default() });
        assert_eq!(r.verdict, Verdict::Problems);
        assert!(r.duration.is_some_and(|d| d.short));
        assert_eq!(r.groups[0].kind, Kind::Truncated);
        // a "file ended" message is placed where decoding stopped, whatever the clock said when it printed
        let mut c = Collector::new(Some(info.clone()));
        c.push("[matroska,webm @ 0x5] [error] File ended prematurely", Some(0.0), false);
        let r = Report::build(&c, &Outcome { exit_code: Some(0), decoded: 47.0, ..Default::default() });
        let t = r.groups.iter().find(|g| g.kind == Kind::Truncated).unwrap();
        assert_eq!(t.spots, vec![47]);
        // a couple of seconds short is within tolerance
        assert_eq!(Report::build(&clean, &Outcome { exit_code: Some(0), decoded: 97.5, ..Default::default() }).verdict, Verdict::Clean);

        // FFmpeg failed without a word
        let r = Report::build(&clean, &Outcome { exit_code: Some(1), decoded: 100.0, ..Default::default() });
        assert_eq!(r.verdict, Verdict::Problems);
        assert!(r.note.as_deref().unwrap().contains("exit code 1"));

        assert_eq!(Report::build(&clean, &Outcome { cancelled: true, ..Default::default() }).verdict, Verdict::Cancelled);
        let r = Report::build(&clean, &Outcome { spawn_error: Some("nope".into()), ..Default::default() });
        assert_eq!((r.verdict, r.note.as_deref()), (Verdict::CouldNotRun, Some("nope")));

        // header damage: no duration comparison on top of it
        let mut c = Collector::new(Some(info));
        c.push("[mov,mp4 @ 0x5] [error] moov atom not found", None, false);
        c.push("[in#0 @ 0x5] [error] Error opening input: Invalid data found when processing input", None, false);
        let r = Report::build(&c, &Outcome { exit_code: Some(183), decoded: 0.0, ..Default::default() });
        assert_eq!(r.verdict, Verdict::Problems);
        assert!(r.duration.is_none());
        assert_eq!(r.groups.len(), 1);
        assert_eq!(r.groups[0].kind, Kind::Header);
        assert_eq!(r.groups[0].count, 2);
    }

    #[test]
    fn problems_come_before_notes() {
        let mut c = Collector::new(Some(info_json()));
        c.push("[matroska,webm @ 0x5] [warning] Non-monotonic DTS in stream 0", Some(5.0), false);
        c.push("[aac @ 0x5] [error] Reserved bit set.", Some(6.0), false);
        let r = Report::build(&c, &Outcome { exit_code: Some(0), decoded: 100.0, ..Default::default() });
        assert_eq!(r.groups.iter().map(|g| g.kind).collect::<Vec<_>>(), vec![Kind::Audio, Kind::Timestamps]);
        assert!(r.summary_text("x.mkv").contains("- Damaged audio (1 message), at about 0:06"));
    }

    #[test]
    fn subtitle_pass_failures_are_notes() {
        let mut c = Collector::new(Some(info_json()));
        c.push("[sost#0:0/srt @ 0x5] [error] Subtitle encoding currently only possible from text to text or bitmap to bitmap", None, true);
        let r = Report::build(&c, &Outcome { exit_code: Some(0), decoded: 100.0, ..Default::default() });
        assert_eq!(r.verdict, Verdict::Notes);
        assert_eq!(r.groups[0].kind, Kind::CantDecode);
    }

    #[test]
    fn raw_lines_are_capped_but_counting_continues() {
        let mut c = Collector::new(None);
        for _ in 0..(MAX_RAW_LINES + 50) {
            c.push("[h264 @ 0x5] [error] Invalid NAL unit size (1 > 0).", Some(1.0), false);
        }
        let r = Report::build(&c, &Outcome { exit_code: Some(0), ..Default::default() });
        assert_eq!(r.raw.len(), MAX_RAW_LINES);
        assert_eq!(r.raw_dropped, 50);
        assert_eq!(r.groups[0].count, MAX_RAW_LINES + 50);
        assert!(r.raw_text().ends_with("… and 50 more lines not shown."));
    }

    #[test]
    fn commands_decode_and_write_nothing() {
        let info = info_json();
        let a = main_args(Path::new("C:\\v\\m.mkv"), &info, &[]).unwrap();
        let s = a.join(" ");
        assert!(s.starts_with("-hide_banner -nostdin -nostats -loglevel repeat+level+warning -progress pipe:1 -i C:\\v\\m.mkv "), "{s}");
        assert!(s.ends_with("-map 0:0 -map 0:1 -map 0:2 -f null -"), "{s}");
        assert!(!a.iter().any(|x| x == "-y" || x == "-xerror"), "never stop at the first error, never overwrite");
        // the only `-i` is the input, and the only output is the null muxer
        assert_eq!(a.iter().filter(|x| *x == "-i").count(), 1);
        assert_eq!(a.last().unwrap(), "-");
        // subtitles in their own pass: text decoded, pictures only read
        let s = subtitle_args(Path::new("m.mkv"), &info, &[]).unwrap().join(" ");
        assert!(s.contains("-map 0:3 -map 0:4 -c:s:0 srt -c:s:1 copy -f null -"), "{s}");
        // a skipped stream is left out
        assert!(main_args(Path::new("m.mkv"), &info, &[2]).unwrap().join(" ").ends_with("-map 0:0 -map 0:1 -f null -"));
        // scripts need the avisynth reader named
        assert!(main_args(Path::new("s.avs"), &info, &[]).unwrap().join(" ").contains("-f avisynth -i s.avs"));
        // no video or audio: nothing for the first pass
        let subs_only = parse_probe_json(r#"{"streams":[{"index":0,"codec_type":"subtitle","codec_name":"subrip"}],"format":{}}"#).unwrap();
        assert!(main_args(Path::new("a.srt"), &subs_only, &[]).is_none());
        assert!(subtitle_args(Path::new("a.srt"), &subs_only, &[]).is_some());
    }

    #[test]
    fn what_is_inside_in_plain_words() {
        let l = stream_lines(&info_json());
        assert_eq!(l[0], "Video 1: h264 (High), 1920 x 1080, 25 fps");
        assert_eq!(l[1], "Audio 1: aac, stereo, 48 kHz, language eng");
        assert_eq!(l[2], "Audio 2: ac3, 5.1(side), 48 kHz, language spa");
        assert_eq!(l[3], "Subtitle 1: subrip – SubRip text (SRT), language eng");
        assert_eq!(l[4], "Subtitle 2: hdmv_pgs_subtitle – picture subtitles (PGS, Blu-ray)");
    }

    #[test]
    fn streams_have_plain_names() {
        let info = info_json();
        assert_eq!(stream_name(&info, 0), "video stream 1 (h264)");
        assert_eq!(stream_name(&info, 2), "audio stream 2 (ac3)");
        assert_eq!(stream_name(&info, 4), "subtitle stream 2 (hdmv_pgs_subtitle)");
        assert_eq!(stream_name(&info, 9), "stream 9");
    }

    #[test]
    fn positions_and_times() {
        // FFmpeg's clock is the slowest stream; the frame count follows the video
        assert_eq!(decoded_position(12.0, 500, Some(25.0)), 20.0);
        assert_eq!(decoded_position(12.0, 0, Some(25.0)), 12.0);
        assert_eq!(decoded_position(12.0, 500, None), 12.0);
        assert_eq!(fmt_clock(83.0), "1:23");
        assert_eq!(fmt_clock(3723.0), "1:02:03");
        assert_eq!(fmt_remaining(10.0), "less than a minute left");
        assert_eq!(fmt_remaining(180.0), "about 3 min left");
        assert_eq!(fmt_remaining(4500.0), "about 1 h 15 min left");
        assert!(duration_check(Some(100.0), 0.0).is_none());
        assert!(duration_check(None, 5.0).is_none());
        assert!(duration_check(Some(100.0), 96.0).is_some_and(|d| d.short), "4 s of 100 s is over the 3 s / 3% line");
        assert!(duration_check(Some(100.0), 97.5).is_some_and(|d| !d.short));
    }

    #[test]
    fn summary_line_counts_tracks_in_plain_words() {
        let m = info_json();
        assert_eq!(info_summary(&m), "Matroska, 1:40, 1 video, 2 audio, 2 subtitle tracks");
        let video_only = parse_probe_json(r#"{"streams":[{"index":0,"codec_type":"video","codec_name":"h264","width":2,"height":2}],"format":{"duration":"5","format_name":"mov,mp4,m4a,3gp,3g2,mj2","format_long_name":"QuickTime / MOV","tags":{"major_brand":"mp42"}}}"#).unwrap();
        assert_eq!(info_summary(&video_only), "MP4 (brand mp42), 0:05, 1 video track");
        let qt = parse_probe_json(r#"{"streams":[{"index":0,"codec_type":"video","width":2,"height":2},{"index":1,"codec_type":"audio","codec_name":"aac"}],"format":{"duration":"60","format_name":"mov,mp4,m4a,3gp,3g2,mj2","format_long_name":"QuickTime / MOV","tags":{"major_brand":"qt"}}}"#).unwrap();
        assert_eq!(info_summary(&qt), "QuickTime MOV (brand qt), 1:00, 1 video, 1 audio track");
        let empty = parse_probe_json(r#"{"streams":[],"format":{"format_name":"matroska,webm"}}"#).unwrap();
        assert_eq!(info_summary(&empty), "Matroska, no streams found");
    }

    #[test]
    fn video_information_is_plain_and_complete() {
        let m = parse_probe_json(r#"{
          "streams":[
            {"index":0,"codec_type":"video","codec_name":"hevc","profile":"Main 10","width":3840,"height":2160,
             "avg_frame_rate":"24000/1001","pix_fmt":"yuv420p10le","bits_per_raw_sample":"10",
             "bit_rate":"12000000","color_range":"tv","color_primaries":"bt2020","color_transfer":"smpte2084",
             "disposition":{"default":1},
             "tags":{"title":"Feature"},
             "side_data_list":[{"side_data_type":"Mastering display metadata"}]},
            {"index":1,"codec_type":"video","codec_name":"mjpeg","width":300,"height":300,"disposition":{"attached_pic":1}},
            {"index":2,"codec_type":"audio","codec_name":"aac","profile":"LC","channels":2,"channel_layout":"stereo",
             "sample_rate":"48000","bit_rate":"192000","tags":{"language":"eng","title":"English commentary"},
             "disposition":{"default":1}},
            {"index":3,"codec_type":"audio","codec_name":"ac3","channels":6,"channel_layout":"5.1(side)",
             "sample_rate":"44100","bit_rate":"448000","tags":{"language":"spa"}},
            {"index":4,"codec_type":"subtitle","codec_name":"subrip","tags":{"language":"eng","title":"English"},
             "disposition":{"default":1}},
            {"index":5,"codec_type":"subtitle","codec_name":"ass","tags":{"language":"spa"}},
            {"index":6,"codec_type":"subtitle","codec_name":"hdmv_pgs_subtitle","tags":{"language":"jpn"}},
            {"index":7,"codec_type":"subtitle","codec_name":"dvd_subtitle","tags":{"language":"fra"},
             "disposition":{"forced":1}},
            {"index":8,"codec_type":"attachment","codec_name":"ttf","tags":{"filename":"Arial.ttf","mimetype":"application/x-truetype-font"}},
            {"index":9,"codec_type":"data","codec_name":"bin_data"}
          ],
          "chapters":[
            {"start_time":"0","end_time":"60","tags":{"title":"Opening"}},
            {"start_time":"60","end_time":"120","tags":{"title":"Chapter 2"}}
          ],
          "format":{"duration":"120","format_name":"matroska,webm","format_long_name":"Matroska / WebM",
                    "size":"10485760","bit_rate":"699050","tags":{"title":"Family trip"}}
        }"#).unwrap();
        let r = InfoReport::from_info(&m);
        assert_eq!(r.summary, "Matroska, 2:00, 1 video, 2 audio, 4 subtitle tracks");
        assert_eq!(r.general, [
            ("Container".into(), "Matroska / WebM".into()),
            ("Length".into(), "2:00".into()),
            ("Size".into(), "10.0 MiB".into()),
            ("Overall bitrate".into(), "699 kb/s".into()),
            ("Title".into(), "Family trip".into()),
        ]);
        let text = r.text();
        assert!(text.contains("Video 1: H.265 (HEVC) (Main 10), 3840 × 2160, 23.976 fps, 10-bit yuv420p10le, 12.0 Mb/s, default"), "{text}");
        assert!(text.contains("Title: Feature"), "{text}");
        assert!(text.contains("Colour: limited (TV), primaries BT.2020, transfer PQ (HDR10), flagged as HDR10"), "{text}");
        assert!(text.contains("Cover picture 1: mjpeg, 300 × 300"), "{text}");
        assert!(text.contains("Audio 1: English commentary, English, AAC (LC), stereo, 48 kHz, 192 kb/s, default"), "{text}");
        assert!(text.contains("Audio 2: Spanish, AC-3, 5.1, 44.1 kHz, 448 kb/s"), "{text}");
        assert!(text.contains("Subtitle 1: English, English, text SRT, default"), "{text}");
        assert!(text.contains("Subtitle 2: Spanish, styled ASS"), "{text}");
        assert!(text.contains("Subtitle 3: Japanese, picture PGS"), "{text}");
        assert!(text.contains("Subtitle 4: French, VobSub, forced"), "{text}");
        assert!(text.contains("Chapters (2)"), "{text}");
        assert!(text.contains("0:00  Opening"), "{text}");
        assert!(text.contains("1:00  Chapter 2"), "{text}");
        assert!(!r.sections.iter().any(|s| s.title.starts_with("Chapters") && s.fold));
        assert!(text.contains("Attachment 1: Arial.ttf (font)"), "{text}");
        assert!(text.contains("Data 1: bin_data"), "{text}");
        assert_eq!(r.angles.as_deref(), Some("Angles: not used in this kind of file"));
        assert!(text.contains("Angles: not used in this kind of file"), "{text}");
        assert_eq!(subtitle_format("subrip"), "text SRT");
        assert_eq!(subtitle_format("ass"), "styled ASS");
        assert_eq!(subtitle_format("hdmv_pgs_subtitle"), "picture PGS");
        assert_eq!(subtitle_format("dvd_subtitle"), "VobSub");
    }

    #[test]
    fn many_chapters_are_folded_and_programs_are_listed() {
        let mut chapters = String::new();
        for i in 0..10 {
            if i > 0 { chapters.push(','); }
            chapters.push_str(&format!(r#"{{"start_time":"{0}","end_time":"{1}","tags":{{"title":"C{0}"}}}}"#, i, i + 1));
        }
        let j = format!(r#"{{"streams":[{{"index":0,"codec_type":"video","codec_name":"h264","width":2,"height":2,"color_transfer":"arib-std-b67"}}],
            "chapters":[{chapters}],
            "programs":[{{"program_num":1,"nb_streams":2,"tags":{{"service_name":"News","service_provider":"BBC"}}}},
                        {{"program_num":2,"nb_streams":1,"tags":{{"service_name":"Weather"}}}}],
            "format":{{"duration":"10","format_name":"mpegts","format_long_name":"MPEG-TS (MPEG-2 Transport Stream)"}}}}"#);
        let r = InfoReport::from_info(&parse_probe_json(&j).unwrap());
        let ch = r.sections.iter().find(|s| s.title == "Chapters (10)").unwrap();
        assert!(ch.fold);
        assert_eq!(ch.lines.len(), 10);
        assert_eq!(r.angles.as_deref(), Some("Programs (2): News (program 1), BBC, 2 streams; Weather (program 2), 1 stream"));
        assert!(r.text().contains("Colour: transfer HLG, flagged as HLG"), "{}", r.text());
        assert_eq!(info_summary(&parse_probe_json(r#"{"streams":[{"index":0,"codec_type":"audio","codec_name":"aac"}],"format":{"duration":"3","format_name":"aac"}}"#).unwrap()), "aac, 0:03, 1 audio track");
    }

    #[test]
    fn report_names_iso_bmff_by_brand_and_notes_a_mismatch() {
        let m = parse_probe_json(r#"{"streams":[{"index":0,"codec_type":"video","codec_name":"h264","width":2,"height":2}],
            "format":{"duration":"5","format_name":"mov,mp4,m4a,3gp,3g2,mj2","format_long_name":"QuickTime / MOV",
                      "tags":{"major_brand":"qt  ","compatible_brands":"qt  isom"}}}"#).unwrap();
        let r = InfoReport::from_info_path(&m, Some(Path::new("holiday.mp4")));
        assert_eq!(r.summary, "QuickTime MOV (brand qt), 0:05, 1 video track");
        assert_eq!(r.general[0], ("Container".into(), "QuickTime MOV (brand qt)".into()));
        assert_eq!(r.general[1], ("Compatible brands".into(), "qt, isom".into()));
        assert_eq!(
            r.notes,
            vec!["This file is named .mp4 but is really a QuickTime MOV file. Some players may not like that. The Remux job with MP4 output rewrites it as a standard MP4 without re-encoding.".to_string()]
        );
        let t = r.text();
        assert!(t.contains("Compatible brands: qt, isom"), "{t}");
        assert!(t.contains("This file is named .mp4 but is really a QuickTime MOV file."), "{t}");
        // a correctly named file is not flagged
        assert!(InfoReport::from_info_path(&m, Some(Path::new("holiday.mov"))).notes.is_empty());
        // no path: no note, but the container is still named by brand
        let r = InfoReport::from_info(&m);
        assert!(r.notes.is_empty());
        assert_eq!(r.general[0].1, "QuickTime MOV (brand qt)");
    }
}

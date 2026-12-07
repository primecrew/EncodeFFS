//! File › Analyze video…: a plain-English description of what is inside a video, from ffprobe
//! alone (nothing is decoded, nothing is written). The optional "Scan to be sure" runs a short
//! `idet` pass to check whether the picture is interlaced. Read-only either way.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::ffmpeg::idet::{self, IdetCounts};
use crate::ffmpeg::probe::{self, MediaInfo, StreamInfo};
use crate::integrity::{
    attachment_lines, bit_depth, channel_text, chapter_lines, codec_label, data_lines, flag_text, fmt_bitrate,
    fmt_clock, hdr_flag, info_general, language_name, named_colour, rate_text, sample_rate_text, subtitle_format, InfoSection,
};

/// One block of the details ("Video 1", "Audio 2", …): a heading and label/value rows.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Block {
    pub heading: String,
    pub rows: Vec<(String, String)>,
}

/// The whole analysis.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Analysis {
    /// Plain-English paragraph at the top.
    pub summary: String,
    /// Container, length, size, overall bitrate (the same rows as the integrity checker).
    pub general: Vec<(String, String)>,
    pub blocks: Vec<Block>,
    /// Chapters, attachments, data streams: one line each, from the integrity checker.
    pub lists: Vec<InfoSection>,
    /// Extension vs brand notes (for example a QuickTime MOV named .mp4).
    pub notes: Vec<String>,
    /// Programs (MPEG-TS) or the "angles are not used" line, as in the integrity checker.
    pub angles: Option<String>,
}

impl Analysis {
    pub fn from_info(info: &MediaInfo, path: Option<&Path>) -> Self {
        let mut a = Analysis { summary: summary(info), general: info_general(info), ..Default::default() };
        if let Some(p) = path {
            if let Some(n) = probe::container_mismatch_note(p, info) {
                a.notes.push(n);
            }
        }
        let videos: Vec<_> = info.of_type("video").filter(|s| !s.attached_pic).collect();
        for (n, s) in videos.iter().enumerate() {
            let heading = if videos.len() == 1 { "Video".to_string() } else { format!("Video {}", n + 1) };
            a.blocks.push(Block { heading, rows: video_rows(s) });
        }
        let audios: Vec<_> = info.of_type("audio").collect();
        for (n, s) in audios.iter().enumerate() {
            let heading = if audios.len() == 1 { "Audio".to_string() } else { format!("Audio {}", n + 1) };
            a.blocks.push(Block { heading, rows: audio_rows(s) });
        }
        let subs: Vec<_> = info.of_type("subtitle").collect();
        for (n, s) in subs.iter().enumerate() {
            let heading = if subs.len() == 1 { "Subtitles".to_string() } else { format!("Subtitles {}", n + 1) };
            a.blocks.push(Block { heading, rows: subtitle_rows(s) });
        }
        a.angles = crate::integrity::angles_line(info);
        let ch = chapter_lines(info);
        a.lists.push(InfoSection { title: format!("Chapters ({})", info.chapters.len()), lines: ch.clone(), fold: ch.len() > 8 });
        let att = attachment_lines(info);
        if !att.is_empty() {
            a.lists.push(InfoSection { title: format!("Attachments ({})", att.len()), lines: att, fold: false });
        }
        let data = data_lines(info);
        if !data.is_empty() {
            a.lists.push(InfoSection { title: format!("Data streams ({})", data.len()), lines: data, fold: false });
        }
        a
    }

    /// The report as plain text, for "Copy report". `scan` is the scan result text when there is one.
    pub fn text(&self, file: Option<&Path>, scan: Option<&str>) -> String {
        let mut o = String::new();
        if let Some(f) = file {
            o.push_str(&format!("{}\n\n", f.display()));
        }
        o.push_str(&self.summary);
        o.push('\n');
        if !self.general.is_empty() {
            o.push('\n');
            for (k, v) in &self.general {
                o.push_str(&format!("{k}: {v}\n"));
            }
        }
        for n in &self.notes {
            o.push_str(n);
            o.push('\n');
        }
        for b in &self.blocks {
            o.push('\n');
            o.push_str(&b.heading);
            o.push('\n');
            for (k, v) in &b.rows {
                o.push_str(&format!("  {k}: {v}\n"));
            }
        }
        if let Some(s) = scan {
            o.push('\n');
            o.push_str("Scan to be sure\n");
            for l in s.lines() {
                o.push_str(&format!("  {l}\n"));
            }
        }
        if let Some(x) = &self.angles {
            o.push('\n');
            o.push_str(x);
            o.push('\n');
        }
        for s in &self.lists {
            o.push('\n');
            o.push_str(&s.title);
            o.push('\n');
            if s.lines.is_empty() {
                o.push_str("  none\n");
            }
            for l in &s.lines {
                o.push_str(&format!("  {l}\n"));
            }
        }
        o
    }
}

// ---------------------------------------------------------------------------------------------
// Scan type as the file claims it

/// What the file says about interlacing (`field_order`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Claimed {
    Progressive,
    /// Interlaced, top field first (`tt`, `tb`).
    TopFirst,
    /// Interlaced, bottom field first (`bb`, `bt`).
    BottomFirst,
    Unknown,
}

pub fn claimed_scan(field_order: Option<&str>) -> Claimed {
    match field_order.map(|f| f.trim().to_ascii_lowercase()).as_deref() {
        Some("progressive") => Claimed::Progressive,
        Some("tt") | Some("tb") => Claimed::TopFirst,
        Some("bb") | Some("bt") => Claimed::BottomFirst,
        _ => Claimed::Unknown,
    }
}

impl Claimed {
    /// "progressive", "interlaced (top field first)", …
    pub fn words(self) -> &'static str {
        match self {
            Claimed::Progressive => "progressive",
            Claimed::TopFirst => "interlaced (top field first)",
            Claimed::BottomFirst => "interlaced (bottom field first)",
            Claimed::Unknown => "not stated",
        }
    }
    pub fn is_interlaced(self) -> bool {
        matches!(self, Claimed::TopFirst | Claimed::BottomFirst)
    }
}

// ---------------------------------------------------------------------------------------------
// Plain-English summary

fn count_word(n: usize) -> String {
    match n {
        1 => "one".into(),
        2 => "two".into(),
        3 => "three".into(),
        4 => "four".into(),
        5 => "five".into(),
        6 => "six".into(),
        7 => "seven".into(),
        8 => "eight".into(),
        9 => "nine".into(),
        10 => "ten".into(),
        n => n.to_string(),
    }
}

fn an(next: &str) -> &'static str {
    let w = next.trim().to_ascii_lowercase();
    // words that start with a vowel sound although written with a consonant:
    // "an MP4", "an MKV", "an AVI", "an 8-second", "an 11-second", "an 18-second"
    let digits: String = w.chars().take_while(|c| c.is_ascii_digit()).collect();
    if !digits.is_empty() {
        let n: u64 = digits.parse().unwrap_or(0);
        return if digits.starts_with('8') || n == 11 || n == 18 { "an" } else { "a" };
    }
    for p in ["mp", "mkv", "avi", "mpeg", "m4"] {
        if w.starts_with(p) {
            return "an";
        }
    }
    match w.chars().next() {
        Some('a' | 'e' | 'i' | 'o' | 'u') => "an",
        _ => "a",
    }
}

/// "7-minute 11-second", "1-hour 2-minute", "45-second".
pub fn duration_adjective(secs: f64) -> String {
    let t = secs.max(0.0).round() as u64;
    let (h, m, s) = (t / 3600, t / 60 % 60, t % 60);
    let mut parts = Vec::new();
    if h > 0 {
        parts.push(format!("{h}-hour"));
    }
    if m > 0 {
        parts.push(format!("{m}-minute"));
    }
    if s > 0 || parts.is_empty() {
        parts.push(format!("{s}-second"));
    }
    parts.join(" ")
}

/// Short, everyday container name: "MKV", "MP4", "QuickTime MOV", "AVI".
pub fn container_words(info: &MediaInfo) -> String {
    if let Some(s) = probe::isobmff_short(info) {
        return s;
    }
    let short = probe::container_label_short(info);
    match short.as_str() {
        "Matroska" => "MKV".into(),
        "MPEG-TS" => "MPEG transport stream".into(),
        _ => short,
    }
}

/// Everyday codec name for the summary.
fn codec_words(s: &StreamInfo) -> String {
    let n = s.codec_name.as_str();
    match n {
        "dvvideo" => "DV".into(),
        "h264" => "H.264".into(),
        "hevc" => "HEVC".into(),
        "mpeg2video" => "MPEG-2".into(),
        "mpeg4" => "MPEG-4".into(),
        "vc1" => "VC-1".into(),
        "theora" => "Theora".into(),
        "pcm_s16le" | "pcm_s16be" | "pcm_s24le" | "pcm_s24be" | "pcm_s32le" | "pcm_s32be" | "pcm_u8" | "pcm_f32le" | "pcm_f64le" | "pcm_s24le_planar" | "pcm_dvd" | "pcm_bluray" => "PCM".into(),
        "aac" => "AAC".into(),
        "ac3" => "AC-3".into(),
        "eac3" => "E-AC-3".into(),
        "dts" | "dca" => "DTS".into(),
        "truehd" => "TrueHD".into(),
        "flac" => "FLAC".into(),
        "alac" => "ALAC".into(),
        "mp3" => "MP3".into(),
        "mp2" => "MP2".into(),
        "opus" => "Opus".into(),
        "vorbis" => "Vorbis".into(),
        "wmav2" | "wmav1" | "wmapro" => "WMA".into(),
        "" => "unknown-format".into(),
        other => other.to_uppercase(),
    }
}

/// "4:3", "16:9", "1.85:1" style words for a display aspect ratio.
fn dar_words(dar: (u32, u32)) -> Option<String> {
    let (n, d) = dar;
    if n == 0 || d == 0 {
        return None;
    }
    let r = n as f64 / d as f64;
    let close = |a: f64, b: f64| (a - b).abs() / b < 0.02;
    if close(r, 16.0 / 9.0) {
        Some("widescreen (16:9)".into())
    } else if close(r, 4.0 / 3.0) {
        Some("standard (4:3)".into())
    } else if close(r, 2.35) || close(r, 2.39) || close(r, 2.40) {
        Some(format!("cinemascope ({n}:{d})"))
    } else {
        Some(format!("{n}:{d}"))
    }
}

/// Display aspect ratio: ffprobe's DAR, else computed from size and SAR.
pub fn display_aspect(s: &StreamInfo) -> Option<(u32, u32)> {
    if let Some(d) = s.dar.filter(|(n, d)| *n > 0 && *d > 0) {
        return Some(d);
    }
    let (w, h) = (s.width?, s.height?);
    let (sn, sd) = s.sar.filter(|(n, d)| *n > 0 && *d > 0).unwrap_or((1, 1));
    let (mut n, mut d) = (w as u64 * sn as u64, h as u64 * sd as u64);
    let g = gcd(n, d);
    n /= g;
    d /= g;
    Some((n as u32, d as u32))
}

fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 {
        a.max(1)
    } else {
        gcd(b, a % b)
    }
}

/// Variable frame rate when `r_frame_rate` and `avg_frame_rate` differ by more than 1 %.
pub fn is_vfr(s: &StreamInfo) -> bool {
    match (s.r_fps, s.avg_fps) {
        (Some(r), Some(a)) if r > 0.0 && a > 0.0 => (r - a).abs() / r.max(a) > 0.01,
        _ => false,
    }
}

fn fps_words(f: f64) -> String {
    format!("{} fps", rate_text((f * 100.0).round() / 100.0))
}

fn join_and(items: &[String]) -> String {
    match items.len() {
        0 => String::new(),
        1 => items[0].clone(),
        2 => format!("{} and {}", items[0], items[1]),
        n => format!("{}, and {}", items[..n - 1].join(", "), items[n - 1]),
    }
}

/// "one stereo 32 kHz PCM" / "one 5.1 English AC-3"
fn audio_phrase(s: &StreamInfo) -> String {
    let mut p = Vec::new();
    if let Some(c) = channel_text(s) {
        p.push(c);
    }
    if let Some(r) = s.sample_rate.filter(|r| *r > 0) {
        p.push(sample_rate_text(r));
    }
    if let Some(l) = language_name(s.language.as_deref()) {
        p.push(l);
    }
    p.push(codec_words(s));
    p.join(" ")
}

/// The plain-English paragraph, for example
/// "A 7-minute 11-second MKV with one DV video track, 720×480 widescreen (16:9) at 29.97 fps,
/// interlaced (bottom field first), and one stereo 32 kHz PCM audio track. 8 chapters, no subtitles."
pub fn summary(info: &MediaInfo) -> String {
    let container = container_words(info);
    let dur = info.any_duration();
    let head = match dur {
        Some(d) => {
            let adj = duration_adjective(d);
            format!("{} {adj} {container}", capitalize(an(&adj)))
        }
        None => format!("{} {container}", capitalize(an(&container))),
    };
    let videos: Vec<_> = info.of_type("video").filter(|s| !s.attached_pic).collect();
    let audios: Vec<_> = info.of_type("audio").collect();
    let mut with: Vec<String> = Vec::new();
    if !videos.is_empty() {
        let mut v = format!("{} {} video track{}", count_word(videos.len()), codec_words_common(&videos), plural(videos.len()));
        if videos.len() == 1 {
            let s = videos[0];
            let mut bits = Vec::new();
            if let (Some(w), Some(h)) = (s.width, s.height) {
                let mut size = format!("{w}×{h}");
                if let Some(d) = display_aspect(s).and_then(dar_words) {
                    if d.contains('(') {
                        size.push(' ');
                        size.push_str(&d);
                    } else {
                        size.push_str(&format!(" ({d})"));
                    }
                }
                bits.push(size);
            }
            if let Some(f) = s.avg_fps.or(s.fps).filter(|f| *f > 0.0) {
                if is_vfr(s) {
                    bits.push(format!("a variable frame rate (about {} on average)", fps_words(f)));
                } else {
                    bits.push(format!("at {}", fps_words(f)));
                }
            }
            let scan = claimed_scan(s.field_order.as_deref());
            if scan != Claimed::Unknown {
                bits.push(scan.words().to_string());
            }
            if let Some(h) = hdr_flag(s) {
                bits.push(format!("{h} (high dynamic range)"));
            }
            if let Some(r) = s.rotation {
                bits.push(format!("rotated {}°", rotation_degrees(r)));
            }
            if !bits.is_empty() {
                v.push_str(", ");
                v.push_str(&bits.join(", "));
            }
        }
        with.push(v);
    }
    if !audios.is_empty() {
        if audios.len() == 1 {
            with.push(format!("one {} audio track", audio_phrase(audios[0])));
        } else {
            let phrases: Vec<String> = audios.iter().map(|a| audio_phrase(a)).collect();
            let same = phrases.iter().all(|p| *p == phrases[0]);
            if same {
                with.push(format!("{} {} audio tracks", count_word(audios.len()), phrases[0]));
            } else {
                with.push(format!("{} audio tracks ({})", count_word(audios.len()), phrases.join("; ")));
            }
        }
    }
    let mut first = head;
    if with.is_empty() {
        if info.of_type("video").any(|s| s.attached_pic) {
            first.push_str(" with a cover picture only");
        } else {
            first.push_str(" with no video or audio tracks");
        }
    } else {
        first.push_str(" with ");
        if with.len() == 2 && with[0].contains(',') {
            // the video part already has commas: "…, interlaced (bottom field first), and one stereo …"
            first.push_str(&format!("{}, and {}", with[0], with[1]));
        } else {
            first.push_str(&join_and(&with));
        }
    }
    first.push('.');

    let subs = info.of_type("subtitle").count();
    let ch = info.chapters.len();
    let mut tail = Vec::new();
    tail.push(match ch {
        0 => "No chapters".to_string(),
        1 => "1 chapter".to_string(),
        n => format!("{n} chapters"),
    });
    tail.push(match subs {
        0 => "no subtitles".to_string(),
        1 => "1 subtitle track".to_string(),
        n => format!("{n} subtitle tracks"),
    });
    let att = info.of_type("attachment").count();
    if att > 0 {
        tail.push(if att == 1 { "1 attachment".into() } else { format!("{att} attachments") });
    }
    format!("{first} {}.", tail.join(", "))
}

fn plural(n: usize) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// Codec word shared by all video tracks, or nothing when they differ.
fn codec_words_common(videos: &[&StreamInfo]) -> String {
    let first = codec_words(videos[0]);
    if videos.iter().all(|v| codec_words(v) == first) {
        first
    } else {
        String::new()
    }
    .trim()
    .to_string()
}

fn rotation_degrees(r: f64) -> i64 {
    r.round().rem_euclid(360.0) as i64
}

// ---------------------------------------------------------------------------------------------
// Details

fn level_words(codec: &str, level: i64) -> Option<String> {
    match codec {
        "h264" => Some(format!("{:.1}", level as f64 / 10.0)),
        "hevc" => Some(format!("{:.1}", level as f64 / 30.0)),
        "mpeg2video" => match level {
            4 => Some("High".into()),
            6 => Some("High 1440".into()),
            8 => Some("Main".into()),
            10 => Some("Low".into()),
            _ => None,
        },
        "mpeg4" => Some(level.to_string()),
        "vp9" | "av1" => {
            // VP9/AV1 levels are coded as major*10+minor (31 = 3.1)
            if level >= 10 {
                Some(format!("{}.{}", level / 10, level % 10))
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Chroma subsampling from the pixel format name.
pub fn chroma_words(pix_fmt: &str) -> Option<&'static str> {
    let p = pix_fmt.to_ascii_lowercase();
    if p.starts_with("gray") || p.starts_with("ya") && !p.starts_with("yuv") {
        return Some("none (black and white)");
    }
    if p.starts_with("rgb") || p.starts_with("bgr") || p.starts_with("gbr") || p.starts_with("argb") || p.starts_with("rgba") || p.starts_with("0rgb") {
        return Some("none (RGB, full colour per pixel)");
    }
    for (pat, w) in [("420", "4:2:0"), ("422", "4:2:2"), ("444", "4:4:4"), ("411", "4:1:1"), ("440", "4:4:0"), ("410", "4:1:0")] {
        if p.contains(pat) {
            return Some(w);
        }
    }
    if p.starts_with("nv12") || p.starts_with("nv21") || p.starts_with("p010") || p.starts_with("p012") || p.starts_with("p016") {
        return Some("4:2:0");
    }
    if p.starts_with("nv16") || p.starts_with("p210") || p.starts_with("p216") {
        return Some("4:2:2");
    }
    None
}

fn aspect_text(a: (u32, u32)) -> String {
    format!("{}:{}", a.0, a.1)
}

fn video_rows(s: &StreamInfo) -> Vec<(String, String)> {
    let mut r: Vec<(String, String)> = Vec::new();
    let profile = s.profile.as_deref().map(str::trim).filter(|p| !p.is_empty() && !p.eq_ignore_ascii_case("unknown"));
    let mut codec = if s.codec_name == "dvvideo" {
        match profile {
            Some(p) => format!("DV ({p})"),
            None => "DV".into(),
        }
    } else {
        let base = codec_label(&s.codec_name, None);
        match profile {
            // "H.265 (HEVC)" already has brackets: add the profile with a comma instead of more brackets
            Some(p) if base.ends_with(')') => format!("{base}, {p} profile"),
            Some(p) => format!("{base} ({p})"),
            None => base,
        }
    };
    if let Some(l) = s.level.and_then(|l| level_words(&s.codec_name, l)) {
        codec.push_str(&format!(", level {l}"));
    }
    r.push(("Codec".into(), codec));
    if let (Some(w), Some(h)) = (s.width, s.height) {
        r.push(("Resolution".into(), format!("{w} × {h} pixels")));
    }
    let sar = s.sar.filter(|(n, d)| *n > 0 && *d > 0);
    let dar = display_aspect(s);
    match (sar, dar) {
        (Some(sar), Some(dar)) => {
            let shape = if sar == (1, 1) { "square pixels" } else { "non-square pixels" };
            let dw = match dar_words(dar) {
                Some(d) if d.starts_with("widescreen") => "; shown as 16:9 widescreen".to_string(),
                Some(d) if d.starts_with("standard") => "; shown as 4:3".to_string(),
                Some(d) if d.starts_with("cinemascope") => format!("; shown as {}", d.replace("cinemascope (", "cinemascope ").replace(')', "")),
                Some(d) => format!("; shown as {d}"),
                None => String::new(),
            };
            r.push(("Pixel / display shape".into(), format!("SAR {}, DAR {} ({shape}{dw})", aspect_text(sar), aspect_text(dar))));
        }
        (None, Some(dar)) => r.push(("Display shape".into(), format!("DAR {}", aspect_text(dar)))),
        _ => {}
    }
    let shown = s.avg_fps.or(s.fps).filter(|f| *f > 0.0);
    if let Some(f) = shown {
        let mut t = fps_words(f);
        if is_vfr(s) {
            if let Some(rf) = s.r_fps {
                t = format!("{t} on average. Variable frame rate: the timestamps allow up to {}, so frames are not evenly spaced.", fps_words(rf));
            } else {
                t.push_str(" (variable frame rate)");
            }
        } else {
            t.push_str(" (constant)");
        }
        r.push(("Frame rate".into(), t));
    }
    let depth = bit_depth(s);
    if let Some(p) = s.pix_fmt.as_deref().filter(|p| !p.is_empty()) {
        let mut t = match depth {
            Some(d) => format!("{d}-bit {p}"),
            None => p.to_string(),
        };
        if let Some(c) = chroma_words(p) {
            t.push_str(&format!(", chroma {c}"));
        }
        r.push(("Pixel format".into(), t));
    } else if let Some(d) = depth {
        r.push(("Bit depth".into(), format!("{d}-bit")));
    }
    let mut colour = Vec::new();
    match s.color_range.as_deref().map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("tv") | Some("limited") => colour.push("limited range (TV)".to_string()),
        Some("pc") | Some("full") => colour.push("full range (PC)".to_string()),
        _ => {}
    }
    if let Some(p) = named_colour(s.color_primaries.as_deref(), false) {
        colour.push(format!("primaries {p}"));
    }
    if let Some(t) = named_colour(s.color_transfer.as_deref(), true) {
        colour.push(format!("transfer {t}"));
    }
    if let Some(m) = named_colour(s.color_space.as_deref(), false) {
        let m = match m.as_str() {
            "bt2020nc" => "BT.2020 (non-constant luminance)".to_string(),
            "bt2020c" => "BT.2020 (constant luminance)".to_string(),
            _ => m,
        };
        colour.push(format!("matrix {m}"));
    }
    if let Some(h) = hdr_flag(s) {
        colour.push(format!("HDR: {h} (high dynamic range)"));
    }
    if !colour.is_empty() {
        r.push(("Colour".into(), colour.join(", ")));
    }
    let scan = claimed_scan(s.field_order.as_deref());
    let scan_text = match scan {
        Claimed::Unknown => "not stated in the file. Use \"Scan to be sure\" to check.".to_string(),
        c => format!("{}, as the file says. Files sometimes say this wrongly; use \"Scan to be sure\" to check.", c.words()),
    };
    r.push(("Scan type".into(), scan_text));
    if let Some(b) = s.bit_rate.filter(|b| *b > 0) {
        r.push(("Bitrate".into(), fmt_bitrate(b)));
    }
    if let Some(rot) = s.rotation {
        let d = rotation_degrees(rot);
        let how = match d {
            90 | 270 => "players turn the picture sideways when showing it, so a sideways recording is shown upright",
            180 => "players turn the picture upside down when showing it",
            _ => "players turn the picture when showing it",
        };
        r.push(("Rotation".into(), format!("{d}° ({how})")));
    }
    if let Some(l) = language_name(s.language.as_deref()) {
        r.push(("Language".into(), l));
    }
    if let Some(t) = s.title.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        r.push(("Title".into(), t.to_string()));
    }
    let f = flag_text(s);
    if !f.is_empty() {
        r.push(("Flags".into(), f));
    }
    r
}

/// Audio bit depth: ffprobe's bits_per_sample, else from the PCM codec name.
pub fn audio_bit_depth(s: &StreamInfo) -> Option<u32> {
    if let Some(b) = s.bits_per_sample.filter(|b| *b > 0) {
        return Some(b);
    }
    let n = s.codec_name.as_str();
    if !n.starts_with("pcm_") {
        return None;
    }
    for (pat, b) in [("u8", 8), ("s16", 16), ("s24", 24), ("s32", 32), ("f32", 32), ("f64", 64)] {
        if n.contains(pat) {
            return Some(b);
        }
    }
    None
}

fn audio_rows(s: &StreamInfo) -> Vec<(String, String)> {
    let mut r = Vec::new();
    r.push(("Codec".into(), codec_label(&s.codec_name, s.profile.as_deref())));
    match (channel_text(s), s.channels) {
        (Some(l), Some(n)) if !l.contains("channel") => r.push(("Channels".into(), format!("{l} ({n})"))),
        (Some(l), _) => r.push(("Channels".into(), l)),
        (None, Some(n)) => r.push(("Channels".into(), n.to_string())),
        _ => {}
    }
    if let Some(sr) = s.sample_rate.filter(|r| *r > 0) {
        r.push(("Sample rate".into(), format!("{} ({sr} Hz)", sample_rate_text(sr))));
    }
    if let Some(b) = audio_bit_depth(s) {
        r.push(("Bit depth".into(), format!("{b}-bit")));
    }
    if let Some(b) = s.bit_rate.filter(|b| *b > 0) {
        r.push(("Bitrate".into(), fmt_bitrate(b)));
    }
    if let Some(l) = language_name(s.language.as_deref()) {
        r.push(("Language".into(), l));
    }
    if let Some(t) = s.title.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        r.push(("Title".into(), t.to_string()));
    }
    r.push(("Default".into(), if s.default { "yes".into() } else { "no".into() }));
    r
}

/// Text or picture subtitles, in plain words.
pub fn subtitle_kind_words(codec: &str) -> &'static str {
    match codec {
        "hdmv_pgs_subtitle" | "dvd_subtitle" | "dvb_subtitle" | "xsub" => "picture (images of text)",
        "eia_608" | "cc_dec" => "closed captions",
        "" => "unknown",
        _ => "text",
    }
}

fn subtitle_rows(s: &StreamInfo) -> Vec<(String, String)> {
    let mut r = Vec::new();
    r.push(("Format".into(), subtitle_format(&s.codec_name)));
    r.push(("Kind".into(), subtitle_kind_words(&s.codec_name).into()));
    if let Some(l) = language_name(s.language.as_deref()) {
        r.push(("Language".into(), l));
    }
    if let Some(t) = s.title.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        r.push(("Title".into(), t.to_string()));
    }
    let f = flag_text(s);
    if !f.is_empty() {
        r.push(("Flags".into(), f));
    }
    r
}

// ---------------------------------------------------------------------------------------------
// "Scan to be sure": a short idet pass

/// Frames to decode for the scan.
pub const SCAN_FRAMES: u32 = 500;

/// Where the scan starts (seconds): a bit into the file, so a black or still opening does not
/// fool it. 10 % in, between 2 and 60 seconds; the start for files shorter than 20 seconds.
pub fn scan_start(duration: Option<f64>) -> f64 {
    let Some(d) = duration.filter(|d| *d > 20.0) else { return 0.0 };
    (d * 0.10).clamp(2.0, 60.0).min(d - 10.0).max(0.0)
}

pub fn scan_args(file: &Path, start: f64, frames: u32) -> Vec<String> {
    let mut a: Vec<String> = vec!["-hide_banner".into(), "-nostdin".into()];
    if start > 0.0 {
        a.push("-ss".into());
        a.push(format!("{start:.3}"));
    }
    a.extend(["-i".into(), file.to_string_lossy().into_owned()]);
    a.extend(["-map".into(), "0:V:0".into(), "-vf".into(), "idet".into(), "-frames:v".into(), frames.to_string()]);
    a.extend(["-an".into(), "-sn".into(), "-dn".into(), "-f".into(), "null".into(), "-".into()]);
    a
}

/// The scan's verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanVerdict {
    Progressive,
    TopFirst,
    BottomFirst,
    Unclear,
}

pub fn scan_verdict(c: IdetCounts) -> ScanVerdict {
    let inter = c.tff + c.bff;
    let total = inter + c.progressive + c.undetermined;
    if total < 20 {
        return ScanVerdict::Unclear;
    }
    if inter >= 20 && inter * 10 >= total * 6 {
        // one field order clearly ahead of the other
        if c.tff >= c.bff * 2 && c.tff > c.bff {
            return ScanVerdict::TopFirst;
        }
        if c.bff >= c.tff * 2 && c.bff > c.tff {
            return ScanVerdict::BottomFirst;
        }
        return ScanVerdict::Unclear;
    }
    if c.progressive >= 20 && c.progressive * 10 >= total * 6 {
        return ScanVerdict::Progressive;
    }
    ScanVerdict::Unclear
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScanResult {
    pub verdict: ScanVerdict,
    pub counts: Option<IdetCounts>,
    pub start: f64,
    pub cancelled: bool,
    pub error: Option<String>,
}

impl ScanResult {
    /// Plain words for the verdict, and a note when it disagrees with what the file claims.
    pub fn words(&self, claimed: Claimed) -> String {
        if self.cancelled {
            return "The scan was cancelled.".into();
        }
        if let Some(e) = &self.error {
            return format!("The scan could not be done: {e}");
        }
        let head = match self.verdict {
            ScanVerdict::Progressive => "Looks progressive.",
            ScanVerdict::TopFirst => "Looks interlaced, top field first.",
            ScanVerdict::BottomFirst => "Looks interlaced, bottom field first.",
            ScanVerdict::Unclear => "Couldn't tell for sure.",
        };
        let mut out = String::from(head);
        let scanned_inter = matches!(self.verdict, ScanVerdict::TopFirst | ScanVerdict::BottomFirst);
        let note = match (claimed, self.verdict) {
            (_, ScanVerdict::Unclear) => None,
            (Claimed::Unknown, _) => None,
            (Claimed::Progressive, v) if scanned_inter => Some(format!("The file says it is progressive, but the scan found {}. Trust the scan.", match v {
                ScanVerdict::TopFirst => "interlaced video, top field first",
                _ => "interlaced video, bottom field first",
            })),
            (c, ScanVerdict::Progressive) if c.is_interlaced() => Some(format!("The file says it is {}, but the scan found progressive video. Trust the scan.", c.words())),
            (Claimed::TopFirst, ScanVerdict::BottomFirst) => Some("The file says top field first, but the scan found bottom field first.".into()),
            (Claimed::BottomFirst, ScanVerdict::TopFirst) => Some("The file says bottom field first, but the scan found top field first.".into()),
            _ => None,
        };
        if let Some(n) = note {
            out.push(' ');
            out.push_str(&n);
        } else if self.verdict != ScanVerdict::Unclear && claimed != Claimed::Unknown {
            out.push_str(" This matches what the file says.");
        } else if self.verdict == ScanVerdict::Unclear {
            out.push_str(" The sampled frames did not clearly look interlaced or progressive (for example a still or very dark scene).");
        }
        if let Some(c) = self.counts {
            out.push_str(&format!(
                "\nFrames read{}: top field first {}, bottom field first {}, progressive {}, undetermined {}.",
                if self.start > 0.0 { format!(" starting at {}", fmt_clock(self.start)) } else { String::new() },
                c.tff,
                c.bff,
                c.progressive,
                c.undetermined
            ));
        }
        out
    }
}

/// Run the short idet scan; stops early (and kills ffmpeg) when `cancel` is set.
pub fn run_scan(ffmpeg: &Path, file: &Path, duration: Option<f64>, cancel: &Arc<AtomicBool>) -> ScanResult {
    use std::io::Read;
    use std::process::Stdio;
    let start = scan_start(duration);
    let mut res = ScanResult { verdict: ScanVerdict::Unclear, counts: None, start, cancelled: false, error: None };
    let mut child = match crate::ffmpeg::hidden_command(ffmpeg)
        .args(scan_args(file, start, SCAN_FRAMES))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            res.error = Some(format!("could not start FFmpeg ({}): {e}", ffmpeg.display()));
            return res;
        }
    };
    let stderr = child.stderr.take();
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut e) = stderr {
            let _ = e.read_to_end(&mut buf);
        }
        buf
    });
    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            res.cancelled = true;
            let _ = reader.join();
            return res;
        }
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(80)),
            Err(e) => {
                res.error = Some(e.to_string());
                break;
            }
        }
    }
    let err = String::from_utf8_lossy(&reader.join().unwrap_or_default()).into_owned();
    match idet::parse_idet(&err) {
        Some(c) => {
            res.counts = Some(c);
            res.verdict = scan_verdict(c);
        }
        None => {
            if res.error.is_none() {
                let last = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("no result").trim().to_string();
                res.error = Some(last);
            }
        }
    }
    res
}

/// Find ffmpeg next to ffprobe.
pub fn ffmpeg_for(ffprobe: &Path) -> Option<PathBuf> {
    idet::ffmpeg_sibling(ffprobe)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> MediaInfo {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/analyze").join(name);
        let json = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        probe::parse_probe_json(&json).unwrap()
    }

    fn row<'a>(a: &'a Analysis, block: &str, key: &str) -> &'a str {
        let b = a.blocks.iter().find(|b| b.heading == block).unwrap_or_else(|| panic!("no block {block}"));
        b.rows.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str()).unwrap_or_else(|| panic!("no row {key} in {block}"))
    }

    #[test]
    fn dv_interlaced_bff() {
        let info = fixture("dv_bff.json");
        let a = Analysis::from_info(&info, None);
        println!("{}", a.text(None, None));
        assert!(a.summary.starts_with("A 1-minute MKV with one DV video track, 720×480"), "{}", a.summary);
        assert!(a.summary.contains("interlaced (bottom field first)"), "{}", a.summary);
        assert!(a.summary.contains("one stereo 32 kHz PCM audio track"), "{}", a.summary);
        assert!(a.summary.ends_with("No chapters, no subtitles."), "{}", a.summary);
        assert_eq!(row(&a, "Video", "Scan type").split('.').next().unwrap(), "interlaced (bottom field first), as the file says");
        assert!(row(&a, "Video", "Pixel format").contains("chroma 4:1:1"), "{}", row(&a, "Video", "Pixel format"));
        assert_eq!(row(&a, "Audio", "Bit depth"), "16-bit");
        assert_eq!(row(&a, "Audio", "Sample rate"), "32 kHz (32000 Hz)");
    }

    #[test]
    fn vfr_phone_video() {
        let info = fixture("vfr_phone.json");
        let a = Analysis::from_info(&info, None);
        println!("{}", a.text(None, None));
        assert!(a.summary.contains("variable frame rate"), "{}", a.summary);
        assert!(a.summary.contains("progressive"), "{}", a.summary);
        assert!(row(&a, "Video", "Frame rate").contains("Variable frame rate"), "{}", row(&a, "Video", "Frame rate"));
        assert!(row(&a, "Video", "Codec").contains("level 4.0"), "{}", row(&a, "Video", "Codec"));
        assert!(a.summary.contains("no audio") || a.summary.contains("MP4 with one H.264 video track"), "{}", a.summary);
    }

    #[test]
    fn hdr10_hevc() {
        let info = fixture("hdr10_hevc.json");
        let a = Analysis::from_info(&info, None);
        println!("{}", a.text(None, None));
        assert!(a.summary.contains("HDR10 (high dynamic range)"), "{}", a.summary);
        let c = row(&a, "Video", "Colour");
        assert!(c.contains("HDR: HDR10"), "{c}");
        assert!(c.contains("BT.2020"), "{c}");
        assert!(row(&a, "Video", "Pixel format").starts_with("10-bit yuv420p10le, chroma 4:2:0"), "{}", row(&a, "Video", "Pixel format"));
        assert!(row(&a, "Video", "Codec").contains("level 4.0"), "{}", row(&a, "Video", "Codec"));
    }

    #[test]
    fn multi_audio_mkv_with_subs() {
        let info = fixture("multi_audio_subs.json");
        let a = Analysis::from_info(&info, None);
        println!("{}", a.text(None, None));
        assert!(a.summary.contains("two audio tracks (mono 48 kHz English AC-3; 5.1 48 kHz French AC-3)"), "{}", a.summary);
        assert!(a.summary.ends_with("8 chapters, 1 subtitle track."), "{}", a.summary);
        assert_eq!(row(&a, "Audio 1", "Default"), "yes");
        assert_eq!(row(&a, "Audio 2", "Default"), "no");
        assert_eq!(row(&a, "Audio 2", "Title"), "Commentary");
        assert_eq!(row(&a, "Subtitles", "Kind"), "text");
        assert_eq!(row(&a, "Subtitles", "Language"), "English");
        let ch = a.lists.iter().find(|s| s.title.starts_with("Chapters")).unwrap();
        assert_eq!(ch.title, "Chapters (8)");
    }

    #[test]
    fn duration_words() {
        assert_eq!(duration_adjective(431.0), "7-minute 11-second");
        assert_eq!(duration_adjective(3723.0), "1-hour 2-minute 3-second");
        assert_eq!(duration_adjective(45.0), "45-second");
        assert_eq!(an("8-second"), "an");
        assert_eq!(an("7-minute"), "a");
        assert_eq!(an("MP4"), "an");
        assert_eq!(an("MKV"), "an");
    }

    #[test]
    fn idet_results_in_plain_words() {
        let c = |tff, bff, p, u| IdetCounts { tff, bff, progressive: p, undetermined: u };
        assert_eq!(scan_verdict(c(0, 500, 0, 0)), ScanVerdict::BottomFirst);
        assert_eq!(scan_verdict(c(480, 3, 10, 5)), ScanVerdict::TopFirst);
        assert_eq!(scan_verdict(c(2, 1, 480, 10)), ScanVerdict::Progressive);
        assert_eq!(scan_verdict(c(150, 140, 100, 110)), ScanVerdict::Unclear);
        assert_eq!(scan_verdict(c(200, 190, 5, 0)), ScanVerdict::Unclear);
        assert_eq!(scan_verdict(c(0, 0, 0, 0)), ScanVerdict::Unclear);
        let r = ScanResult { verdict: ScanVerdict::BottomFirst, counts: Some(c(0, 500, 0, 0)), start: 6.0, cancelled: false, error: None };
        let w = r.words(Claimed::Progressive);
        assert!(w.starts_with("Looks interlaced, bottom field first. The file says it is progressive, but the scan found interlaced video, bottom field first."), "{w}");
        let w = r.words(Claimed::BottomFirst);
        assert!(w.contains("This matches what the file says."), "{w}");
        let p = ScanResult { verdict: ScanVerdict::Progressive, counts: Some(c(2, 1, 480, 10)), start: 0.0, cancelled: false, error: None };
        assert!(p.words(Claimed::TopFirst).contains("The file says it is interlaced (top field first), but the scan found progressive video."), "{}", p.words(Claimed::TopFirst));
        let x = ScanResult { cancelled: true, ..p.clone() };
        assert_eq!(x.words(Claimed::Unknown), "The scan was cancelled.");
    }

    #[test]
    fn scan_starts_a_bit_in() {
        assert_eq!(scan_start(Some(5.0)), 0.0);
        assert_eq!(scan_start(Some(60.0)), 6.0);
        assert_eq!(scan_start(Some(7200.0)), 60.0);
        assert_eq!(scan_start(None), 0.0);
        let a = scan_args(Path::new("v.mkv"), 6.0, 500);
        let i = a.iter().position(|x| x == "-ss").unwrap();
        assert!(i < a.iter().position(|x| x == "-i").unwrap());
        assert!(a.windows(2).any(|w| w[0] == "-frames:v" && w[1] == "500"));
    }
}

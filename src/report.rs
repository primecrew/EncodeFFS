//! "Analyze Video" preset: a detailed, easy-to-read report on one video, from ffprobe plus a
//! short idet frame scan (nothing is written unless the user saves the report). Read-only.

use std::path::Path;

use crate::analyze::{self, Claimed, ScanResult, ScanVerdict};
use crate::cmd::common::{detect_range, ColorRange, DetectedRange};
use crate::ffmpeg::probe::{container_label, MediaInfo, StreamInfo};
use crate::integrity::{
    bit_depth, channel_text, codec_label, flag_text, fmt_bitrate, fmt_bytes, fmt_clock, hdr_flag, language_name, named_colour,
    sample_rate_text, subtitle_format,
};

/// How a note should stand out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Plain fact.
    Info,
    /// Worth knowing (interlaced, full range, variable frame rate …).
    Note,
    /// Good news (progressive …).
    Good,
}

/// One block of the report: a heading and label / value rows.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Section {
    pub heading: String,
    pub rows: Vec<(String, String)>,
}

/// The whole report.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VideoReport {
    pub file_name: String,
    pub overview: Vec<(String, String)>,
    pub notes: Vec<(Tone, String)>,
    pub video: Vec<Section>,
    pub audio: Vec<Section>,
    pub audio_count: usize,
    pub subtitles: Vec<Section>,
    pub subtitle_count: usize,
    pub chapters: Vec<String>,
    /// Cover art, attachments (fonts) and data streams, one line each.
    pub other: Vec<String>,
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// "1 video · 2 audio · 1 subtitle · 12 chapters"
pub fn stream_summary(info: &MediaInfo) -> String {
    let v = info.streams.iter().filter(|s| s.codec_type == "video" && !s.attached_pic).count();
    let pics = info.streams.iter().filter(|s| s.codec_type == "video" && s.attached_pic).count();
    let a = info.audio_count();
    let sub = info.of_type("subtitle").count();
    let mut parts = vec![format!("{v} video"), format!("{a} audio"), plural(sub, "subtitle", "subtitles"), plural(info.chapters.len(), "chapter", "chapters")];
    if pics > 0 {
        parts.push(format!("{pics} cover art"));
    }
    parts.join(" · ")
}

/// Level as people write it: H.264 40 = 4.0, HEVC 120 = 4.0, VP9 / AV1 31 = 3.1.
pub fn level_words(codec: &str, level: i64) -> Option<String> {
    if level <= 0 {
        return None;
    }
    match codec {
        "h264" => Some(format!("{:.1}", level as f64 / 10.0)),
        "hevc" | "h265" => Some(format!("{:.1}", level as f64 / 30.0)),
        "vp9" | "av1" => (level >= 10).then(|| format!("{}.{}", level / 10, level % 10)),
        _ => None,
    }
}

fn fps_text(f: f64) -> String {
    let r = (f * 1000.0).round() / 1000.0;
    if (r - r.round()).abs() < 1e-9 {
        format!("{}", r.round() as i64)
    } else {
        format!("{r}")
    }
}

/// What the file's own metadata says about interlacing and field order.
pub fn field_order_words(field_order: Option<&str>) -> String {
    let raw = field_order.map(str::trim).filter(|f| !f.is_empty() && !f.eq_ignore_ascii_case("unknown"));
    match (analyze::claimed_scan(field_order), raw) {
        (Claimed::Progressive, _) => "Progressive (tagged \"progressive\")".into(),
        (Claimed::TopFirst, Some(r)) => format!("Interlaced, top field first (tagged \"{r}\")"),
        (Claimed::BottomFirst, Some(r)) => format!("Interlaced, bottom field first (tagged \"{r}\")"),
        (_, Some(r)) => format!("Interlaced (tagged \"{r}\")"),
        _ => "Not tagged".into(),
    }
}

/// The idet frame scan in plain words, with its counts.
pub fn scan_words(scan: Option<&ScanResult>, scanning: bool) -> String {
    if scanning {
        return "Scanning frames…".into();
    }
    let Some(s) = scan else { return "Not scanned yet".into() };
    if let Some(e) = &s.error {
        return format!("The frame scan could not be done: {e}");
    }
    let head = match s.verdict {
        ScanVerdict::Progressive => "Progressive",
        ScanVerdict::TopFirst => "Interlaced, top field first",
        ScanVerdict::BottomFirst => "Interlaced, bottom field first",
        ScanVerdict::Unclear => "Couldn't tell for sure (for example a still or very dark scene)",
    };
    match s.counts {
        Some(c) => format!(
            "{head} (top field first {}, bottom field first {}, progressive {}, undetermined {})",
            c.tff, c.bff, c.progressive, c.undetermined
        ),
        None => head.into(),
    }
}

fn detected(v: &StreamInfo) -> DetectedRange {
    detect_range(v.color_range.as_deref().and_then(ColorRange::parse), v.pix_fmt.as_deref())
}

/// Colour range in plain words.
pub fn range_words(v: &StreamInfo) -> String {
    match detected(v) {
        DetectedRange::Full => "Full range (0–255), tagged".into(),
        DetectedRange::FullYuvj => "Full range (0–255), from the pixel format".into(),
        DetectedRange::Limited => "Limited / TV range (16–235), tagged".into(),
        DetectedRange::Rgb => "RGB pixels, which are usually full range (0–255)".into(),
        DetectedRange::UntaggedYuv => "Not tagged (players usually treat this as TV range)".into(),
        DetectedRange::Unknown => "Not tagged".into(),
    }
}

fn colour_or_untagged(v: Option<&str>, transfer: bool) -> String {
    named_colour(v, transfer).unwrap_or_else(|| "Not tagged".into())
}

fn aspect_words(v: &StreamInfo) -> Option<String> {
    let (w, h) = (v.width?, v.height?);
    if w == 0 || h == 0 {
        return None;
    }
    let (dw, dh) = analyze::display_aspect(v).unwrap_or((w, h));
    let r = dw as f64 / dh as f64;
    let mut s = [(16.0, 9.0, "16:9"), (4.0, 3.0, "4:3"), (21.0, 9.0, "21:9"), (1.0, 1.0, "1:1"), (3.0, 2.0, "3:2"), (9.0, 16.0, "9:16")]
        .iter()
        .find(|(a, b, _)| (r - a / b).abs() < 0.02)
        .map(|(_, _, n)| n.to_string())
        .unwrap_or_else(|| format!("{dw}:{dh}"));
    if let Some((n, d)) = v.sar.filter(|(n, d)| *n > 0 && *d > 0 && n != d) {
        s.push_str(&format!(" (anamorphic: stored as {w} x {h}, pixel shape {n}:{d})"));
    }
    Some(s)
}

/// When the metadata and the frame scan disagree, say so.
fn disagreement(v: &StreamInfo, scan: Option<&ScanResult>) -> Option<String> {
    let s = scan?;
    if s.error.is_some() || s.counts.is_none() {
        return None;
    }
    let claimed = analyze::claimed_scan(v.field_order.as_deref());
    let inter = |x: ScanVerdict| matches!(x, ScanVerdict::TopFirst | ScanVerdict::BottomFirst);
    match (claimed, s.verdict) {
        (_, ScanVerdict::Unclear) | (Claimed::Unknown, _) => None,
        (Claimed::Progressive, x) if inter(x) => Some("The file says progressive, but the frame scan found interlaced video. Trust the frame scan.".into()),
        (c, ScanVerdict::Progressive) if c.is_interlaced() => {
            Some(format!("The file says {}, but the frame scan found progressive video. Trust the frame scan.", c.words()))
        }
        (Claimed::TopFirst, ScanVerdict::BottomFirst) => Some("The file says top field first, but the frame scan found bottom field first.".into()),
        (Claimed::BottomFirst, ScanVerdict::TopFirst) => Some("The file says bottom field first, but the frame scan found top field first.".into()),
        _ => None,
    }
}

fn video_section(n: usize, total: usize, v: &StreamInfo, scan: Option<&ScanResult>, scanning: bool, first: bool) -> Section {
    let mut rows = Vec::new();
    let mut codec = codec_label(&v.codec_name, v.profile.as_deref());
    if let Some(l) = v.level.and_then(|l| level_words(&v.codec_name, l)) {
        codec.push_str(&format!(", level {l}"));
    }
    rows.push(("Codec".into(), codec));
    if let (Some(w), Some(h)) = (v.width, v.height) {
        rows.push(("Resolution".into(), format!("{w} x {h}")));
    }
    if let Some(a) = aspect_words(v) {
        rows.push(("Aspect ratio".into(), a));
    }
    if let Some(f) = v.avg_fps.or(v.fps).filter(|f| *f > 0.0) {
        let mut t = format!("{} fps", fps_text(f));
        if analyze::is_vfr(v) {
            match v.r_fps {
                Some(r) => t.push_str(&format!(" on average (variable frame rate, up to {} fps)", fps_text(r))),
                None => t.push_str(" (variable frame rate)"),
            }
        } else {
            t.push_str(" (constant frame rate)");
        }
        rows.push(("Frame rate".into(), t));
    }
    if let Some(b) = v.bit_rate.filter(|b| *b > 0) {
        rows.push(("Bitrate".into(), fmt_bitrate(b)));
    }
    if let Some(p) = v.pix_fmt.as_deref().filter(|p| !p.is_empty()) {
        let mut t = p.to_string();
        if let Some(b) = bit_depth(v) {
            t.push_str(&format!(" ({b}-bit)"));
        }
        if let Some(c) = analyze::chroma_words(p) {
            t.push_str(&format!(", chroma {c}"));
        }
        rows.push(("Pixel format".into(), t));
    }
    rows.push(("Colour range".into(), range_words(v)));
    rows.push(("Colour primaries".into(), colour_or_untagged(v.color_primaries.as_deref(), false)));
    rows.push(("Colour transfer".into(), colour_or_untagged(v.color_transfer.as_deref(), true)));
    rows.push(("Colour matrix".into(), colour_or_untagged(v.color_space.as_deref(), false)));
    if let Some(h) = hdr_flag(v) {
        rows.push(("HDR".into(), h.into()));
    }
    rows.push(("Interlacing (file metadata)".into(), field_order_words(v.field_order.as_deref())));
    if first {
        rows.push(("Interlacing (frame scan)".into(), scan_words(scan, scanning)));
        if let Some(note) = disagreement(v, scan) {
            rows.push(("Note".into(), note));
        }
    }
    if let Some(r) = v.rotation.filter(|r| r.abs() > 0.01) {
        rows.push(("Rotation".into(), format!("{}°", r.round() as i64)));
    }
    let heading = if total > 1 { format!("Video stream {n}") } else { "Video".into() };
    Section { heading, rows }
}

fn lang_title(s: &StreamInfo, rows: &mut Vec<(String, String)>) {
    rows.push(("Language".into(), language_name(s.language.as_deref()).unwrap_or_else(|| "Not set".into())));
    rows.push((
        "Title".into(),
        s.title.as_deref().map(str::trim).filter(|t| !t.is_empty()).map(str::to_string).unwrap_or_else(|| "None".into()),
    ));
    let f = flag_text(s);
    rows.push(("Flags".into(), if f.is_empty() { "None".into() } else { f }));
}

fn audio_section(n: usize, a: &StreamInfo) -> Section {
    let mut rows = Vec::new();
    let mut codec = codec_label(&a.codec_name, a.profile.as_deref());
    if let Some(b) = a.bits_per_sample.filter(|b| *b > 0) {
        codec.push_str(&format!(", {b}-bit"));
    }
    rows.push(("Codec".into(), codec));
    let ch = match (channel_text(a), a.channels) {
        (Some(l), Some(c)) => format!("{l} ({})", plural(c as usize, "channel", "channels")),
        (Some(l), None) => l,
        (None, Some(c)) => plural(c as usize, "channel", "channels"),
        (None, None) => "Unknown".into(),
    };
    rows.push(("Channels".into(), ch));
    if let Some(r) = a.sample_rate {
        rows.push(("Sample rate".into(), sample_rate_text(r)));
    }
    rows.push(("Bitrate".into(), a.bit_rate.filter(|b| *b > 0).map(fmt_bitrate).unwrap_or_else(|| "Not reported".into())));
    lang_title(a, &mut rows);
    Section { heading: format!("Audio track {n}"), rows }
}

fn subtitle_section(n: usize, t: &StreamInfo) -> Section {
    let mut rows = Vec::new();
    let kind = subtitle_format(&t.codec_name);
    let mut codec = codec_label(&t.codec_name, None);
    if !kind.is_empty() && !codec.to_lowercase().contains(&kind.to_lowercase()) {
        codec.push_str(&format!(" ({kind})"));
    }
    rows.push(("Format".into(), codec));
    lang_title(t, &mut rows);
    Section { heading: format!("Subtitle track {n}"), rows }
}

fn notes(info: &MediaInfo, scan: Option<&ScanResult>, scanning: bool) -> Vec<(Tone, String)> {
    let mut out = Vec::new();
    let v = info.streams.iter().find(|s| s.codec_type == "video" && !s.attached_pic);
    if let Some(v) = v {
        let claimed = analyze::claimed_scan(v.field_order.as_deref());
        let scanned = scan.filter(|s| s.error.is_none() && s.counts.is_some()).map(|s| s.verdict);
        match scanned {
            Some(ScanVerdict::TopFirst) => out.push((
                Tone::Note,
                "Interlaced video, top field first (frame scan). Turn on deinterlacing if the picture shows comb lines on movement.".into(),
            )),
            Some(ScanVerdict::BottomFirst) => out.push((
                Tone::Note,
                "Interlaced video, bottom field first (frame scan). Turn on deinterlacing if the picture shows comb lines on movement.".into(),
            )),
            Some(ScanVerdict::Progressive) => out.push((Tone::Good, "Progressive video (frame scan): no interlacing found.".into())),
            Some(ScanVerdict::Unclear) | None => {
                if scanning {
                    out.push((Tone::Info, "Scanning frames to check for interlacing…".into()));
                }
                match claimed {
                    Claimed::TopFirst => out.push((Tone::Note, "The file is tagged interlaced, top field first.".into())),
                    Claimed::BottomFirst => out.push((Tone::Note, "The file is tagged interlaced, bottom field first.".into())),
                    Claimed::Progressive => out.push((Tone::Good, "The file is tagged progressive.".into())),
                    Claimed::Unknown if !scanning => out.push((Tone::Info, "Interlacing is not tagged in this file.".into())),
                    Claimed::Unknown => {}
                }
            }
        }
        if let Some(d) = disagreement(v, scan) {
            out.push((Tone::Note, d));
        }
        match detected(v) {
            DetectedRange::Full | DetectedRange::FullYuvj => {
                out.push((Tone::Note, "Full range (0–255) colour. When re-encoding for TVs, Plex or web players, “Convert to TV range” is usually best.".into()))
            }
            DetectedRange::Rgb => out.push((Tone::Note, "RGB pixels, which are usually full range (0–255).".into())),
            DetectedRange::Limited => out.push((Tone::Info, "Limited / TV range (16–235) colour.".into())),
            DetectedRange::UntaggedYuv => {
                out.push((Tone::Info, "The colour range is not tagged; players usually treat untagged video as TV range.".into()))
            }
            DetectedRange::Unknown => {}
        }
        if let Some(h) = hdr_flag(v) {
            out.push((Tone::Note, format!("HDR video ({h}).")));
        }
        if analyze::is_vfr(v) {
            out.push((Tone::Note, "Variable frame rate: the time between frames is not constant.".into()));
        }
        if let Some(b) = bit_depth(v).filter(|b| *b > 8) {
            out.push((Tone::Info, format!("{b}-bit video.")));
        }
        if let Some(r) = v.rotation.filter(|r| r.abs() > 0.01) {
            out.push((Tone::Info, format!("The video is marked to be rotated by {}° when played.", r.round() as i64)));
        }
    } else {
        out.push((Tone::Note, "No video stream found (audio only?).".into()));
    }
    match info.audio_count() {
        0 => out.push((Tone::Note, "No audio tracks.".into())),
        1 => out.push((Tone::Info, "One audio track.".into())),
        n => out.push((Tone::Info, format!("{n} audio tracks."))),
    }
    let sub = info.of_type("subtitle").count();
    if sub > 0 {
        out.push((Tone::Info, format!("{}.", plural(sub, "subtitle track", "subtitle tracks"))));
    }
    if !info.chapters.is_empty() {
        out.push((Tone::Info, format!("{}.", plural(info.chapters.len(), "chapter", "chapters"))));
    }
    out
}

impl VideoReport {
    /// Build the report. `scan` is the frame scan result when it has finished; `scanning` is true while it runs.
    pub fn build(path: &Path, info: &MediaInfo, scan: Option<&ScanResult>, scanning: bool) -> Self {
        let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut overview = vec![("File".to_string(), file_name.clone())];
        let container = container_label(info);
        if !container.is_empty() {
            overview.push(("Container".into(), container));
        }
        if let Some(d) = info.any_duration() {
            overview.push(("Duration".into(), fmt_clock(d)));
        }
        if let Some(b) = info.size {
            overview.push(("File size".into(), fmt_bytes(b)));
        }
        if let Some(b) = info.bit_rate.filter(|b| *b > 0) {
            overview.push(("Overall bitrate".into(), fmt_bitrate(b)));
        }
        if let Some(t) = info.title.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
            overview.push(("Title".into(), t.to_string()));
        }
        overview.push(("Streams".into(), stream_summary(info)));

        let vids: Vec<&StreamInfo> = info.streams.iter().filter(|s| s.codec_type == "video" && !s.attached_pic).collect();
        let video = vids.iter().enumerate().map(|(k, v)| video_section(k + 1, vids.len(), v, scan, scanning, k == 0)).collect();
        let audio: Vec<Section> = info.of_type("audio").enumerate().map(|(k, a)| audio_section(k + 1, a)).collect();
        let subtitles: Vec<Section> = info.of_type("subtitle").enumerate().map(|(k, t)| subtitle_section(k + 1, t)).collect();
        let chapters = info
            .chapters
            .iter()
            .enumerate()
            .map(|(n, c)| {
                let title = if c.title.trim().is_empty() { format!("Chapter {}", n + 1) } else { c.title.replace('\n', " ") };
                format!("{}  {title}", fmt_clock(c.start))
            })
            .collect();
        let mut other = Vec::new();
        for s in info.streams.iter().filter(|s| s.codec_type == "video" && s.attached_pic) {
            other.push(format!("Cover art ({})", s.codec_name));
        }
        for s in info.of_type("attachment") {
            other.push(format!("Attachment: {}", s.filename.clone().unwrap_or_else(|| s.codec_name.clone())));
        }
        for s in info.of_type("data") {
            other.push(format!("Data stream ({})", s.codec_name));
        }
        VideoReport {
            file_name,
            overview,
            notes: notes(info, scan, scanning),
            video,
            audio_count: audio.len(),
            audio,
            subtitle_count: subtitles.len(),
            subtitles,
            chapters,
            other,
        }
    }

    /// The report as clean plain text (Copy report / Save report…).
    pub fn text(&self) -> String {
        let mut o = format!("Analyze Video: {}\n", self.file_name);
        let block = |o: &mut String, title: &str, rows: &[(String, String)]| {
            o.push('\n');
            o.push_str(title);
            o.push('\n');
            let w = rows.iter().map(|(k, _)| k.chars().count()).max().unwrap_or(0);
            for (k, v) in rows {
                o.push_str(&format!("  {k:<w$}  {v}\n"));
            }
        };
        block(&mut o, "Overview", &self.overview);
        if !self.notes.is_empty() {
            o.push_str("\nState & notes\n");
            for (_, n) in &self.notes {
                o.push_str(&format!("  - {n}\n"));
            }
        }
        for s in &self.video {
            block(&mut o, &s.heading, &s.rows);
        }
        o.push_str(&format!("\nAudio tracks ({})\n", self.audio_count));
        if self.audio.is_empty() {
            o.push_str("  None\n");
        }
        for s in &self.audio {
            block(&mut o, &s.heading, &s.rows);
        }
        o.push_str(&format!("\nSubtitle tracks ({})\n", self.subtitle_count));
        if self.subtitles.is_empty() {
            o.push_str("  None\n");
        }
        for s in &self.subtitles {
            block(&mut o, &s.heading, &s.rows);
        }
        o.push_str(&format!("\nChapters ({})\n", self.chapters.len()));
        if self.chapters.is_empty() {
            o.push_str("  None\n");
        }
        for c in &self.chapters {
            o.push_str(&format!("  {c}\n"));
        }
        if !self.other.is_empty() {
            o.push_str("\nOther\n");
            for l in &self.other {
                o.push_str(&format!("  {l}\n"));
            }
        }
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffmpeg::idet::IdetCounts;
    use crate::ffmpeg::probe::parse_probe_json;

    fn scan(tff: u32, bff: u32, progressive: u32, undetermined: u32) -> ScanResult {
        let c = IdetCounts { tff, bff, progressive, undetermined };
        ScanResult { verdict: analyze::scan_verdict(c), counts: Some(c), start: 0.0, cancelled: false, error: None }
    }

    fn row<'a>(rows: &'a [(String, String)], k: &str) -> &'a str {
        rows.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str()).unwrap_or("")
    }

    const RICH: &str = r#"{
      "streams": [
        {"index":0,"codec_name":"mpeg2video","codec_type":"video","profile":"Main","level":8,"width":720,"height":480,"pix_fmt":"yuv420p","avg_frame_rate":"30000/1001","r_frame_rate":"30000/1001","field_order":"tt","color_range":"tv","color_space":"smpte170m","sample_aspect_ratio":"8:9","display_aspect_ratio":"4:3"},
        {"index":1,"codec_name":"ac3","codec_type":"audio","sample_rate":"48000","channels":6,"channel_layout":"5.1(side)","bit_rate":"384000","tags":{"language":"eng","title":"Main"},"disposition":{"default":1}},
        {"index":2,"codec_name":"aac","codec_type":"audio","profile":"LC","sample_rate":"48000","channels":2,"channel_layout":"stereo","tags":{"language":"spa","title":"Commentary"}},
        {"index":3,"codec_name":"subrip","codec_type":"subtitle","tags":{"language":"eng"},"disposition":{"forced":1}}
      ],
      "format": {"format_name":"matroska,webm","duration":"12.0","size":"5000000","bit_rate":"3333333"},
      "chapters": [{"start_time":"0","end_time":"6","tags":{"title":"Intro"}}, {"start_time":"6","end_time":"12","tags":{"title":"Part 2"}}]
    }"#;

    #[test]
    fn interlaced_top_field_first_with_tracks_and_chapters() {
        let info = parse_probe_json(RICH).unwrap();
        let sc = scan(300, 2, 10, 0);
        let r = VideoReport::build(Path::new("/v/tape.mkv"), &info, Some(&sc), false);
        assert_eq!(row(&r.overview, "Streams"), "1 video · 2 audio · 1 subtitle · 2 chapters");
        let v = &r.video[0].rows;
        assert!(row(v, "Codec").starts_with("MPEG-2 (Main)"), "{}", row(v, "Codec"));
        assert_eq!(row(v, "Interlacing (file metadata)"), "Interlaced, top field first (tagged \"tt\")");
        assert!(row(v, "Interlacing (frame scan)").starts_with("Interlaced, top field first (top field first 300"), "{}", row(v, "Interlacing (frame scan)"));
        assert_eq!(row(v, "Colour range"), "Limited / TV range (16–235), tagged");
        assert!(row(v, "Aspect ratio").starts_with("4:3 (anamorphic"), "{}", row(v, "Aspect ratio"));
        assert!(r.notes.iter().any(|(_, n)| n.contains("top field first")));
        assert_eq!(r.audio_count, 2);
        assert_eq!(r.audio[0].heading, "Audio track 1");
        assert_eq!(row(&r.audio[0].rows, "Language"), "English");
        assert_eq!(row(&r.audio[0].rows, "Flags"), "default");
        assert!(row(&r.audio[0].rows, "Channels").starts_with("5.1"));
        assert_eq!(row(&r.audio[1].rows, "Title"), "Commentary");
        assert_eq!(r.subtitle_count, 1);
        assert_eq!(row(&r.subtitles[0].rows, "Flags"), "forced");
        assert_eq!(r.chapters.len(), 2);
        assert!(r.chapters[0].ends_with("Intro"));
        let t = r.text();
        assert!(t.starts_with("Analyze Video: tape.mkv"));
        assert!(t.contains("Audio tracks (2)") && t.contains("Subtitle tracks (1)") && t.contains("Chapters (2)"));
    }

    #[test]
    fn bottom_field_first_and_progressive_and_scanning() {
        let bff = RICH.replace("\"field_order\":\"tt\"", "\"field_order\":\"bb\"");
        let info = parse_probe_json(&bff).unwrap();
        let sc = scan(1, 280, 5, 2);
        let r = VideoReport::build(Path::new("b.mkv"), &info, Some(&sc), false);
        assert_eq!(row(&r.video[0].rows, "Interlacing (file metadata)"), "Interlaced, bottom field first (tagged \"bb\")");
        assert!(row(&r.video[0].rows, "Interlacing (frame scan)").starts_with("Interlaced, bottom field first"));

        let prog = RICH.replace("\"field_order\":\"tt\"", "\"field_order\":\"progressive\"");
        let info = parse_probe_json(&prog).unwrap();
        let sc = scan(0, 0, 400, 3);
        let r = VideoReport::build(Path::new("p.mp4"), &info, Some(&sc), false);
        assert_eq!(row(&r.video[0].rows, "Interlacing (file metadata)"), "Progressive (tagged \"progressive\")");
        assert!(row(&r.video[0].rows, "Interlacing (frame scan)").starts_with("Progressive ("));
        assert!(r.notes.iter().any(|(t, n)| *t == Tone::Good && n.starts_with("Progressive video")));
        let r = VideoReport::build(Path::new("p.mp4"), &info, None, true);
        assert_eq!(row(&r.video[0].rows, "Interlacing (frame scan)"), "Scanning frames…");

        // disagreement: tagged progressive, scan finds interlaced
        let sc = scan(300, 0, 4, 0);
        let r = VideoReport::build(Path::new("p.mp4"), &info, Some(&sc), false);
        assert!(row(&r.video[0].rows, "Note").contains("Trust the frame scan"));
    }

    #[test]
    fn full_range_untagged_and_no_tracks() {
        let full = r#"{"streams":[{"index":0,"codec_name":"h264","codec_type":"video","profile":"High","level":40,"width":1920,"height":1080,"pix_fmt":"yuv420p","color_range":"pc","avg_frame_rate":"60/1","r_frame_rate":"60/1"}],"format":{"format_name":"mov,mp4,m4a,3gp,3g2,mj2","duration":"5"}}"#;
        let info = parse_probe_json(full).unwrap();
        let r = VideoReport::build(Path::new("f.mp4"), &info, None, false);
        assert_eq!(row(&r.video[0].rows, "Colour range"), "Full range (0–255), tagged");
        assert_eq!(row(&r.video[0].rows, "Codec"), "H.264 (High), level 4.0");
        assert_eq!(row(&r.video[0].rows, "Interlacing (file metadata)"), "Not tagged");
        assert!(r.notes.iter().any(|(_, n)| n.starts_with("Full range")));
        assert!(r.notes.iter().any(|(_, n)| n == "No audio tracks."));
        let t = r.text();
        assert!(t.contains("Audio tracks (0)\n  None") && t.contains("Subtitle tracks (0)\n  None") && t.contains("Chapters (0)\n  None"));

        let untagged = full.replace(",\"color_range\":\"pc\"", "");
        let info = parse_probe_json(&untagged).unwrap();
        let r = VideoReport::build(Path::new("u.mp4"), &info, None, false);
        assert!(row(&r.video[0].rows, "Colour range").starts_with("Not tagged"), "{}", row(&r.video[0].rows, "Colour range"));
    }

    #[test]
    fn preset_is_registered_under_utility() {
        let p = crate::presets::factory("builtin-video-report").unwrap();
        assert_eq!((p.kind.as_str(), p.name.as_str(), p.category.as_str()), ("video_report", "Analyze Video", "Utility"));
    }
}

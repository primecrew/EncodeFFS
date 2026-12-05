//! ffprobe JSON parsing (pure) and invocation.

use std::collections::HashMap;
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
    /// Programs (MPEG-TS and similar). Empty for MP4 and Matroska.
    pub programs: Vec<ProbeProgram>,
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
                .into_iter()
                .filter_map(|d| d.side_data_type)
                .filter(|t| !t.trim().is_empty())
                .collect(),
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
        programs,
    })
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

impl MediaInfo {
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

}

//! Mode 1: re-encode a single video (also used per file by mode 7 batch).
//!
//! Argument layout (fast input seeking, chapters relative to the trimmed output):
//! `-y [-ss START] -i INPUT [-f ffmetadata -i CHAPTERS] [-t OUTDUR] <video> <audio>
//!  [-filter:a CHAIN] -map 0 [-map -0:N ...] [-map_chapters 1] -c:s .. -c:d copy [-c:t copy]
//!  [-movflags +faststart] OUTPUT`

use std::path::PathBuf;

use super::common::*;
use super::{p, ArgVec, BuiltCommand};
use crate::util::{ext_lower, fmt_num};

/// Minimal description of an input stream that affects mapping into MP4.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StreamRef {
    /// Absolute stream index in the input file.
    pub index: u32,
    pub codec: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReencodeParams {
    pub input: PathBuf,
    pub output: PathBuf,
    /// Full input duration in seconds (ffprobe or the user's manual override).
    pub duration_s: f64,
    /// Start At: where the output starts, in seconds (0 = beginning of the video).
    pub trim_start: f64,
    /// End At: where the output stops, as a time on the source video (0 = the end of the video).
    pub trim_end_at: f64,
    pub passthrough: Passthrough,
    pub video: VideoEncode,
    pub audio: AudioEncode,
    /// Range step (only when video is re-encoded): convert full range to TV levels, keep a
    /// TV-range source as is, or nothing. Both Convert and KeepTv add the BT.709 limited tags.
    pub range: RangeAction,
    /// Final (even) dimensions when resizing.
    pub resize: Option<ResizeSize>,
    /// Apply bwdif (caller passes `interlaced && user wants it`).
    pub deinterlace: bool,
    /// (path, FFMETADATA contents) of the chapter file, if any.
    pub chapters: Option<(PathBuf, String)>,
    pub faststart: bool,
    /// Subtitle streams in the input (needed for MP4 compatibility handling).
    pub subtitle_streams: Vec<StreamRef>,
    /// Input has attachment streams (fonts in MKV) – not allowed in MP4.
    pub has_attachments: bool,
    /// Crop / watermark resolved for this file (default = none, the historic command).
    pub picture: super::picture::PictureOps,
}

impl ReencodeParams {
    /// Duration of the trimmed output.
    pub fn output_duration(&self) -> f64 {
        trimmed_output_duration(self.duration_s, self.trim_start, self.trim_end_at)
    }
}

/// Length of the output between Start At (`trim_start`) and End At (`trim_end_at`), both times on
/// the source video; End At 0 = the end of the video. An End At past the end stops at the end.
pub fn trimmed_output_duration(duration_s: f64, trim_start: f64, trim_end_at: f64) -> f64 {
    let end = if trim_end_at > 0.0 { trim_end_at.min(duration_s) } else { duration_s };
    (end - trim_start).max(0.0)
}

/// True when End At is set and is not after Start At (nothing would be kept).
pub fn trim_end_not_after_start(trim_start: f64, trim_end_at: f64) -> bool {
    trim_end_at > 0.0 && trim_end_at <= trim_start
}

/// Error text when End At is not after Start At.
pub fn trim_end_not_after_start_error(trim_start: f64, trim_end_at: f64) -> String {
    format!(
        "End At ({}) must be after Start At ({}). Leave End At blank to keep to the end.",
        crate::timeparse::clock(trim_end_at),
        crate::timeparse::clock(trim_start)
    )
}

/// True when End At is past the end of the video (the output stops at the end).
pub fn trim_past_end(duration_s: f64, trim_start: f64, trim_end_at: f64) -> bool {
    duration_s > 0.0 && trim_end_at > duration_s + 1e-9 && trim_start < duration_s
}

/// Warning text for an End At past the end of the video.
pub fn trim_past_end_warning(duration_s: f64, _trim_start: f64, trim_end_at: f64) -> String {
    format!(
        "End At ({}) is past the end of the video ({}). The output will stop at the end.",
        crate::timeparse::clock(trim_end_at),
        crate::timeparse::clock(duration_s)
    )
}

/// True for containers handled by ffmpeg's mov/mp4 muxer.
pub fn is_mp4_like(path: &std::path::Path) -> bool {
    matches!(ext_lower(path).as_str(), "mp4" | "m4v" | "mov")
}

/// Default output extension per the script: .mkv if input .mkv else .mp4.
pub fn default_output_ext(input: &std::path::Path) -> &'static str {
    if ext_lower(input) == "mkv" {
        "mkv"
    } else {
        "mp4"
    }
}

pub fn build(pr: &ReencodeParams) -> Result<BuiltCommand, String> {
    if pr.trim_start < 0.0 || pr.trim_end_at < 0.0 {
        return Err("Negative trim values".into());
    }
    if trim_end_not_after_start(pr.trim_start, pr.trim_end_at) {
        return Err(trim_end_not_after_start_error(pr.trim_start, pr.trim_end_at));
    }
    if pr.duration_s <= 0.0 {
        return Err(format!("Invalid duration: {} seconds", pr.duration_s));
    }
    if pr.trim_start >= pr.duration_s {
        return Err(format!(
            "Start At ({}) is at or past the end of the video ({})",
            fmt_num(pr.trim_start),
            fmt_num(pr.duration_s)
        ));
    }
    if pr.passthrough.encodes_audio() {
        pr.audio.validate()?;
    }
    let out_dur = pr.output_duration();
    let mp4 = is_mp4_like(&pr.output);
    let mut warnings = Vec::new();
    if trim_past_end(pr.duration_s, pr.trim_start, pr.trim_end_at) {
        warnings.push(trim_past_end_warning(pr.duration_s, pr.trim_start, pr.trim_end_at));
    }
    let mut side_files = Vec::new();

    let mut a: Vec<String> = vec!["-y".into()];
    if pr.trim_start > 0.0 {
        a.push_all(["-ss".to_string(), fmt_num(pr.trim_start)]);
    }
    a.push_all(["-i".to_string(), p(&pr.input)]);
    if let Some((path, text)) = &pr.chapters {
        a.push_all(["-f", "ffmetadata", "-i"]);
        a.push(p(path));
        side_files.push((path.clone(), text.clone()));
    }
    // watermark image: after the other inputs so their numbers stay the same
    let overlay = pr.picture.overlay.as_ref().filter(|_| pr.passthrough.encodes_video());
    let wm_input = 1 + pr.chapters.is_some() as usize;
    if let Some(ov) = overlay {
        a.extend(super::picture::image_input_args(ov));
    }
    // End At is a time on the source; -t gets the length kept after Start At (input seeking
    // with -ss resets timestamps, so -to would not mean the same thing).
    if pr.trim_end_at > 0.0 {
        a.push_all(["-t".to_string(), fmt_num(out_dur)]);
    }

    // ---- video
    if pr.passthrough.encodes_video() {
        let resize = pr.resize.map(|s| s.filter());
        let crop = pr.picture.crop_filter();
        let deint = pr.deinterlace.then(|| DEINTERLACE_FILTER.to_string());
        let range = match pr.range {
            RangeAction::Convert => Some(super::codecs::range_filter(&pr.video)),
            RangeAction::KeepTv => Some(super::codecs::keep_tv_filter(&pr.video)),
            RangeAction::KeepFull => Some(super::codecs::keep_full_filter(&pr.video)),
            RangeAction::ConvertRgb | RangeAction::KeepTvRgb | RangeAction::KeepFullRgb => super::codecs::rgb_range_filter(&pr.video, pr.range),
            RangeAction::None => None,
        };
        let tags = pr.range != RangeAction::None;
        warnings.extend(super::codecs::check_video(&pr.video, &pr.output)?);
        if let Some(ov) = overlay {
            // crop, deinterlace, watermark, then resize / range / frame rate in one graph
            let pre = join_filters(&[crop, deint]);
            let post = with_output_fps(join_filters(&[resize, range]).as_deref(), &pr.video);
            a.push("-filter_complex".into());
            a.push(super::picture::overlay_graph("0:v", pre.as_deref(), ov, wm_input, post.as_deref(), "vout"));
            let v = VideoEncode { output_fps: String::new(), ..pr.video.clone() };
            a.extend(super::codecs::video_args(&v, None, tags, &pr.output));
        } else {
            let filter = join_filters(&[crop, deint, resize, range]);
            a.extend(super::codecs::video_args(&pr.video, filter.as_deref(), tags, &pr.output));
        }
        if pr.range.keeps_full() {
            // the encoder args carry the TV tags; a kept full-range picture is labelled full range
            retag_full_range(&mut a);
        }
    } else {
        a.push_all(["-c:v", "copy"]);
        if pr.deinterlace {
            warnings.push("Video passthrough selected: no deinterlacing filter will be applied.".into());
        }
        if pr.resize.is_some() || pr.range != RangeAction::None {
            warnings.push("Video passthrough selected: resize / range conversion are ignored.".into());
        }
        if pr.picture.crop.is_some() || pr.picture.overlay.is_some() {
            warnings.push("Video passthrough selected: crop / watermark are ignored.".into());
        }
        if pr.trim_start > 0.0 {
            warnings.push("Trimming with video stream copy cuts on keyframes, so the start may be slightly earlier than requested.".into());
        }
    }

    // ---- audio
    if pr.passthrough.encodes_audio() {
        warnings.extend(super::codecs::check_audio(&pr.audio, &pr.output)?);
        a.extend(super::codecs::audio_args(&pr.audio));
        // A plain -filter:a creates one simple filtergraph per output audio stream,
        // so every audio track gets the gain/compressor while keeping its order,
        // language/title tags and dispositions (no filter_complex needed).
        if let Some(chain) = pr.audio.filter_chain().filter(|_| pr.audio.codec != super::codecs::AudioCodec::Copy) {
            a.push_all(["-filter:a".to_string(), chain]);
        }
    } else {
        a.push_all(["-c:a", "copy"]);
    }

    // ---- mapping
    if overlay.is_some() {
        // the filtered picture first, then every other stream of the input
        // (a negative "-map -0:v" would also drop the filter output)
        a.push_all(["-map", "[vout]", "-map", "0:a?", "-map", "0:s?", "-map", "0:d?", "-map", "0:t?"]);
    } else {
        a.push_all(["-map", "0"]);
    }
    let mut sub_codec = "copy";
    if mp4 {
        let mut kept_subs = 0;
        for s in &pr.subtitle_streams {
            if mp4_sub_compatible(&s.codec) {
                kept_subs += 1;
            } else {
                a.push_all(["-map".to_string(), format!("-0:{}", s.index)]);
                warnings.push(format!(
                    "Subtitle stream {} ({}) cannot be stored in MP4 and is skipped. Use MKV output to keep it.",
                    s.index, s.codec
                ));
            }
        }
        if kept_subs > 0 {
            sub_codec = "mov_text";
        }
        if pr.has_attachments {
            a.push_all(["-map", "-0:t"]);
            warnings.push("Attachments (e.g. MKV fonts) cannot be stored in MP4 and are skipped.".into());
        }
    }
    if pr.chapters.is_some() {
        a.push_all(["-map_chapters", "1"]);
    }
    a.push_all(["-c:s", sub_codec, "-c:d", "copy"]);
    if !mp4 {
        a.push_all(["-c:t", "copy"]);
    }
    if pr.faststart && mp4 {
        a.extend(faststart_args());
    }
    a.push(p(&pr.output));
    Ok(BuiltCommand { args: a, side_files, warnings, ..Default::default() }.with_loudnorm(&pr.audio))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> ReencodeParams {
        ReencodeParams {
            input: "/in/My Video.mkv".into(),
            output: "/out/My Video_encoded.mkv".into(),
            duration_s: 100.0,
            trim_start: 0.0,
            trim_end_at: 0.0,
            passthrough: Passthrough::None,
            video: VideoEncode::default(),
            audio: AudioEncode::default(),
            range: RangeAction::None,
            resize: None,
            deinterlace: false,
            chapters: None,
            faststart: false,
            subtitle_streams: vec![],
            has_attachments: false,
            picture: Default::default(),
        }
    }

    #[test]
    fn plain_reencode() {
        let b = build(&base()).unwrap();
        assert_eq!(
            b.args,
            vec!["-y", "-i", "/in/My Video.mkv", "-c:v", "libx264", "-crf", "22", "-preset", "slow", "-pix_fmt", "yuv420p",
                 "-c:a", "aac", "-b:a", "192k", "-map", "0", "-c:s", "copy", "-c:d", "copy", "-c:t", "copy",
                 "/out/My Video_encoded.mkv"]
        );
    }

    fn t_value(b: &BuiltCommand) -> Option<String> {
        b.args.iter().position(|x| x == "-t").map(|t| b.args[t + 1].clone())
    }

    #[test]
    fn trim_uses_input_seek_and_output_duration() {
        // Start At 10.5, End At 15: keep 4.5 s
        let mut pr = base();
        pr.trim_start = 10.5;
        pr.trim_end_at = 15.0;
        let b = build(&pr).unwrap();
        assert_eq!(&b.args[0..5], &["-y", "-ss", "10.5", "-i", "/in/My Video.mkv"]);
        assert_eq!(t_value(&b).as_deref(), Some("4.5"));
        assert_eq!(pr.output_duration(), 4.5);
        // only an End At: no -ss but -t
        let mut pr = base();
        pr.trim_end_at = 20.0;
        let b = build(&pr).unwrap();
        assert!(!b.args.contains(&"-ss".to_string()));
        assert_eq!(t_value(&b).as_deref(), Some("20"));
    }

    #[test]
    fn no_trim_emits_neither_ss_nor_t() {
        let b = build(&base()).unwrap();
        assert!(!b.args.contains(&"-ss".to_string()));
        assert!(!b.args.contains(&"-t".to_string()));
        assert!(b.warnings.is_empty());
    }

    #[test]
    fn start_and_end_on_a_long_video() {
        let mut pr = base();
        pr.duration_s = 3600.0;
        pr.trim_start = 300.0;
        pr.trim_end_at = 900.0;
        let b = build(&pr).unwrap();
        assert!(b.args.windows(2).any(|w| w == ["-ss", "300"]));
        assert_eq!(t_value(&b).as_deref(), Some("600"));
        assert_eq!(pr.output_duration(), 600.0);
        assert!(b.warnings.is_empty(), "{:?}", b.warnings);
    }

    #[test]
    fn start_with_zero_end_keeps_to_the_end() {
        // End At 0 = end of video: -ss only, FFmpeg runs to the end
        let mut pr = base();
        pr.duration_s = 3600.0;
        pr.trim_start = 300.0;
        pr.trim_end_at = 0.0;
        let b = build(&pr).unwrap();
        assert!(b.args.windows(2).any(|w| w == ["-ss", "300"]));
        assert_eq!(t_value(&b), None);
        assert_eq!(pr.output_duration(), 3300.0);
        assert!(b.warnings.is_empty());
    }

    #[test]
    fn end_at_past_the_end_warns_and_stops_at_the_end() {
        let mut pr = base();
        pr.duration_s = 60.0;
        pr.trim_start = 50.0;
        pr.trim_end_at = 80.0;
        let b = build(&pr).unwrap();
        assert!(b.args.windows(2).any(|w| w == ["-ss", "50"]));
        assert_eq!(t_value(&b).as_deref(), Some("10"));
        assert_eq!(pr.output_duration(), 10.0);
        assert!(b.warnings.iter().any(|w| w.contains("past the end")), "{:?}", b.warnings);
        // End At exactly at the end: no warning
        pr.trim_end_at = 60.0;
        assert!(build(&pr).unwrap().warnings.is_empty());
    }

    #[test]
    fn end_at_not_after_start_is_refused() {
        let mut pr = base();
        pr.trim_start = 10.0;
        pr.trim_end_at = 5.0;
        let e = build(&pr).unwrap_err();
        assert_eq!(e, "End At (0:05) must be after Start At (0:10). Leave End At blank to keep to the end.");
        pr.trim_end_at = 10.0;
        assert!(build(&pr).is_err(), "equal");
        pr.trim_start = 0.0;
        pr.trim_end_at = 0.0;
        assert!(build(&pr).is_ok());
    }

    #[test]
    fn trim_too_long() {
        // Start At at or past the end removes the whole video
        let mut pr = base();
        pr.trim_start = 100.0;
        assert!(build(&pr).unwrap_err().contains("at or past the end"));
        pr.trim_start = 120.0;
        pr.trim_end_at = 150.0;
        assert!(build(&pr).is_err());
        // an End At past the end of the video is fine: it just stops at the end
        let mut pr = base();
        pr.trim_end_at = 500.0;
        let b = build(&pr).unwrap();
        assert_eq!(t_value(&b).as_deref(), Some("100"));
        // negative values
        let mut pr = base();
        pr.trim_end_at = -1.0;
        assert!(build(&pr).is_err());
        let mut pr = base();
        pr.trim_start = -1.0;
        assert!(build(&pr).is_err());
    }

    #[test]
    fn passthrough_variants() {
        for (pt, v, a) in [
            (Passthrough::None, "libx264", "aac"),
            (Passthrough::Audio, "libx264", "copy"),
            (Passthrough::Video, "copy", "aac"),
            (Passthrough::Both, "copy", "copy"),
        ] {
            let mut pr = base();
            pr.passthrough = pt;
            pr.range = RangeAction::Convert;
            pr.audio.gain_db = 2.0;
            let b = build(&pr).unwrap();
            let cv = b.args.iter().position(|x| x == "-c:v").unwrap();
            let ca = b.args.iter().position(|x| x == "-c:a").unwrap();
            assert_eq!(b.args[cv + 1], v, "{pt:?}");
            assert_eq!(b.args[ca + 1], a, "{pt:?}");
            // range conversion + full tags whenever video is encoded (consistent across variants)
            assert_eq!(b.args.contains(&"-colorspace".to_string()), pt.encodes_video(), "{pt:?}");
            assert_eq!(b.args.contains(&RANGE_FILTER.to_string()), pt.encodes_video(), "{pt:?}");
            // gain filter only when audio is encoded
            assert_eq!(b.args.contains(&"-filter:a".to_string()), pt.encodes_audio(), "{pt:?}");
        }
    }

    #[test]
    fn filters_order_deinterlace_resize_range() {
        let mut pr = base();
        pr.deinterlace = true;
        pr.resize = Some(ResizeSize::pixels(1280, 720));
        pr.range = RangeAction::Convert;
        let b = build(&pr).unwrap();
        let i = b.args.iter().position(|x| x == "-vf").unwrap();
        assert_eq!(b.args[i + 1], format!("{DEINTERLACE_FILTER},scale=1280:720,{RANGE_FILTER}"));
    }

    #[test]
    fn deinterlace_ignored_with_video_copy() {
        let mut pr = base();
        pr.deinterlace = true;
        pr.passthrough = Passthrough::Video;
        let b = build(&pr).unwrap();
        assert!(!b.args.iter().any(|x| x.contains("bwdif")));
        assert!(!b.warnings.is_empty());
    }

    #[test]
    fn chapters_are_second_input_and_mapped() {
        let mut pr = base();
        pr.trim_start = 5.0;
        pr.chapters = Some(("/tmp/ch.txt".into(), ";FFMETADATA1\n".into()));
        let b = build(&pr).unwrap();
        assert_eq!(&b.args[0..9], &["-y", "-ss", "5", "-i", "/in/My Video.mkv", "-f", "ffmetadata", "-i", "/tmp/ch.txt"]);
        assert!(b.args.windows(2).any(|w| w == ["-map_chapters", "1"]));
        assert_eq!(b.side_files.len(), 1);
    }

    #[test]
    fn mp4_output_handles_subs_attachments_faststart() {
        let mut pr = base();
        pr.output = "/out/x.mp4".into();
        pr.faststart = true;
        pr.has_attachments = true;
        pr.subtitle_streams = vec![
            StreamRef { index: 2, codec: "subrip".into() },
            StreamRef { index: 3, codec: "hdmv_pgs_subtitle".into() },
        ];
        let b = build(&pr).unwrap();
        let s = b.args.join(" ");
        assert!(s.contains("-map 0 -map -0:3 -map -0:t"), "{s}");
        assert!(s.contains("-c:s mov_text -c:d copy -movflags +faststart /out/x.mp4"), "{s}");
        assert!(!s.contains("-c:t"));
        assert_eq!(b.warnings.len(), 2);
        // faststart ignored for mkv
        let mut pr = base();
        pr.faststart = true;
        assert!(!build(&pr).unwrap().args.contains(&"+faststart".to_string()));
    }

    #[test]
    fn default_ext() {
        assert_eq!(default_output_ext(std::path::Path::new("a.MKV")), "mkv");
        assert_eq!(default_output_ext(std::path::Path::new("a.avi")), "mp4");
    }

    #[test]
    fn ten_bit_hevc_range_squeeze_is_one_scale_step() {
        use super::super::codecs::VideoCodec;
        // H.264 + range convert: historic filter, byte-identical
        let mut pr = base();
        pr.range = RangeAction::Convert;
        pr.deinterlace = true;
        pr.resize = Some(ResizeSize::pixels(1280, 720));
        let b = build(&pr).unwrap();
        let i = b.args.iter().position(|x| x == "-vf").unwrap();
        assert_eq!(b.args[i + 1], format!("{DEINTERLACE_FILTER},scale=1280:720,{RANGE_FILTER}"));
        assert!(b.args.windows(2).any(|w| w == ["-pix_fmt", "yuv420p"]));

        // HEVC 8-bit + range: still the historic RANGE_FILTER, 8-bit pix_fmt
        pr.video.codec = VideoCodec::Hevc;
        pr.video.crf = 20;
        pr.video.ten_bit = false;
        let b = build(&pr).unwrap();
        let i = b.args.iter().position(|x| x == "-vf").unwrap();
        assert_eq!(b.args[i + 1], format!("{DEINTERLACE_FILTER},scale=1280:720,{RANGE_FILTER}"));
        assert!(b.args.windows(2).any(|w| w == ["-pix_fmt", "yuv420p"]));
        assert!(!b.args[i + 1].contains("format="));

        // HEVC 10-bit + range: squeeze and 10-bit format in one step; -pix_fmt kept
        pr.video.ten_bit = true;
        let b = build(&pr).unwrap();
        let i = b.args.iter().position(|x| x == "-vf").unwrap();
        assert_eq!(b.args[i + 1], format!("{DEINTERLACE_FILTER},scale=1280:720,{RANGE_FILTER},format=yuv420p10le"));
        assert!(b.args.windows(2).any(|w| w == ["-pix_fmt", "yuv420p10le"]));
        assert!(b.args.contains(&"tv".to_string()));
    }

    fn wm() -> super::super::picture::OverlayPx {
        super::super::picture::OverlayPx { image: "/img/logo.png".into(), w: 384, h: None, x: 1440, y: 54, opacity: 0.5 }
    }

    #[test]
    fn crop_goes_first_in_the_video_chain() {
        let mut pr = base();
        pr.deinterlace = true;
        pr.resize = Some(ResizeSize::pixels(1280, 534));
        pr.picture.crop = Some(super::super::picture::CropPx { w: 1920, h: 800, x: 0, y: 140 });
        let b = build(&pr).unwrap();
        let i = b.args.iter().position(|x| x == "-vf").unwrap();
        assert_eq!(b.args[i + 1], format!("crop=1920:800:0:140,{DEINTERLACE_FILTER},scale=1280:534"));
        assert!(b.args.windows(2).any(|w| w == ["-map", "0"]));
    }

    #[test]
    fn watermark_uses_one_graph_and_maps_everything_else() {
        let mut pr = base();
        pr.trim_start = 5.0;
        pr.trim_end_at = 10.0;
        pr.chapters = Some(("/tmp/ch.txt".into(), ";FFMETADATA1\n".into()));
        pr.picture.crop = Some(super::super::picture::CropPx { w: 1920, h: 800, x: 0, y: 140 });
        pr.picture.overlay = Some(wm());
        pr.video.output_fps = "30".into();
        pr.range = RangeAction::Convert;
        let b = build(&pr).unwrap();
        let s = b.args.join(" ");
        assert!(s.starts_with("-y -ss 5 -i /in/My Video.mkv -f ffmetadata -i /tmp/ch.txt -i /img/logo.png -t 5 -filter_complex "), "{s}");
        let i = b.args.iter().position(|x| x == "-filter_complex").unwrap();
        assert_eq!(
            b.args[i + 1],
            format!("[2:v]scale=384:-1,format=rgba,colorchannelmixer=aa=0.5[wm];[0:v]crop=1920:800:0:140[base];[base][wm]overlay=x=1440:y=54:format=auto:eof_action=repeat,{RANGE_FILTER},fps=30[vout]")
        );
        assert!(!b.args.contains(&"-vf".to_string()));
        assert!(s.contains("-map [vout] -map 0:a? -map 0:s? -map 0:d? -map 0:t? -map_chapters 1"), "{s}");
        // image is input 1 without chapters
        let mut pr = base();
        pr.picture.overlay = Some(wm());
        let b = build(&pr).unwrap();
        assert!(b.args.join(" ").contains("-i /img/logo.png -filter_complex [1:v]scale=384:-1"), "{:?}", b.args);
    }

    #[test]
    fn picture_ignored_with_video_copy() {
        let mut pr = base();
        pr.passthrough = Passthrough::Video;
        pr.picture.overlay = Some(wm());
        pr.picture.crop = Some(super::super::picture::CropPx { w: 10, h: 10, x: 0, y: 0 });
        let b = build(&pr).unwrap();
        assert!(!b.args.iter().any(|x| x.contains("logo") || x.contains("crop")));
        assert!(b.warnings.iter().any(|w| w.contains("crop / watermark")));
    }

    #[test]
    fn picture_off_is_the_old_command() {
        let mut pr = base();
        pr.deinterlace = true;
        pr.resize = Some(ResizeSize::pixels(1280, 720));
        pr.range = RangeAction::Convert;
        pr.trim_start = 1.0;
        let old = build(&pr).unwrap();
        pr.picture = super::super::picture::PictureSettings::default().resolve(1920, 1080, None).unwrap().0;
        assert_eq!(build(&pr).unwrap(), old);
    }
}

#[cfg(test)]
mod source_range_tests {
    use super::*;
    use crate::cmd::codecs::VideoCodec;

    fn base() -> ReencodeParams {
        ReencodeParams {
            input: "/in/a.mkv".into(),
            output: "/out/a_encoded.mkv".into(),
            duration_s: 100.0,
            trim_start: 0.0,
            trim_end_at: 0.0,
            passthrough: Passthrough::None,
            video: VideoEncode::default(),
            audio: AudioEncode::default(),
            range: RangeAction::None,
            resize: None,
            deinterlace: false,
            chapters: None,
            faststart: false,
            subtitle_streams: vec![],
            has_attachments: false,
            picture: Default::default(),
        }
    }
    fn j(pr: &ReencodeParams) -> String {
        build(pr).unwrap().args.join(" ")
    }

    #[test]
    fn keep_tv_has_no_squeeze_but_keeps_tags() {
        let mut pr = base();
        pr.range = RangeAction::KeepTv;
        let s = j(&pr);
        assert!(s.contains("-pix_fmt yuv420p -vf scale=in_range=tv:out_range=tv -color_range tv -colorspace bt709 -color_primaries bt709 -color_trc bt709"), "{s}");
        assert!(!s.contains("in_range=full"), "{s}");
    }

    #[test]
    fn convert_is_the_historic_command() {
        let mut pr = base();
        pr.range = RangeAction::Convert;
        let s = j(&pr);
        assert!(s.contains(&format!("-vf {RANGE_FILTER} -color_range tv -colorspace bt709")), "{s}");
    }

    #[test]
    fn none_has_no_filter_and_no_tags() {
        let s = j(&base());
        assert!(!s.contains("-vf") && !s.contains("-color_range"), "{s}");
    }

    #[test]
    fn keep_tv_with_resize_deinterlace_fps_and_ten_bit() {
        let mut pr = base();
        pr.range = RangeAction::KeepTv;
        pr.deinterlace = true;
        pr.resize = Some(ResizeSize { width: 1280, height: 720, anamorphic: false });
        pr.video.output_fps = "30".into();
        let s = j(&pr);
        assert!(s.contains(&format!("-vf {DEINTERLACE_FILTER},scale=1280:720,{KEEP_TV_FILTER},fps=30 -color_range tv")), "{s}");
        pr.video = VideoEncode { codec: VideoCodec::Hevc, ten_bit: true, crf: 22, ..Default::default() };
        let s = j(&pr);
        assert!(s.contains("-pix_fmt yuv420p10le -vf"), "{s}");
        assert!(s.contains(&format!("{KEEP_TV_FILTER},format=yuv420p10le -color_range tv")), "{s}");
    }

    #[test]
    fn keep_tv_in_the_watermark_graph() {
        let mut pr = base();
        pr.picture.overlay = Some(super::super::picture::OverlayPx { image: "/w/logo.png".into(), w: 100, h: None, x: 10, y: 10, opacity: 1.0 });
        pr.range = RangeAction::KeepTv;
        let b = build(&pr).unwrap();
        let i = b.args.iter().position(|a| a == "-filter_complex").unwrap();
        assert!(b.args[i + 1].ends_with(&format!("{KEEP_TV_FILTER}[vout]")), "{}", b.args[i + 1]);
        assert!(!b.args[i + 1].contains("in_range=full"));
        let s = b.args.join(" ");
        assert!(s.contains("-color_range tv -colorspace bt709"), "{s}");
        pr.range = RangeAction::Convert;
        let b = build(&pr).unwrap();
        let i = b.args.iter().position(|a| a == "-filter_complex").unwrap();
        assert!(b.args[i + 1].ends_with(&format!("{RANGE_FILTER}[vout]")), "{}", b.args[i + 1]);
    }

    #[test]
    fn keep_full_has_no_squeeze_and_is_labelled_full_range() {
        let mut pr = base();
        pr.range = RangeAction::KeepFull;
        let s = j(&pr);
        assert!(s.contains("-pix_fmt yuv420p -vf scale=in_range=full:out_range=full -color_range pc -colorspace bt709 -color_primaries bt709 -color_trc bt709"), "{s}");
        assert!(!s.contains("out_range=tv") && !s.contains("-color_range tv"), "{s}");
    }

    #[test]
    fn keep_full_for_every_codec_ten_bit_resize_and_watermark() {
        let mut pr = base();
        pr.range = RangeAction::KeepFull;
        pr.resize = Some(ResizeSize { width: 1280, height: 720, anamorphic: false });
        pr.video.output_fps = "30".into();
        let s = j(&pr);
        assert!(s.contains(&format!("-vf scale=1280:720,{KEEP_FULL_FILTER},fps=30 -color_range pc")), "{s}");
        for codec in [VideoCodec::Hevc, VideoCodec::Av1] {
            pr.video = VideoEncode { codec, ten_bit: true, crf: 28, ..Default::default() };
            let s = j(&pr);
            assert!(s.contains(&format!("{KEEP_FULL_FILTER},format=yuv420p10le -color_range pc")), "{codec:?} {s}");
            assert!(!s.contains("-color_range tv"), "{s}");
        }
        pr.video = VideoEncode::default();
        pr.picture.overlay = Some(super::super::picture::OverlayPx { image: "/w/logo.png".into(), w: 100, h: None, x: 10, y: 10, opacity: 1.0 });
        let b = build(&pr).unwrap();
        let i = b.args.iter().position(|a| a == "-filter_complex").unwrap();
        assert!(b.args[i + 1].contains(KEEP_FULL_FILTER), "{}", b.args[i + 1]);
        let s = b.args.join(" ");
        assert!(s.contains("-color_range pc -colorspace bt709") && !s.contains("-color_range tv"), "{s}");
    }

    #[test]
    fn video_copy_ignores_range_without_warning_when_none() {
        let mut pr = base();
        pr.passthrough = Passthrough::Both;
        let b = build(&pr).unwrap();
        assert!(b.warnings.is_empty(), "{:?}", b.warnings);
        assert!(!b.args.join(" ").contains("scale="));
    }
}

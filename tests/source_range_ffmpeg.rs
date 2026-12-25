//! Source range against real FFmpeg: a TV-range (limited) source keeps black 16 / white 235 (no
//! second squeeze), a full-range source follows the user's choice (convert to 16 / 235, or keep
//! 0 / 255 and be labelled full range), and an RGB source does the same.
//! Skips when ffmpeg / ffprobe are not on PATH.

use std::path::{Path, PathBuf};
use std::process::Command;

use ffenc::cmd::common::*;
use ffenc::cmd::codecs::VideoCodec;
use ffenc::cmd::reencode;
use ffenc::ffmpeg::probe;

fn which(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(name)).find(|p| p.is_file())
}

/// Black and white halves side by side, written with the given output filter, pixel format and tag.
fn make(ffmpeg: &Path, out: &Path, vf: &str, codec: &[&str], range_tag: Option<&str>) {
    let g = "color=black:s=160x120:d=1,format=rgb24[a];color=white:s=160x120:d=1,format=rgb24[b];[a][b]hstack";
    let mut c = Command::new(ffmpeg);
    c.args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", g]);
    if !vf.is_empty() {
        c.args(["-vf", vf]);
    }
    c.args(codec);
    if let Some(t) = range_tag {
        c.args(["-color_range", t]);
    }
    let st = c.arg(out).output().unwrap();
    assert!(st.status.success(), "{}", String::from_utf8_lossy(&st.stderr));
}

fn ymin_ymax(ffmpeg: &Path, f: &Path) -> (u32, u32) {
    let o = Command::new(ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(f)
        .args(["-vf", "signalstats,metadata=print:file=-", "-f", "null", "-"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&o.stdout);
    let get = |k: &str| -> u32 {
        text.lines().find_map(|l| l.strip_prefix(&format!("lavfi.signalstats.{k}="))).map(|v| v.trim().parse::<f64>().unwrap() as u32).unwrap_or_else(|| panic!("no {k} in {text}"))
    };
    (get("YMIN"), get("YMAX"))
}

fn encode(ffmpeg: &Path, ffprobe: &Path, src: &Path, out: &Path, choice: SourceRange, video: VideoEncode) -> (DetectedRange, RangeAction, String) {
    let info = probe::probe(ffprobe, src).unwrap();
    let det = info.video_range_detected();
    let d = decide_range(choice, det);
    let pr = reencode::ReencodeParams {
        input: src.to_path_buf(),
        output: out.to_path_buf(),
        duration_s: 1.0,
        trim_start: 0.0,
        trim_end_at: 0.0,
        passthrough: Passthrough::None,
        video,
        audio: AudioEncode::default(),
        range: d.action,
        resize: None,
        deinterlace: false,
        chapters: None,
        faststart: false,
        subtitle_streams: vec![],
        has_attachments: false,
        picture: Default::default(),
    };
    let cmd = reencode::build(&pr).unwrap();
    let st = Command::new(ffmpeg).args(["-hide_banner", "-loglevel", "error"]).args(&cmd.args).output().unwrap();
    assert!(st.status.success(), "{}", String::from_utf8_lossy(&st.stderr));
    (det, d.action, cmd.args.join(" "))
}

fn fast() -> VideoEncode {
    VideoEncode { crf: 10, preset: "ultrafast".into(), ..Default::default() }
}

fn range_tag(ffprobe: &Path, f: &Path) -> String {
    let o = Command::new(ffprobe).args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=color_range", "-of", "default=nw=1:nk=1"]).arg(f).output().unwrap();
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

fn near(v: u32, want: u32) -> bool {
    v.abs_diff(want) <= 2
}

#[test]
fn limited_is_never_squeezed_again_and_full_follows_the_choice() {
    let (Some(ffmpeg), Some(ffprobe)) = (which("ffmpeg"), which("ffprobe")) else { return };
    let dir = std::env::temp_dir().join(format!("ffenc_srcrange_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let x264 = ["-c:v", "libx264", "-qp", "0"];

    // OBS "Limited": TV range, tagged tv
    let lim = dir.join("limited tv.mkv");
    make(&ffmpeg, &lim, "scale=out_range=tv,format=yuv420p", &x264, Some("tv"));
    assert_eq!(ymin_ymax(&ffmpeg, &lim), (16, 235));
    let out = dir.join("limited_out.mp4");
    let (det, act, cmd) = encode(&ffmpeg, &ffprobe, &lim, &out, SourceRange::Ask, fast());
    assert_eq!((det, act), (DetectedRange::Limited, RangeAction::KeepTv));
    assert!(!cmd.contains("in_range=full"), "{cmd}");
    let (lo, hi) = ymin_ymax(&ffmpeg, &out);
    assert!(near(lo, 16) && near(hi, 235), "limited source must keep 16/235, got {lo}/{hi}");

    // OBS "Full": full range, tagged pc
    let full = dir.join("full pc.mkv");
    make(&ffmpeg, &full, "scale=out_range=pc,format=yuv420p", &x264, Some("pc"));
    assert_eq!(ymin_ymax(&ffmpeg, &full), (0, 255));
    let out = dir.join("full_out.mp4");
    let (det, act, cmd) = encode(&ffmpeg, &ffprobe, &full, &out, SourceRange::ConvertTv, fast());
    assert!(matches!(det, DetectedRange::Full | DetectedRange::FullYuvj), "{det:?}");
    assert_eq!(act, RangeAction::Convert);
    assert!(cmd.contains(RANGE_FILTER), "{cmd}");
    let (lo, hi) = ymin_ymax(&ffmpeg, &out);
    assert!(near(lo, 16) && near(hi, 235), "full source must land on 16/235, got {lo}/{hi}");

    // RGB (like a frameserved AVI): converted, 16/235
    let rgb = dir.join("rgb.avi");
    make(&ffmpeg, &rgb, "", &["-c:v", "utvideo", "-pix_fmt", "gbrp"], None);
    let out = dir.join("rgb_out.mp4");
    let (det, act, _) = encode(&ffmpeg, &ffprobe, &rgb, &out, SourceRange::ConvertTv, fast());
    assert_eq!((det, act), (DetectedRange::Rgb, RangeAction::ConvertRgb));
    let (lo, hi) = ymin_ymax(&ffmpeg, &out);
    assert!(near(lo, 16) && near(hi, 235), "RGB source must land on 16/235, got {lo}/{hi}");

    // outputs are tagged TV range
    assert_eq!(range_tag(&ffprobe, &dir.join("limited_out.mp4")), "tv");
    assert_eq!(range_tag(&ffprobe, &dir.join("full_out.mp4")), "tv");

    // a full-range file with no choice yet cannot run
    let info = probe::probe(&ffprobe, &full).unwrap();
    assert!(decide_range(SourceRange::Ask, info.video_range_detected()).needs_choice);
    let _ = std::fs::remove_dir_all(&dir);
}

/// "Keep full range": no squeeze, 0 / 255 stays 0 / 255, and the new file says it is full range,
/// for every software encoder and for 8- and 10-bit output, from YUV and from RGB sources.
#[test]
fn keep_full_range_keeps_the_levels_and_labels_the_file_full_range() {
    let (Some(ffmpeg), Some(ffprobe)) = (which("ffmpeg"), which("ffprobe")) else { return };
    let dir = std::env::temp_dir().join(format!("ffenc_keepfull_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let x264 = ["-c:v", "libx264", "-qp", "0"];
    let full = dir.join("full pc.mkv");
    make(&ffmpeg, &full, "scale=out_range=pc,format=yuv420p", &x264, Some("pc"));
    let rgb = dir.join("rgb.avi");
    make(&ffmpeg, &rgb, "", &["-c:v", "utvideo", "-pix_fmt", "gbrp"], None);

    let mut cases: Vec<(&str, VideoEncode)> = vec![("h264", fast())];
    let enc = |codec, ten_bit, preset: &str| VideoEncode { codec, ten_bit, preset: preset.into(), ..fast() };
    cases.push(("hevc", enc(VideoCodec::Hevc, false, "ultrafast")));
    cases.push(("hevc 10-bit", enc(VideoCodec::Hevc, true, "ultrafast")));
    cases.push(("av1 10-bit", VideoEncode { codec: VideoCodec::Av1, ten_bit: true, svt_preset: 12, crf: 30, ..fast() }));
    for (src, name) in [(&full, "yuv"), (&rgb, "rgb")] {
        for (label, v) in &cases {
            let out = dir.join(format!("keep_{name}_{}.mkv", label.replace(' ', "_")));
            let (det, act, cmd) = encode(&ffmpeg, &ffprobe, src, &out, SourceRange::KeepFull, v.clone());
            assert!(matches!(det, DetectedRange::Full | DetectedRange::FullYuvj | DetectedRange::Rgb), "{det:?}");
            assert!(act.keeps_full(), "{act:?}");
            assert!(!cmd.contains(RANGE_FILTER), "{cmd}");
            assert!(cmd.contains("-color_range pc"), "{cmd}");
            assert!(!cmd.contains("-color_range tv"), "{cmd}");
            let (lo, hi) = ymin_ymax(&ffmpeg, &out);
            assert!(lo <= 2 && hi >= 253, "{name} {label}: kept levels must stay 0/255, got {lo}/{hi}");
            assert_eq!(range_tag(&ffprobe, &out), "pc", "{name} {label}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// An RGB file whose editor was set to video levels (black 16, white 235 in RGB, like a Vegas
/// "video levels" render). FFmpeg ignores in_range for RGB, so the old Keep TV range as is filter
/// squeezed it a second time (16 became 30). Now Keep TV range as is passes 16 / 235 through and
/// labels the file TV range, at 8-bit and at 10-bit (64 / 940), while Convert to TV range and Keep
/// full range on a normal 0-255 RGB file land on 16 / 235 and 0 / 255.
#[test]
fn rgb_video_levels_pass_through_with_keep_tv_range() {
    let (Some(ffmpeg), Some(ffprobe)) = (which("ffmpeg"), which("ffprobe")) else { return };
    let dir = std::env::temp_dir().join(format!("ffenc_rgblevels_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let rgb_video = dir.join("rgb video levels.avi");
    let g = "color=0x101010:s=160x120:d=1,format=rgb24[a];color=0xEBEBEB:s=160x120:d=1,format=rgb24[b];[a][b]hstack";
    let st = Command::new(&ffmpeg).args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", g, "-c:v", "utvideo", "-pix_fmt", "gbrp"]).arg(&rgb_video).output().unwrap();
    assert!(st.status.success(), "{}", String::from_utf8_lossy(&st.stderr));
    let enc = |codec, ten_bit, preset: &str| VideoEncode { codec, ten_bit, preset: preset.into(), ..fast() };
    for (label, v, lo_want, hi_want) in [("h264", fast(), 16, 235), ("hevc 10-bit", enc(VideoCodec::Hevc, true, "ultrafast"), 64, 940)] {
        let out = dir.join(format!("keeptv_{}.mkv", label.replace(' ', "_")));
        let (det, act, cmd) = encode(&ffmpeg, &ffprobe, &rgb_video, &out, SourceRange::KeepTv, v);
        assert_eq!((det, act), (DetectedRange::Rgb, RangeAction::KeepTvRgb));
        assert!(cmd.contains("out_color_matrix=bt709") && cmd.contains("setparams=range=tv"), "{cmd}");
        let (lo, hi) = ymin_ymax(&ffmpeg, &out);
        assert!(lo.abs_diff(lo_want) <= 3 && hi.abs_diff(hi_want) <= 3, "{label}: RGB video levels must pass through as {lo_want}/{hi_want}, got {lo}/{hi}");
        assert_eq!(range_tag(&ffprobe, &out), "tv", "{label}");
    }
    let rgb_full = dir.join("rgb full.avi");
    make(&ffmpeg, &rgb_full, "", &["-c:v", "utvideo", "-pix_fmt", "gbrp"], None);
    for (choice, want, tag) in [(SourceRange::ConvertTv, (16, 235), "tv"), (SourceRange::KeepFull, (0, 255), "pc")] {
        let out = dir.join(format!("rgbfull_{choice:?}.mkv"));
        let (_, _, cmd) = encode(&ffmpeg, &ffprobe, &rgb_full, &out, choice, fast());
        assert!(cmd.contains("out_color_matrix=bt709"), "{cmd}");
        let (lo, hi) = ymin_ymax(&ffmpeg, &out);
        assert!(near(lo, want.0) && near(hi, want.1), "{choice:?}: got {lo}/{hi}");
        assert_eq!(range_tag(&ffprobe, &out), tag, "{choice:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

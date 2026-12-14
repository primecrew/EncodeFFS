//! Source range = Auto against real FFmpeg: a TV-range (limited) source keeps black 16 / white 235
//! (no second squeeze), a full-range source lands on 16 / 235, and an RGB source is converted.
//! Skips when ffmpeg / ffprobe are not on PATH.

use std::path::{Path, PathBuf};
use std::process::Command;

use ffenc::cmd::common::*;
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

fn encode(ffmpeg: &Path, ffprobe: &Path, src: &Path, out: &Path) -> (DetectedRange, RangeAction, String) {
    let info = probe::probe(ffprobe, src).unwrap();
    let det = info.video_range_detected();
    let d = decide_range(SourceRange::Auto, det);
    let pr = reencode::ReencodeParams {
        input: src.to_path_buf(),
        output: out.to_path_buf(),
        duration_s: 1.0,
        trim_start: 0.0,
        trim_end: 0.0,
        passthrough: Passthrough::None,
        video: VideoEncode { crf: 10, preset: "ultrafast".into(), ..Default::default() },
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

fn near(v: u32, want: u32) -> bool {
    v.abs_diff(want) <= 2
}

#[test]
fn auto_never_squeezes_twice() {
    let (Some(ffmpeg), Some(ffprobe)) = (which("ffmpeg"), which("ffprobe")) else { return };
    let dir = std::env::temp_dir().join(format!("ffenc_srcrange_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let x264 = ["-c:v", "libx264", "-qp", "0"];

    // OBS "Limited": TV range, tagged tv
    let lim = dir.join("limited tv.mkv");
    make(&ffmpeg, &lim, "scale=out_range=tv,format=yuv420p", &x264, Some("tv"));
    assert_eq!(ymin_ymax(&ffmpeg, &lim), (16, 235));
    let out = dir.join("limited_out.mp4");
    let (det, act, cmd) = encode(&ffmpeg, &ffprobe, &lim, &out);
    assert_eq!((det, act), (DetectedRange::Limited, RangeAction::KeepTv));
    assert!(!cmd.contains("in_range=full"), "{cmd}");
    let (lo, hi) = ymin_ymax(&ffmpeg, &out);
    assert!(near(lo, 16) && near(hi, 235), "limited source must keep 16/235, got {lo}/{hi}");

    // OBS "Full": full range, tagged pc
    let full = dir.join("full pc.mkv");
    make(&ffmpeg, &full, "scale=out_range=pc,format=yuv420p", &x264, Some("pc"));
    assert_eq!(ymin_ymax(&ffmpeg, &full), (0, 255));
    let out = dir.join("full_out.mp4");
    let (det, act, cmd) = encode(&ffmpeg, &ffprobe, &full, &out);
    assert!(matches!(det, DetectedRange::Full | DetectedRange::FullYuvj), "{det:?}");
    assert_eq!(act, RangeAction::Convert);
    assert!(cmd.contains(RANGE_FILTER), "{cmd}");
    let (lo, hi) = ymin_ymax(&ffmpeg, &out);
    assert!(near(lo, 16) && near(hi, 235), "full source must land on 16/235, got {lo}/{hi}");

    // RGB (like a frameserved AVI): converted, 16/235
    let rgb = dir.join("rgb.avi");
    make(&ffmpeg, &rgb, "", &["-c:v", "utvideo", "-pix_fmt", "gbrp"], None);
    let out = dir.join("rgb_out.mp4");
    let (det, act, _) = encode(&ffmpeg, &ffprobe, &rgb, &out);
    assert_eq!((det, act), (DetectedRange::Rgb, RangeAction::Convert));
    let (lo, hi) = ymin_ymax(&ffmpeg, &out);
    assert!(near(lo, 16) && near(hi, 235), "RGB source must land on 16/235, got {lo}/{hi}");

    // output is tagged TV range
    let o = Command::new(&ffprobe).args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=color_range", "-of", "default=nw=1:nk=1"]).arg(dir.join("limited_out.mp4")).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "tv");
    let _ = std::fs::remove_dir_all(&dir);
}

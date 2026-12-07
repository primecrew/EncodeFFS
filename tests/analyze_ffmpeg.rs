//! File › Analyze video, end to end with the system FFmpeg: ffprobe-only reports for generated
//! samples (DV interlaced bottom field first, interlaced top field first, progressive, HDR10,
//! variable frame rate), and the short "Scan to be sure" idet pass, including cancelling it.
//! Nothing may be written or changed. Skips (passes) when ffmpeg / ffprobe are not on PATH.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ffenc::analyze::{self, Analysis, Claimed, ScanVerdict};
use ffenc::ffmpeg::probe;

fn which(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(name)).find(|p| p.is_file())
}

fn ff(ffmpeg: &Path, args: &[&str]) {
    let out = Command::new(ffmpeg).args(["-hide_banner", "-loglevel", "error", "-y"]).args(args).output().unwrap();
    assert!(out.status.success(), "ffmpeg failed: {args:?}\n{}", String::from_utf8_lossy(&out.stderr));
}

fn listing(dir: &Path) -> Vec<(String, u64)> {
    let mut v: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap()).map(|e| (e.file_name().to_string_lossy().into_owned(), e.metadata().unwrap().len())).collect();
    v.sort();
    v
}

fn report(ffprobe: &Path, file: &Path) -> (Analysis, probe::MediaInfo) {
    let info = probe::probe_basic(ffprobe, file).unwrap_or_else(|e| panic!("probe {}: {e}", file.display()));
    (Analysis::from_info(&info, Some(file)), info)
}

fn row(a: &Analysis, block: &str, key: &str) -> String {
    let b = a.blocks.iter().find(|b| b.heading == block).unwrap_or_else(|| panic!("no block {block}"));
    b.rows.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()).unwrap_or_else(|| panic!("no row {key} in {block}"))
}

#[test]
fn reports_and_scans_generated_samples() {
    let (Some(ffmpeg), Some(ffprobe)) = (which("ffmpeg"), which("ffprobe")) else {
        eprintln!("ffmpeg/ffprobe not on PATH – skipped");
        return;
    };
    let dir = std::env::temp_dir().join(format!("ffenc-analyze-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = |n: &str| dir.join(n).to_string_lossy().into_owned();

    // DV, interlaced bottom field first, 60 s, stereo 32 kHz PCM (tinterlace keeps 29.97 fps)
    let dv = dir.join("dv_bff.avi");
    ff(&ffmpeg, &["-f", "lavfi", "-i", "mandelbrot=size=720x480:rate=60000/1001", "-f", "lavfi", "-i", "sine=sample_rate=32000", "-t", "60", "-vf", "tinterlace=interleave_bottom,setfield=bff", "-c:v", "dvvideo", "-pix_fmt", "yuv411p", "-c:a", "pcm_s16le", "-ar", "32000", "-ac", "2", &p("dv_bff.avi")]);
    // interlaced top field first (MPEG-2 DVD, interlaced encoding so the file says so)
    let tff = dir.join("tff.mpg");
    ff(&ffmpeg, &["-f", "lavfi", "-i", "mandelbrot=size=720x480:rate=60000/1001", "-t", "40", "-vf", "tinterlace=interleave_top,setfield=tff", "-c:v", "mpeg2video", "-flags", "+ildct+ilme", "-target", "ntsc-dvd", &p("tff.mpg")]);
    // progressive
    let prog = dir.join("prog.mp4");
    ff(&ffmpeg, &["-f", "lavfi", "-i", "mandelbrot=size=1280x720:rate=25", "-t", "30", "-c:v", "libx264", "-preset", "ultrafast", &p("prog.mp4")]);
    // HDR10 HEVC
    let hdr = dir.join("hdr10.mp4");
    ff(&ffmpeg, &["-f", "lavfi", "-i", "mandelbrot=size=1920x1080:rate=24", "-t", "4", "-c:v", "libx265", "-preset", "ultrafast", "-pix_fmt", "yuv420p10le", "-x265-params", "colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc:log-level=error", &p("hdr10.mp4")]);
    // variable frame rate
    let vfr = dir.join("vfr.mp4");
    ff(&ffmpeg, &["-f", "lavfi", "-i", "mandelbrot=size=1280x720:rate=30", "-t", "12", "-vf", "select='not(mod(n,3))*lt(t,6)+gte(t,6)'", "-fps_mode", "passthrough", "-enc_time_base", "1:30", "-c:v", "libx264", "-preset", "ultrafast", &p("vfr.mp4")]);

    let before = listing(&dir);

    let (a, info) = report(&ffprobe, &dv);
    println!("DV\n{}", a.text(Some(&dv), None));
    assert!(a.summary.contains("one DV video track"), "{}", a.summary);
    assert!(a.summary.contains("one stereo 32 kHz PCM audio track"), "{}", a.summary);
    let cancel = Arc::new(AtomicBool::new(false));
    let s = analyze::run_scan(&ffmpeg, &dv, info.any_duration(), &cancel);
    println!("DV scan: {}", s.words(analyze::claimed_scan(info.video().and_then(|v| v.field_order.as_deref()))));
    assert_eq!(s.verdict, ScanVerdict::BottomFirst, "{s:?}");
    assert!(s.start > 0.0, "scan should start a bit into a 60 s file");

    let (a, info) = report(&ffprobe, &tff);
    println!("TFF\n{}", a.text(Some(&tff), None));
    let claimed = analyze::claimed_scan(info.video().and_then(|v| v.field_order.as_deref()));
    assert_eq!(claimed, Claimed::TopFirst, "field_order {:?}", info.video().and_then(|v| v.field_order.clone()));
    assert!(a.summary.contains("interlaced (top field first)"), "{}", a.summary);
    let s = analyze::run_scan(&ffmpeg, &tff, info.any_duration(), &cancel);
    println!("TFF scan: {}", s.words(claimed));
    assert_eq!(s.verdict, ScanVerdict::TopFirst, "{s:?}");
    assert!(s.words(claimed).contains("This matches what the file says."));

    let (a, info) = report(&ffprobe, &prog);
    println!("PROG\n{}", a.text(Some(&prog), None));
    let s = analyze::run_scan(&ffmpeg, &prog, info.any_duration(), &cancel);
    println!("PROG scan: {}", s.words(Claimed::Progressive));
    assert_eq!(s.verdict, ScanVerdict::Progressive, "{s:?}");

    let (a, _) = report(&ffprobe, &hdr);
    println!("HDR\n{}", a.text(Some(&hdr), None));
    assert!(a.summary.contains("HDR10 (high dynamic range)"), "{}", a.summary);
    assert!(row(&a, "Video", "Pixel format").contains("10-bit"), "{}", row(&a, "Video", "Pixel format"));

    let (a, _) = report(&ffprobe, &vfr);
    println!("VFR\n{}", a.text(Some(&vfr), None));
    assert!(a.summary.contains("variable frame rate"), "{}", a.summary);
    assert!(row(&a, "Video", "Frame rate").contains("Variable frame rate"));

    assert_eq!(before, listing(&dir), "analyze and scan must not write or change anything");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn scan_can_be_cancelled() {
    let (Some(ffmpeg), Some(ffprobe)) = (which("ffmpeg"), which("ffprobe")) else {
        eprintln!("ffmpeg/ffprobe not on PATH – skipped");
        return;
    };
    let dir = std::env::temp_dir().join(format!("ffenc-analyze-cancel-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("long.mkv");
    // a small clip is enough: the scan is cancelled before it starts
    ff(&ffmpeg, &["-f", "lavfi", "-i", "testsrc2=size=320x240:rate=30", "-t", "5", "-c:v", "mpeg4", &f.to_string_lossy()]);
    let info = probe::probe_basic(&ffprobe, &f).unwrap();
    let cancel = Arc::new(AtomicBool::new(false));
    cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    let t = Instant::now();
    let s = analyze::run_scan(&ffmpeg, &f, info.any_duration(), &cancel);
    assert!(s.cancelled, "{s:?}");
    assert!(t.elapsed() < Duration::from_secs(20), "cancel took {:?}", t.elapsed());
    assert_eq!(s.words(Claimed::Unknown), "The scan was cancelled.");
    let _ = std::fs::remove_dir_all(&dir);
}

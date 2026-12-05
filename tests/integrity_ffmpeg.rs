//! File › Check a video's integrity, end to end with the system FFmpeg: a clean file, a file with
//! damaged frames, a truncated file and a file with a damaged header. The check must never write
//! or change anything. Skips (passes) when ffmpeg / ffprobe are not on PATH.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use ffenc::ffmpeg::probe;
use ffenc::integrity::{self, Kind, Verdict};

fn which(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(name)).find(|p| p.is_file())
}

fn ff(ffmpeg: &Path, args: &[&str]) {
    let out = Command::new(ffmpeg).args(["-hide_banner", "-loglevel", "error", "-y"]).args(args).output().unwrap();
    assert!(out.status.success(), "ffmpeg failed: {args:?}\n{}", String::from_utf8_lossy(&out.stderr));
}

fn run_check(ffmpeg: &Path, ffprobe: &Path, file: &Path) -> integrity::Report {
    let info = probe::probe(ffprobe, file).unwrap_or_else(|e| panic!("probe {}: {e}", file.display()));
    let h = integrity::start(ffmpeg.to_path_buf(), file.to_path_buf(), info, || {});
    let t = Instant::now();
    loop {
        let live = h.snapshot();
        if let Some(r) = live.finished {
            return r;
        }
        assert!(t.elapsed() < Duration::from_secs(120), "check did not finish");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn listing(dir: &Path) -> Vec<(String, u64, std::time::SystemTime)> {
    let mut v: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap()).map(|e| (e.file_name().to_string_lossy().into_owned(), e.metadata().unwrap().len(), e.metadata().unwrap().modified().unwrap())).collect();
    v.sort();
    v
}

fn flip_bytes(file: &Path, offsets: &[u64], len: usize) {
    use std::io::{Seek, SeekFrom, Write};
    let mut f = std::fs::OpenOptions::new().write(true).open(file).unwrap();
    let mut x: u32 = 12345;
    for off in offsets {
        f.seek(SeekFrom::Start(*off)).unwrap();
        let junk: Vec<u8> = (0..len)
            .map(|_| {
                x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                (x >> 24) as u8
            })
            .collect();
        f.write_all(&junk).unwrap();
    }
}

#[test]
fn clean_damaged_truncated_and_headerless_files() {
    let (Some(ffmpeg), Some(ffprobe)) = (which("ffmpeg"), which("ffprobe")) else {
        eprintln!("ffmpeg/ffprobe not on PATH – skipped");
        return;
    };
    let dir = std::env::temp_dir().join(format!("ffenc-integrity-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let p = |n: &str| dir.join(n);
    let s = |n: &str| p(n).to_string_lossy().into_owned();

    // 20 s of picture and two audio tracks, plus a text subtitle
    ff(&ffmpeg, &["-f", "lavfi", "-i", "testsrc2=size=320x180:rate=25:duration=20", "-f", "lavfi", "-i", "sine=frequency=440:duration=20", "-f", "lavfi", "-i", "sine=frequency=880:duration=20",
        "-c:v", "libx264", "-preset", "veryfast", "-g", "25", "-c:a", "aac", "-map", "0:v", "-map", "1:a", "-map", "2:a", &s("base.mp4"), "-movflags", "+faststart"]);
    std::fs::write(p("en.srt"), "1\n00:00:01,000 --> 00:00:03,000\nHello\n\n2\n00:00:05,000 --> 00:00:07,000\nWorld\n").unwrap();
    ff(&ffmpeg, &["-i", &s("base.mp4"), "-i", &s("en.srt"), "-map", "0", "-map", "1", "-c", "copy", "-c:s", "srt", &s("clean.mkv")]);
    ff(&ffmpeg, &["-i", &s("base.mp4"), "-c", "copy", &s("clean_nofs.mp4")]);

    // damaged picture data in the middle of the mp4, a cut-off mkv, an mp4 whose index is gone
    std::fs::copy(p("base.mp4"), p("damaged.mp4")).unwrap();
    flip_bytes(&p("damaged.mp4"), &[900_000], 3000);
    let mkv_len = std::fs::metadata(p("clean.mkv")).unwrap().len() as usize;
    std::fs::write(p("cut.mkv"), &std::fs::read(p("clean.mkv")).unwrap()[..mkv_len / 2]).unwrap();
    let nofs_len = std::fs::metadata(p("clean_nofs.mp4")).unwrap().len() as usize;
    std::fs::write(p("noindex.mp4"), &std::fs::read(p("clean_nofs.mp4")).unwrap()[..nofs_len / 2]).unwrap();

    let before = listing(&dir);

    // clean: green, nothing counted, subtitles read too
    let r = run_check(&ffmpeg, &ffprobe, &p("clean.mkv"));
    assert_eq!(r.verdict, Verdict::Clean, "{}", r.summary_text("clean.mkv"));
    assert!(r.groups.is_empty() && r.raw.is_empty(), "{:?}", r.raw);
    assert!(r.duration.is_some_and(|d| !d.short));

    // damaged frames: red, a video group with a place on the timeline
    let r = run_check(&ffmpeg, &ffprobe, &p("damaged.mp4"));
    assert_eq!(r.verdict, Verdict::Problems, "{}", r.summary_text("damaged.mp4"));
    let g = r.groups.iter().find(|g| g.kind == Kind::Video).unwrap_or_else(|| panic!("{:?}", r.groups));
    assert!(g.count >= 1 && g.first_at.is_some_and(|a| (0.0..=20.5).contains(&a)), "{g:?}");
    assert!(!r.raw.is_empty());

    // cut-off file: red and it says the file ends early (messages and/or length)
    let r = run_check(&ffmpeg, &ffprobe, &p("cut.mkv"));
    assert_eq!(r.verdict, Verdict::Problems, "{}", r.summary_text("cut.mkv"));
    assert!(r.groups.iter().any(|g| g.kind == Kind::Truncated), "{:?}", r.groups);
    let d = r.duration.expect("length compared");
    assert!(d.short && d.decoded < 15.0 && d.expected > 19.0, "{d:?}");

    // no index (moov atom not found): FFmpeg can't open it; plain "damaged header or index"
    let info_ok = probe::probe(&ffprobe, &p("clean_nofs.mp4")).unwrap();
    assert!(probe::probe(&ffprobe, &p("noindex.mp4")).is_err(), "ffprobe must not read it either");
    let h = integrity::start(ffmpeg.clone(), p("noindex.mp4"), info_ok, || {});
    let t = Instant::now();
    let r = loop {
        if let Some(r) = h.snapshot().finished {
            break r;
        }
        assert!(t.elapsed() < Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(r.verdict, Verdict::Problems);
    assert!(r.groups.iter().any(|g| g.kind == Kind::Header), "{:?}", r.groups);

    // read-only: same files, same sizes, same times, no new file
    assert_eq!(before, listing(&dir), "the check must not create, rename or change anything");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A stand-in `ffmpeg` that prints progress and messages, then exits 0 (or sleeps for the cancel test).
#[cfg(unix)]
fn fake_ffmpeg(dir: &Path, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let f = dir.join("fake-ffmpeg");
    std::fs::write(&f, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
    f
}

#[cfg(unix)]
#[test]
fn progress_messages_and_cancel_with_a_stand_in_ffmpeg() {
    let dir = std::env::temp_dir().join(format!("ffenc-integrity-fake-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let info = ffenc::ffmpeg::probe::parse_probe_json(r#"{"streams":[{"index":0,"codec_type":"video","codec_name":"h264","avg_frame_rate":"25/1"}],"format":{"duration":"100.0"}}"#).unwrap();
    let file = dir.join("v.mp4");
    std::fs::write(&file, b"x").unwrap();

    // progress to 100 s, one damaged-frame warning at 40 s
    let ok = fake_ffmpeg(
        &dir,
        "echo 'frame=1000'; echo 'out_time_us=40000000'; echo 'progress=continue'; sleep 0.3\n\
         echo '[vist#0:0/h264 @ 0x1] [dec:h264 @ 0x2] [warning] corrupt decoded frame' >&2; sleep 0.3\n\
         echo 'frame=2500'; echo 'out_time_us=100000000'; echo 'progress=end'; exit 0",
    );
    let h = integrity::start(ok, file.clone(), info.clone(), || {});
    let t = Instant::now();
    let r = loop {
        if let Some(r) = h.snapshot().finished {
            break r;
        }
        assert!(t.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(r.verdict, Verdict::Problems);
    let g = &r.groups[0];
    assert_eq!(g.kind, Kind::Video);
    assert!(g.first_at.is_some_and(|a| (39.0..=41.0).contains(&a)), "the message is placed where the progress clock was: {g:?}");
    assert!(r.duration.is_some_and(|d| !d.short && (d.decoded - 100.0).abs() < 0.5));

    // cancel: the process is stopped and there is no verdict
    let slow = fake_ffmpeg(&dir, "echo 'out_time_us=1000000'; exec sleep 30");
    let h = integrity::start(slow, file.clone(), info.clone(), || {});
    std::thread::sleep(Duration::from_millis(300));
    h.cancel();
    let t = Instant::now();
    let r = loop {
        if let Some(r) = h.snapshot().finished {
            break r;
        }
        assert!(t.elapsed() < Duration::from_secs(10), "cancel should stop FFmpeg quickly");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(r.verdict, Verdict::Cancelled);

    // FFmpeg that can't even start
    let h = integrity::start(dir.join("does-not-exist"), file, info, || {});
    let t = Instant::now();
    let r = loop {
        if let Some(r) = h.snapshot().finished {
            break r;
        }
        assert!(t.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(r.verdict, Verdict::CouldNotRun);
    let _ = std::fs::remove_dir_all(&dir);
}

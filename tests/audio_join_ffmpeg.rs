//! "Join audio files" end to end with the real ffmpeg, through the real job queue:
//! wav + mp3 + m4a (with cover art) + AMR voice notes (a hand-written AMR-NB stream, since most
//! FFmpeg builds can decode but not encode AMR), lossless and re-encoded, with chapters, gain,
//! limiter and loudness. Skips (passes) when ffmpeg is not on PATH.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use ffenc::cmd::audio_join::{self, AudioFormat, AudioJoinInput, AudioJoinMethod, AudioJoinParams, Mp3RateMode, Mp3Settings};
use ffenc::cmd::common::AudioEncode;
use ffenc::ffmpeg::probe;
use ffenc::ffmpeg::runner::{JobSpec, JobStatus, Queue};
use serde_json::Value;

fn which(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(name)).find(|p| p.is_file())
}

fn ff(ffmpeg: &Path, dir: &Path, args: &[&str]) {
    let out = Command::new(ffmpeg).args(["-hide_banner", "-loglevel", "error", "-y"]).args(args).current_dir(dir).output().unwrap();
    assert!(out.status.success(), "generation failed: {:?}\n{}", args, String::from_utf8_lossy(&out.stderr));
}

fn probe_json(ffprobe: &Path, file: &Path) -> Value {
    let out = Command::new(ffprobe).args(["-v", "error", "-show_streams", "-show_chapters", "-show_format", "-of", "json"]).arg(file).output().unwrap();
    assert!(out.status.success(), "ffprobe failed on {}", file.display());
    serde_json::from_slice(&out.stdout).unwrap()
}

fn run(queue: &Queue, ffmpeg: &Path, spec: JobSpec) -> JobStatus {
    let ids = queue.enqueue(ffmpeg, vec![spec], None, true);
    let start = Instant::now();
    loop {
        let st = { queue.shared.lock().unwrap().jobs.iter().find(|j| j.id == ids[0]).unwrap().status.clone() };
        if st.finished() {
            return st;
        }
        assert!(start.elapsed() < Duration::from_secs(300), "timeout");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// A valid AMR-NB file (12.2 kbit/s frames of pseudo-random payload) of `frames` x 20 ms.
fn write_amr(path: &Path, frames: usize, seed: u32) {
    let mut x = seed.max(1);
    let mut b = b"#!AMR\n".to_vec();
    for _ in 0..frames {
        b.push(0x3c); // frame type 7 (12.2 kbit/s), good frame
        for _ in 0..31 {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            b.push((x & 0xff) as u8);
        }
    }
    std::fs::write(path, b).unwrap();
}

fn stream0(v: &Value) -> &Value {
    v["streams"].as_array().unwrap().iter().find(|s| s["codec_type"] == "audio").unwrap()
}
/// Streams of one type (M4A chapters are also stored as a small "data" text track).
fn count(v: &Value, kind: &str) -> usize {
    v["streams"].as_array().unwrap().iter().filter(|s| s["codec_type"] == kind).count()
}
fn duration(v: &Value) -> f64 {
    v["format"]["duration"].as_str().unwrap().parse().unwrap()
}
fn chapter_titles(v: &Value) -> Vec<String> {
    v["chapters"].as_array().unwrap().iter().map(|c| c["tags"]["title"].as_str().unwrap_or("").to_string()).collect()
}

/// Mean level (dB) of the first audio stream, from `volumedetect`.
fn mean_db(ffmpeg: &Path, file: &Path) -> f64 {
    let out = Command::new(ffmpeg).args(["-hide_banner", "-i"]).arg(file).args(["-af", "volumedetect", "-f", "null", "-"]).output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    let line = err.lines().find(|l| l.contains("mean_volume")).unwrap_or_else(|| panic!("no mean_volume in {err}"));
    line.split("mean_volume:").nth(1).unwrap().trim().trim_end_matches(" dB").parse().unwrap()
}

struct Ctx {
    ffmpeg: PathBuf,
    ffprobe: PathBuf,
    queue: Queue,
    out_dir: PathBuf,
}

impl Ctx {
    fn input(&self, p: &Path) -> AudioJoinInput {
        AudioJoinInput::from_info(p, &probe::probe_basic(&self.ffprobe, p).unwrap()).unwrap()
    }
    /// Build and run one join; returns (plan, ffprobe json of the output, output path).
    fn join(&self, tag: &str, files: &[&Path], format: AudioFormat, method: AudioJoinMethod, audio: AudioEncode) -> (audio_join::JoinPlan, Value, PathBuf) {
        self.join_mp3(tag, files, format, method, audio, Mp3Settings::default())
    }
    fn join_mp3(&self, tag: &str, files: &[&Path], format: AudioFormat, method: AudioJoinMethod, audio: AudioEncode, mp3: Mp3Settings) -> (audio_join::JoinPlan, Value, PathBuf) {
        let inputs: Vec<AudioJoinInput> = files.iter().map(|p| self.input(p)).collect();
        let fmt = audio_join::resolve_format(format, &inputs);
        let output = self.out_dir.join(format!("joined it's {tag}.{}", fmt.ext()));
        let pr = AudioJoinParams {
            inputs,
            output: output.clone(),
            format,
            method,
            chapters_per_file: true,
            audio,
            mp3,
            list_file: ffenc::cmd::join::temp_list_path(),
            chapter_file: ffenc::cmd::chapters::temp_chapter_path(),
        };
        let cmd = audio_join::build(&pr).unwrap();
        let side: Vec<PathBuf> = cmd.side_files.iter().map(|f| f.0.clone()).collect();
        let log = self.out_dir.join(format!("log {tag}.log"));
        let st = run(&self.queue, &self.ffmpeg, JobSpec::new("join audio", cmd, output.clone(), log.clone(), Some(pr.output_duration())));
        assert_eq!(st, JobStatus::Done, "{tag}: {}", std::fs::read_to_string(&log).unwrap_or_default());
        for f in &side {
            assert!(!f.exists(), "temp file left behind: {}", f.display());
        }
        let v = probe_json(&self.ffprobe, &output);
        eprintln!("{tag}: {} -> {} {:.3}s (want {:.3}) chapters {:?}", if pr.plan().copy { "lossless" } else { "re-encode" }, stream0(&v)["codec_name"], duration(&v), pr.output_duration(), chapter_titles(&v));
        let d = duration(&v);
        assert!((d - pr.output_duration()).abs() < 0.3, "{tag}: duration {d} vs {}", pr.output_duration());
        (pr.plan(), v, output)
    }
}

#[test]
fn join_audio_real_ffmpeg() {
    let (Some(ffmpeg), Some(ffprobe)) = (which("ffmpeg"), which("ffprobe")) else {
        eprintln!("ffmpeg/ffprobe not on PATH – skipping");
        return;
    };
    let dir = std::env::temp_dir().join(format!("ffenc audio it's ünï {}", ffenc::util::unique_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out_dir = dir.join("out ünï");
    std::fs::create_dir_all(&out_dir).unwrap();
    let d = dir.as_path();
    let sine = |f: u32, secs: f64, rate: u32| format!("sine=frequency={f}:duration={secs}:sample_rate={rate}");
    // sources
    ff(&ffmpeg, d, &["-f", "lavfi", "-i", &sine(440, 3.0, 44100), "-ac", "2", "wav one 'a'.wav"]);
    ff(&ffmpeg, d, &["-f", "lavfi", "-i", &sine(550, 2.0, 44100), "-ac", "2", "wav two.wav"]);
    ff(&ffmpeg, d, &["-f", "lavfi", "-i", &sine(660, 2.0, 44100), "-ac", "2", "-c:a", "libmp3lame", "-b:a", "128k", "mp3 one.mp3"]);
    ff(&ffmpeg, d, &["-f", "lavfi", "-i", &sine(770, 2.0, 44100), "-ac", "2", "-c:a", "libmp3lame", "-b:a", "128k", "mp3 two.mp3"]);
    // an iPhone-style voice memo: mono AAC in an .m4a, with cover art
    ff(&ffmpeg, d, &["-f", "lavfi", "-i", &sine(880, 2.0, 48000), "-ac", "1", "-c:a", "aac", "memo plain.m4a"]);
    ff(&ffmpeg, d, &["-f", "lavfi", "-i", "color=c=red:s=64x64:d=1", "-frames:v", "1", "cover.png"]);
    ff(&ffmpeg, d, &["-i", "memo plain.m4a", "-i", "cover.png", "-map", "0:a", "-map", "1:v", "-c:a", "copy", "-c:v", "mjpeg", "-disposition:v:0", "attached_pic", "memo cover.m4a"]);
    ff(&ffmpeg, d, &["-f", "lavfi", "-i", &sine(990, 2.0, 48000), "-ac", "1", "-c:a", "aac", "memo two.m4a"]);
    write_amr(&d.join("old note 1.amr"), 100, 7); // 2 s
    write_amr(&d.join("old note 2.amr"), 150, 9); // 3 s
    ff(&ffmpeg, d, &["-i", "old note 1.amr", "-c", "copy", "old note.3gp"]); // audio-only 3GP

    let cx = Ctx { ffmpeg: ffmpeg.clone(), ffprobe: ffprobe.clone(), queue: Queue::new(None, || {}), out_dir: out_dir.clone() };
    let p = |n: &str| d.join(n);

    // 1. lossless: matching MP3s -> one MP3 with a chapter per file
    let (pl, v, _) = cx.join("lossless mp3", &[&p("mp3 one.mp3"), &p("mp3 two.mp3")], AudioFormat::Same, AudioJoinMethod::Auto, AudioEncode::default());
    assert!(pl.copy);
    assert_eq!(stream0(&v)["codec_name"], "mp3");
    assert_eq!(chapter_titles(&v), ["mp3 one", "mp3 two"]);

    // 2. lossless: matching WAVs -> WAV (no chapters in WAV)
    let (pl, v, _) = cx.join("lossless wav", &[&p("wav one 'a'.wav"), &p("wav two.wav")], AudioFormat::Same, AudioJoinMethod::Auto, AudioEncode::default());
    assert!(pl.copy);
    assert_eq!(stream0(&v)["codec_name"], "pcm_s16le");
    assert!((duration(&v) - 5.0).abs() < 0.05);

    // 3. lossless: two AAC voice memos -> M4A (the cover art on the first is not carried over)
    let (pl, v, _) = cx.join("lossless m4a", &[&p("memo cover.m4a"), &p("memo two.m4a")], AudioFormat::Same, AudioJoinMethod::Auto, AudioEncode::default());
    assert!(pl.copy, "{:?}", pl.reasons);
    assert_eq!(count(&v, "audio"), 1);
    assert_eq!(count(&v, "video"), 0, "the cover art is not carried over");
    assert_eq!(chapter_titles(&v), ["memo cover", "memo two"]);

    // 4. lossless: AMR voice notes -> MKA keeps the AMR audio as it is
    let (pl, v, _) = cx.join("lossless amr mka", &[&p("old note 1.amr"), &p("old note 2.amr")], AudioFormat::Mka, AudioJoinMethod::Auto, AudioEncode::default());
    assert!(pl.copy);
    assert_eq!(stream0(&v)["codec_name"], "amr_nb");
    assert_eq!(chapter_titles(&v), ["old note 1", "old note 2"]);

    // 5. AMR with "Same": M4A can't hold AMR -> re-encoded to AAC, 8 kHz mono kept
    let (pl, v, _) = cx.join("amr to m4a", &[&p("old note 1.amr"), &p("old note 2.amr")], AudioFormat::Same, AudioJoinMethod::Auto, AudioEncode::default());
    assert!(!pl.copy);
    let s = stream0(&v);
    assert_eq!((s["codec_name"].as_str(), s["sample_rate"].as_str(), s["channels"].as_u64()), (Some("aac"), Some("8000"), Some(1)));

    // 6. everything mixed -> M4A: wav (44.1 stereo) + mp3 + memo (48k mono, cover art) + amr + audio-only 3gp
    let (pl, v, _) = cx.join(
        "mixed m4a",
        &[&p("wav one 'a'.wav"), &p("mp3 one.mp3"), &p("memo cover.m4a"), &p("old note 2.amr"), &p("old note.3gp")],
        AudioFormat::M4a,
        AudioJoinMethod::Auto,
        AudioEncode::default(),
    );
    assert!(!pl.copy);
    let s = stream0(&v);
    assert_eq!((s["codec_name"].as_str(), s["sample_rate"].as_str(), s["channels"].as_u64()), (Some("aac"), Some("48000"), Some(2)));
    assert_eq!((count(&v, "audio"), count(&v, "video")), (1, 0));
    assert_eq!(chapter_titles(&v).len(), 5);

    // 7. forced re-encode to MP3, Opus, FLAC and WAV from mixed sources
    for (fmt, codec) in [(AudioFormat::Mp3, "mp3"), (AudioFormat::Opus, "opus"), (AudioFormat::Flac, "flac"), (AudioFormat::Wav, "pcm_s16le")] {
        let (pl, v, _) = cx.join(&format!("mixed {fmt:?}"), &[&p("wav two.wav"), &p("memo two.m4a"), &p("old note 1.amr")], fmt, AudioJoinMethod::Auto, AudioEncode::default());
        assert!(!pl.copy);
        assert_eq!(stream0(&v)["codec_name"], codec, "{fmt:?}");
    }
    // ... and chapters where the container has them
    let (_, v, _) = cx.join("opus chapters", &[&p("wav two.wav"), &p("old note 1.amr")], AudioFormat::Opus, AudioJoinMethod::Auto, AudioEncode::default());
    assert_eq!(chapter_titles(&v), ["wav two", "old note 1"]);

    // 8. matching files, but "always re-encode"
    let (pl, v, _) = cx.join("forced reencode", &[&p("mp3 one.mp3"), &p("mp3 two.mp3")], AudioFormat::Same, AudioJoinMethod::Reencode, AudioEncode::default());
    assert!(!pl.copy);
    assert_eq!(stream0(&v)["codec_name"], "mp3");

    // 8b. VBR quality (V2): libmp3lame -q:a 2, no -b:a, and a real encode
    let mp3 = Mp3Settings { mode: Mp3RateMode::Vbr, quality: 2 };
    let argv = audio_join::build(&AudioJoinParams {
        inputs: [&p("wav one 'a'.wav"), &p("wav two.wav")].iter().map(|f| cx.input(f)).collect(),
        output: cx.out_dir.join("argv-only.mp3"),
        format: AudioFormat::Mp3,
        method: AudioJoinMethod::Auto,
        chapters_per_file: false,
        audio: AudioEncode::default(),
        mp3,
        list_file: ffenc::cmd::join::temp_list_path(),
        chapter_file: ffenc::cmd::chapters::temp_chapter_path(),
    }).unwrap().args;
    assert!(argv.windows(2).any(|w| w == ["-c:a", "libmp3lame"]), "{argv:?}");
    assert!(argv.windows(2).any(|w| w == ["-q:a", "2"]), "{argv:?}");
    assert!(!argv.iter().any(|a| a == "-b:a"), "{argv:?}");
    let (pl, v, out) = cx.join_mp3("vbr q2", &[&p("wav one 'a'.wav"), &p("wav two.wav")], AudioFormat::Mp3, AudioJoinMethod::Auto, AudioEncode::default(), mp3);
    assert!(!pl.copy);
    assert_eq!(stream0(&v)["codec_name"], "mp3");
    assert!(out.metadata().unwrap().len() > 1000);

    // 9. gain +6 dB forces a re-encode and is audible; the limiter and loudness run
    let (_, _, plain) = cx.join("gain base", &[&p("wav one 'a'.wav"), &p("wav two.wav")], AudioFormat::Same, AudioJoinMethod::Auto, AudioEncode::default());
    let base = mean_db(&ffmpeg, &plain);
    let mut au = AudioEncode::default();
    au.gain_db = 6.0;
    au.limiter.enabled = true;
    let (pl, v, loud) = cx.join("gain limiter", &[&p("wav one 'a'.wav"), &p("wav two.wav")], AudioFormat::Same, AudioJoinMethod::Auto, au);
    assert!(!pl.copy);
    assert_eq!(stream0(&v)["codec_name"], "pcm_s16le");
    let gained = mean_db(&ffmpeg, &loud);
    assert!((gained - base - 6.0).abs() < 0.6, "gain: {base} dB -> {gained} dB");

    let mut au = AudioEncode::default();
    au.loudness.enabled = true;
    let (pl, v, _) = cx.join("loudness", &[&p("wav one 'a'.wav"), &p("memo two.m4a")], AudioFormat::Flac, AudioJoinMethod::Auto, au);
    assert!(!pl.copy);
    assert_eq!(stream0(&v)["codec_name"], "flac");

    let _ = std::fs::remove_dir_all(&dir);
}

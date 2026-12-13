//! "Convert audio" end to end with the real ffmpeg, through the real job queue: a tagged MP3 with
//! cover art, a tagged MP3 without, a FLAC with a PNG cover, an M4A and an Opus file (tags on the
//! stream) go to MP3 (VBR and CBR), FLAC, WAV, AAC, Opus and Ogg Vorbis. Checks that every job exits
//! cleanly, that tags and cover art survive where the format holds them, that audio-only formats never
//! choke on a cover, and that a file is never written over itself. Skips (passes) when ffmpeg is not on PATH.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use ffenc::cmd::audio_convert::{self, ConvertFormat, ConvertInput, ConvertParams, ConvertQuality, WavDepth};
use ffenc::cmd::audio_join::{Mp3RateMode, Mp3Settings};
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
    let out = Command::new(ffprobe).args(["-v", "error", "-show_streams", "-show_format", "-of", "json"]).arg(file).output().unwrap();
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

/// Every tag of the file and of its audio stream, keys in lower case (Ogg and Opus keep theirs on the stream).
fn tags(v: &Value) -> std::collections::BTreeMap<String, String> {
    let mut m = std::collections::BTreeMap::new();
    let mut take = |o: &Value| {
        if let Some(t) = o.get("tags").and_then(|t| t.as_object()) {
            for (k, val) in t {
                m.insert(k.to_lowercase(), val.as_str().unwrap_or("").to_string());
            }
        }
    };
    take(&v["format"]);
    for s in v["streams"].as_array().unwrap() {
        if s["codec_type"] == "audio" {
            take(s);
        }
    }
    m
}

fn audio(v: &Value) -> &Value {
    v["streams"].as_array().unwrap().iter().find(|s| s["codec_type"] == "audio").unwrap()
}
fn covers(v: &Value) -> Vec<&Value> {
    v["streams"].as_array().unwrap().iter().filter(|s| s["codec_type"] == "video" && s["disposition"]["attached_pic"] == 1).collect()
}
fn video_count(v: &Value) -> usize {
    v["streams"].as_array().unwrap().iter().filter(|s| s["codec_type"] == "video").count()
}

const TAGS: [(&str, &str); 7] = [("title", "Song It's T"), ("artist", "Art Ist"), ("album", "The Alb"), ("track", "3"), ("date", "2020"), ("genre", "Rock"), ("comment", "Hi there")];

fn assert_tags(t: &std::collections::BTreeMap<String, String>, what: &str) {
    for (k, want) in TAGS {
        assert_eq!(t.get(k).map(String::as_str), Some(want), "{what}: tag {k} in {t:?}");
    }
}

struct Ctx {
    ffmpeg: PathBuf,
    ffprobe: PathBuf,
    queue: Queue,
    dir: PathBuf,
}

impl Ctx {
    fn input(&self, p: &Path) -> ConvertInput {
        ConvertInput::from_info(p, &probe::probe_basic(&self.ffprobe, p).unwrap()).unwrap()
    }
    /// Convert `src` and return (ffprobe json, output path, the command's warnings).
    fn convert(&self, tag: &str, src: &Path, format: ConvertFormat, quality: ConvertQuality, audio: AudioEncode) -> (Value, PathBuf, Vec<String>) {
        let input = self.input(src);
        let output = self.dir.join(format!("out it's {tag}.{}", format.ext()));
        let pr = ConvertParams { input, output: output.clone(), format, quality, audio: audio.clone() };
        let cmd = audio_convert::build(&pr).unwrap();
        let warnings = cmd.warnings.clone();
        let log = self.dir.join(format!("log {tag}.log"));
        let st = run(&self.queue, &self.ffmpeg, JobSpec::new("convert", cmd, output.clone(), log.clone(), pr.input.duration_s));
        assert_eq!(st, JobStatus::Done, "{tag}: {}", std::fs::read_to_string(&log).unwrap_or_default());
        assert!(output.is_file(), "{tag}: no output");
        let v = probe_json(&self.ffprobe, &output);
        let d: f64 = v["format"]["duration"].as_str().unwrap().parse().unwrap();
        assert!((d - 2.0).abs() < 0.3, "{tag}: duration {d}");
        eprintln!("{tag}: {} {} Hz {} ch, {} cover(s), {} tags", audio_of(&v, "codec_name"), audio_of(&v, "sample_rate"), audio_of(&v, "channels"), covers(&v).len(), tags(&v).len());
        (v, output, warnings)
    }
}

fn audio_of(v: &Value, key: &str) -> String {
    audio(v)[key].to_string().trim_matches('"').to_string()
}

#[test]
fn convert_audio_real_ffmpeg() {
    let (Some(ffmpeg), Some(ffprobe)) = (which("ffmpeg"), which("ffprobe")) else {
        eprintln!("ffmpeg/ffprobe not on PATH – skipping");
        return;
    };
    let dir = std::env::temp_dir().join(format!("ffenc convert it's ünï {}", ffenc::util::unique_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cx = Ctx { ffmpeg: ffmpeg.clone(), ffprobe, queue: Queue::new(None, || {}), dir: dir.clone() };

    // sources: 2 s of a tone
    ff(&ffmpeg, &dir, &["-f", "lavfi", "-i", "sine=frequency=440:duration=2:sample_rate=44100", "-ac", "2", "plain.wav"]);
    ff(&ffmpeg, &dir, &["-f", "lavfi", "-i", "color=c=red:s=64x64:d=1", "-frames:v", "1", "cover.jpg"]);
    ff(&ffmpeg, &dir, &["-f", "lavfi", "-i", "color=c=blue:s=64x64:d=1", "-frames:v", "1", "cover.png"]);
    let mut meta: Vec<String> = vec![];
    for (k, v) in TAGS {
        meta.push("-metadata".into());
        meta.push(format!("{k}={v}"));
    }
    let m: Vec<&str> = meta.iter().map(String::as_str).collect();
    let run_ff = |args: Vec<&str>| ff(&ffmpeg, &dir, &args);
    // tagged MP3 with a JPEG cover (ID3v2.3), the same without a cover
    run_ff([&["-i", "plain.wav", "-i", "cover.jpg", "-map", "0:a", "-map", "1:v", "-c:a", "libmp3lame", "-q:a", "4", "-c:v", "copy", "-id3v2_version", "3", "-disposition:v", "attached_pic"][..], &m, &["with cover.mp3"]].concat());
    run_ff([&["-i", "plain.wav", "-c:a", "libmp3lame", "-q:a", "4", "-id3v2_version", "3"][..], &m, &["bare.mp3"]].concat());
    // FLAC with a PNG cover, an M4A with a JPEG cover, an Opus file (tags on the stream)
    run_ff([&["-i", "plain.wav", "-i", "cover.png", "-map", "0:a", "-map", "1:v", "-c:a", "flac", "-c:v", "copy", "-disposition:v", "attached_pic"][..], &m, &["png cover.flac"]].concat());
    run_ff([&["-i", "plain.wav", "-i", "cover.jpg", "-map", "0:a", "-map", "1:v", "-c:a", "aac", "-b:a", "128k", "-c:v", "copy", "-disposition:v", "attached_pic"][..], &m, &["voice.m4a"]].concat());
    run_ff([&["-i", "plain.wav", "-c:a", "libopus", "-b:a", "96k"][..], &m, &["tagged.opus"]].concat());
    let with_cover = dir.join("with cover.mp3");
    let no_cover = dir.join("bare.mp3");
    assert_eq!(covers(&probe_json(&cx.ffprobe, &with_cover)).len(), 1, "the source really has a cover");
    assert_eq!(video_count(&probe_json(&cx.ffprobe, &no_cover)), 0);

    let vbr = ConvertQuality { mp3: Mp3Settings { mode: Mp3RateMode::Vbr, quality: 2 }, ..Default::default() };
    let cbr = ConvertQuality::default();
    let none = AudioEncode::default();

    // ---- MP3 VBR and CBR from a file with tags and cover art
    let (v, out, w) = cx.convert("mp3 vbr", &with_cover, ConvertFormat::Mp3, vbr, none.clone());
    assert_eq!(audio_of(&v, "codec_name"), "mp3");
    assert_tags(&tags(&v), "mp3 vbr");
    assert_eq!(covers(&v).len(), 1, "cover art kept in MP3");
    let head = std::fs::read(&out).unwrap();
    assert_eq!(&head[..4], b"ID3\x03", "ID3v2.3 header");
    let vbr_kbps: f64 = v["format"]["bit_rate"].as_str().unwrap().parse::<f64>().unwrap() / 1000.0;
    assert!(vbr_kbps > 5.0 && (vbr_kbps - 192.0).abs() > 10.0, "VBR follows the sound (a plain tone needs far less than 192), got {vbr_kbps}");
    assert!(w[0].starts_with("MP3 V2 VBR"), "{w:?}");
    assert!(w.iter().any(|x| x.contains("already compressed")), "mp3 -> mp3 is lossy to lossy: {w:?}");

    let (v, out, _) = cx.convert("mp3 cbr", &with_cover, ConvertFormat::Mp3, cbr, none.clone());
    assert_tags(&tags(&v), "mp3 cbr");
    assert_eq!(covers(&v).len(), 1);
    assert_eq!(&std::fs::read(&out).unwrap()[..4], b"ID3\x03");
    let kbps: f64 = audio(&v)["bit_rate"].as_str().unwrap().parse::<f64>().unwrap() / 1000.0;
    assert!((kbps - 192.0).abs() < 2.0, "CBR 192, got {kbps}");

    // ---- FLAC, WAV: lossless; FLAC keeps the cover, WAV can't
    let (v, _, _) = cx.convert("flac", &with_cover, ConvertFormat::Flac, ConvertQuality { flac_level: 8, ..Default::default() }, none.clone());
    assert_eq!(audio_of(&v, "codec_name"), "flac");
    assert_tags(&tags(&v), "flac");
    assert_eq!(covers(&v).len(), 1, "cover art kept in FLAC");
    let (v, _, w) = cx.convert("wav", &with_cover, ConvertFormat::Wav, ConvertQuality::default(), none.clone());
    assert_eq!(audio_of(&v, "codec_name"), "pcm_s16le");
    assert_eq!(video_count(&v), 0, "a cover never reaches a WAV");
    assert_tags(&tags(&v), "wav");
    assert!(w.iter().any(|x| x.contains("can't hold a cover picture")), "{w:?}");
    let (v, _, _) = cx.convert("wav24", &with_cover, ConvertFormat::Wav, ConvertQuality { wav: WavDepth::Bits24, ..Default::default() }, none.clone());
    assert_eq!(audio_of(&v, "codec_name"), "pcm_s24le");

    // ---- AAC keeps the cover; Opus and Ogg Vorbis drop it without failing, tags stay
    let (v, _, _) = cx.convert("aac", &with_cover, ConvertFormat::Aac, ConvertQuality::default(), none.clone());
    assert_eq!(audio_of(&v, "codec_name"), "aac");
    assert_tags(&tags(&v), "m4a");
    assert_eq!(covers(&v).len(), 1, "cover art kept in M4A");
    let (v, _, _) = cx.convert("opus", &with_cover, ConvertFormat::Opus, ConvertQuality::default(), none.clone());
    assert_eq!(audio_of(&v, "codec_name"), "opus");
    assert_eq!(video_count(&v), 0);
    assert_tags(&tags(&v), "opus");
    let (v, _, _) = cx.convert("vorbis", &with_cover, ConvertFormat::Vorbis, ConvertQuality::default(), none.clone());
    assert_eq!(audio_of(&v, "codec_name"), "vorbis");
    assert_eq!(video_count(&v), 0);
    assert_tags(&tags(&v), "vorbis");

    // ---- a file with NO cover art goes everywhere without error and without a picture
    for f in ConvertFormat::ALL {
        let (v, _, w) = cx.convert(&format!("nocover {f:?}"), &no_cover, f, ConvertQuality::default(), none.clone());
        assert_eq!(video_count(&v), 0, "{f:?}");
        assert_tags(&tags(&v), &format!("no cover -> {f:?}"));
        assert!(!w.iter().any(|x| x.contains("cover")), "{f:?}: {w:?}");
    }

    // ---- other sources: PNG cover in FLAC, M4A, Opus (tags on the stream) -> MP3 / FLAC
    let (v, _, _) = cx.convert("png flac to mp3", &dir.join("png cover.flac"), ConvertFormat::Mp3, vbr, none.clone());
    assert_tags(&tags(&v), "flac -> mp3");
    assert_eq!(covers(&v).len(), 1, "a PNG cover is kept too");
    let (v, _, _) = cx.convert("png flac to m4a", &dir.join("png cover.flac"), ConvertFormat::Aac, cbr, none.clone());
    assert_eq!(covers(&v).len(), 1);
    let (v, _, _) = cx.convert("m4a to mp3", &dir.join("voice.m4a"), ConvertFormat::Mp3, vbr, none.clone());
    assert_tags(&tags(&v), "m4a -> mp3");
    assert_eq!(covers(&v).len(), 1);
    assert!(!tags(&v).contains_key("major_brand"), "the MP4 container's labels are not tags: {:?}", tags(&v));
    let (v, _, _) = cx.convert("opus to flac", &dir.join("tagged.opus"), ConvertFormat::Flac, cbr, none.clone());
    assert_tags(&tags(&v), "opus -> flac");
    let (v, _, _) = cx.convert("opus to mp3", &dir.join("tagged.opus"), ConvertFormat::Mp3, cbr, none.clone());
    assert_tags(&tags(&v), "opus -> mp3 (stream tags move to the file)");

    // ---- Convert to mono + gain + limiter through the shared chain
    let mut a = AudioEncode { mono: true, gain_db: -3.0, ..Default::default() };
    let (v, _, _) = cx.convert("mono gain", &with_cover, ConvertFormat::Flac, cbr, a.clone());
    assert_eq!(audio_of(&v, "channels"), "1");
    assert_tags(&tags(&v), "mono flac");
    a.limiter = ffenc::cmd::common::PeakLimiter { enabled: true, ..Default::default() };
    let (v, _, _) = cx.convert("mono limiter opus", &with_cover, ConvertFormat::Opus, cbr, a);
    assert_eq!(audio_of(&v, "channels"), "1");

    // ---- loudness normalisation: the measure pass runs with the cover mapped, then the encode
    let a = AudioEncode { loudness: ffenc::cmd::loudnorm::LoudnessNorm { enabled: true, ..Default::default() }, ..Default::default() };
    let (v, _, w) = cx.convert("loudness", &with_cover, ConvertFormat::Mp3, vbr, a);
    assert_eq!(covers(&v).len(), 1);
    assert_tags(&tags(&v), "loudness mp3");
    assert!(w.iter().any(|x| x.contains("Loudness is measured in a first pass")), "{w:?}");

    // ---- a stereo file's channels are kept by default; a mono source stays mono
    ff(&ffmpeg, &dir, &["-f", "lavfi", "-i", "sine=frequency=330:duration=2:sample_rate=48000", "-ac", "1", "mono src.wav"]);
    let (v, _, _) = cx.convert("mono source", &dir.join("mono src.wav"), ConvertFormat::Aac, cbr, none.clone());
    assert_eq!(audio_of(&v, "channels"), "1");
    let (v, _, _) = cx.convert("stereo kept", &with_cover, ConvertFormat::Opus, cbr, none.clone());
    assert_eq!(audio_of(&v, "channels"), "2");

    // ---- the guard: MP3 -> MP3 in the same folder with no suffix is saved as _converted, the source is untouched
    let before = std::fs::read(&with_cover).unwrap();
    let all = vec![with_cover.clone()];
    let (target, note) = audio_convert::output_path(&with_cover, &all, "", "", "mp3", &[]);
    assert_eq!(target, dir.join("with cover_converted.mp3"));
    assert!(note.unwrap().contains("saved as with cover_converted.mp3"));
    let pr = ConvertParams { input: cx.input(&with_cover), output: target.clone(), format: ConvertFormat::Mp3, quality: vbr, audio: AudioEncode::default() };
    let cmd = audio_convert::build(&pr).unwrap();
    let st = run(&cx.queue, &ffmpeg, JobSpec::new("convert", cmd, target.clone(), dir.join("guard.log"), Some(2.0)));
    assert_eq!(st, JobStatus::Done);
    assert!(target.is_file());
    assert_eq!(std::fs::read(&with_cover).unwrap(), before, "the source file is untouched");
    // and the builder itself refuses to write over its source
    let bad = ConvertParams { output: with_cover.clone(), ..pr };
    assert!(audio_convert::build(&bad).unwrap_err().contains("overwrite its own source"));

    let _ = std::fs::remove_dir_all(&dir);
}

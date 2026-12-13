//! Convert audio: any number of audio files into MP3, FLAC, WAV, AAC (M4A), Opus or Ogg Vorbis,
//! one job per file. Tags always come along; cover art does for MP3, FLAC and M4A. The output
//! never overwrites its own source. The shared Advanced audio section (gain, compressor, loudness,
//! limiter) and Convert to mono behave as everywhere else.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui::{self, RichText};
use serde::{Deserialize, Serialize};

use super::join_audio::mp3_rate_ui;
use super::{default_audio, restore, Ctx, Mode, Plan};
use crate::ui::common::*;
use crate::ui::intake::{self, FileList};
use crate::ui::option_tips;
use ffenc::cmd::audio_convert::{self, ConvertFormat, ConvertInput, ConvertParams, ConvertQuality, WavDepth};
use ffenc::cmd::common::AudioEncode;
use ffenc::ffmpeg::probe;
use ffenc::ffmpeg::runner::JobSpec;
use ffenc::settings::Settings;
use ffenc::util::{fmt_hms, has_ext, ANY_AUDIO_EXTS};

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct State {
    files: Vec<String>,
    /// Blank = the folder each file is in.
    out_dir: String,
    /// Added to the file name before the extension. Blank by default.
    suffix: String,
    format: ConvertFormat,
    quality: ConvertQuality,
    /// Mono, gain, compressor, loudness and limiter. The bitrate and codec fields are not used here.
    audio: AudioEncode,
}

impl Default for State {
    fn default() -> Self {
        State { files: vec![], out_dir: String::new(), suffix: String::new(), format: ConvertFormat::Mp3, quality: ConvertQuality::default(), audio: AudioEncode::default() }
    }
}

enum Probe {
    Busy(Bg<Result<ConvertInput, String>>),
    Done(Result<ConvertInput, String>),
}

fn probed<'a>(probes: &'a HashMap<PathBuf, Probe>, f: &str) -> Option<&'a Result<ConvertInput, String>> {
    match probes.get(Path::new(f)) {
        Some(Probe::Done(r)) => Some(r),
        _ => None,
    }
}

fn is_audio(p: &Path) -> bool {
    has_ext(p, ANY_AUDIO_EXTS)
}

/// Characters a file name can't hold (the suffix goes into one).
const BAD_NAME_CHARS: [char; 9] = ['/', '\\', ':', '*', '?', '"', '<', '>', '|'];

#[derive(Default)]
pub struct AudioConvertMode {
    st: State,
    probes: HashMap<PathBuf, Probe>,
}

impl AudioConvertMode {
    fn poll(&mut self, cx: &Ctx) {
        for f in &self.st.files {
            let p = PathBuf::from(f);
            match self.probes.get(&p) {
                None => {
                    let pr = match cx.ffprobe {
                        Some(fp) => {
                            let (fp, q) = (fp.to_path_buf(), p.clone());
                            Probe::Busy(Bg::spawn(cx.egui, move || probe::probe_basic(&fp, &q).and_then(|i| ConvertInput::from_info(&q, &i))))
                        }
                        None => Probe::Done(Err("FFprobe not found – set the FFmpeg folder in Settings.".into())),
                    };
                    self.probes.insert(p, pr);
                }
                Some(Probe::Busy(b)) => {
                    if let Some(r) = b.poll() {
                        self.probes.insert(p, Probe::Done(r));
                    }
                }
                Some(Probe::Done(_)) => {}
            }
        }
    }

    fn inputs(&self) -> Result<Vec<ConvertInput>, String> {
        self.st
            .files
            .iter()
            .map(|f| match probed(&self.probes, f) {
                Some(Ok(i)) => Ok(i.clone()),
                Some(Err(e)) => Err(format!("{f}: {e}")),
                None => Err(format!("{}: still probing, try again in a moment", Path::new(f).file_name().unwrap_or_default().to_string_lossy())),
            })
            .collect()
    }

    /// Where each file will be written, and the notes for the ones that had to be renamed.
    fn outputs(&self) -> Vec<(PathBuf, Option<String>)> {
        let all: Vec<PathBuf> = self.st.files.iter().map(PathBuf::from).collect();
        let mut taken: Vec<PathBuf> = vec![];
        all.iter()
            .map(|f| {
                let (o, n) = audio_convert::output_path(f, &all, &self.st.out_dir, &self.st.suffix, self.st.format.ext(), &taken);
                taken.push(o.clone());
                (o, n)
            })
            .collect()
    }
}

impl Mode for AudioConvertMode {
    fn key(&self) -> &'static str {
        "audio_convert"
    }
    fn title(&self) -> &'static str {
        "Convert audio"
    }
    fn description(&self) -> &'static str {
        "Convert audio files to MP3, FLAC, WAV, AAC (M4A), Opus or Ogg Vorbis, one file after another. Tags and cover art are kept (MP3, FLAC, M4A); optional mono, gain, loudness and a limiter."
    }
    fn needs_encoders(&self) -> bool {
        false
    }
    fn run_fields(&self) -> &'static [&'static str] {
        &["files"]
    }
    fn ui(&mut self, ui: &mut egui::Ui, cx: &Ctx) {
        self.poll(cx);
        let list = FileList::new("convertaudiofiles", "Audio files to convert", "Audio files", ANY_AUDIO_EXTS, is_audio)
            .empty(
                "Drop audio files or a folder here, or use Add files…",
                "WAV, MP3, FLAC, M4A, AAC, OGG, Opus, MKA, AC3 and WMA. Every file becomes its own new file; the originals are never changed.",
            )
            .start_dir(&cx.settings.input_folder)
            .compact();
        list.show(ui, &mut self.st.files, |ui, f| {
            let input = probed(&self.probes, f);
            match input {
                Some(Ok(j)) => {
                    let d = j.duration_s.map(fmt_hms).unwrap_or_else(|| "?:??".into());
                    ui.label(RichText::new(d).monospace().color(crate::ui::theme::c().ok));
                }
                Some(Err(e)) => {
                    ui.label(RichText::new("error").color(crate::ui::theme::c().err)).on_hover_text(e);
                }
                None => {
                    ui.spinner();
                }
            }
            intake::file_name(ui, f);
            match input {
                Some(Ok(j)) => hint(ui, j.describe()),
                Some(Err(e)) => hint(ui, e.clone()),
                None => {}
            }
        });

        let ready: Vec<ConvertInput> = self.st.files.iter().filter_map(|f| probed(&self.probes, f).and_then(|r| r.as_ref().ok()).cloned()).collect();
        if !self.st.files.is_empty() {
            let pending = self.st.files.len() - ready.len();
            let total: f64 = ready.iter().filter_map(|i| i.duration_s).sum();
            ui.label(format!("{} file(s), total duration {}{}", self.st.files.len(), fmt_hms(total), if pending > 0 { format!(" ({pending} still probing or failed)") } else { String::new() }));
        }
        let fmt = self.st.format;
        if let Some(msg) = audio_convert::missing_encoder_warning(fmt, cx.encoders.as_ref()) {
            warn(ui, msg);
        }
        let lossy: Vec<&ConvertInput> = ready.iter().filter(|i| fmt.is_lossy() && audio_convert::is_lossy_codec(&i.codec)).collect();
        if !lossy.is_empty() {
            let what = if lossy.len() == 1 { format!("{} is", lossy[0].name()) } else { format!("{} of these files are", lossy.len()) };
            warn(ui, format!("{what} already compressed. Converting to {} compresses it again, which can lose a little quality. WAV or FLAC files sound best as the starting point.", fmt.short()));
        }
        let with_cover = ready.iter().filter(|i| i.cover.is_some()).count();
        if with_cover > 0 && !fmt.keeps_cover() {
            hint(ui, format!("{} can't hold a cover picture, so the cover art of {} file(s) is left out. MP3, FLAC and AAC (M4A) keep it.", fmt.short(), with_cover));
        }
        let renamed: Vec<String> = self.outputs().into_iter().filter_map(|(_, n)| n).collect();
        for n in renamed.iter().take(3) {
            warn(ui, n.clone());
        }
        if renamed.len() > 3 {
            hint(ui, format!("…and {} more files are renamed the same way.", renamed.len() - 3));
        }

        section(ui, "Output format");
        egui::Grid::new("convaudio_a").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            ui.horizontal(|ui| {
                row_label_tip(ui, "Output format", "What the converted files are. Each format is explained under the (?).");
                help_button(ui, "convert_formats", "About the output formats", "What each output format is for", option_tips::AUDIO_CONVERT_FORMATS, "FFENC_GUIDE_CONVERT_HELP");
            });
            ui.vertical(|ui| {
                egui::ComboBox::from_id_salt("convaudio_fmt").width(300.0).selected_text(self.st.format.label()).show_ui(ui, |ui| {
                    for f in ConvertFormat::ALL {
                        ui.selectable_value(&mut self.st.format, f, f.label());
                    }
                });
                hint(ui, if self.st.format.is_lossy() { "Lossy: small files, a little of the sound is thrown away." } else { "Lossless: the sound is kept exactly." });
            });
            ui.end_row();
            let q = &mut self.st.quality;
            match self.st.format {
                ConvertFormat::Mp3 => mp3_rate_ui(ui, "convaudio", &mut q.mp3_k, &mut q.mp3),
                ConvertFormat::Flac => {
                    row_label_tip(ui, "FLAC compression", "How hard FLAC works to make the file small. The sound is identical at every level; a higher level is only a little smaller and takes longer.");
                    ui.vertical(|ui| {
                        egui::ComboBox::from_id_salt("convaudio_flac").width(300.0).selected_text(ConvertQuality::flac_label(q.flac_level)).show_ui(ui, |ui| {
                            for l in 0..=ConvertQuality::FLAC_LEVEL_MAX {
                                ui.selectable_value(&mut q.flac_level, l, ConvertQuality::flac_label(l));
                            }
                        });
                        hint(ui, "Lossless at every level. A higher level is a little smaller and takes longer.");
                    });
                    ui.end_row();
                }
                ConvertFormat::Wav => {
                    row_label_tip(ui, "Sample size", "How finely each sample of the sound is stored. 16-bit is what CDs use and every player understands; 24-bit is for studio work and makes bigger files.");
                    ui.vertical(|ui| {
                        for d in [WavDepth::Bits16, WavDepth::Bits24] {
                            ui.radio_value(&mut q.wav, d, d.label());
                        }
                    });
                    ui.end_row();
                }
                ConvertFormat::Aac => bitrate_ui_ex(ui, "AAC bitrate", &mut q.aac_k, &[128, 160, 192, 256, 320], 8..=1024),
                ConvertFormat::Opus => {
                    bitrate_ui_ex(ui, "Opus bitrate", &mut q.opus_k, &[64, 96, 128, 160, 192, 256], 6..=510);
                    ui.label("");
                    hint(ui, "128 kb/s sounds great for music. 64 kb/s is plenty for speech.");
                    ui.end_row();
                }
                ConvertFormat::Vorbis => {
                    row_label_tip(ui, "Vorbis quality", "A higher number sounds better and makes a bigger file. Quality 6 (about 192 kb/s) is the usual choice.");
                    let cur = q.vorbis_q.clamp(3, 10);
                    egui::ComboBox::from_id_salt("convaudio_vorbis").width(300.0).selected_text(ConvertQuality::vorbis_label(cur)).show_ui(ui, |ui| {
                        for n in 3..=10u8 {
                            if ui.selectable_label(cur == n, ConvertQuality::vorbis_label(n)).clicked() {
                                q.vorbis_q = n;
                            }
                        }
                    });
                    ui.end_row();
                }
            }
            crate::ui::common::mono_row(ui, &mut self.st.audio, true);
            ui.horizontal(|ui| {
                row_label_tip(ui, "Tags and cover art", option_tips::AUDIO_CONVERT_TAGS.split("\n\n").next().unwrap_or(""));
                help_button(ui, "convert_tags", "About tags and cover art", "What is kept in the new files", option_tips::AUDIO_CONVERT_TAGS, "FFENC_GUIDE_CONVERT_TAGS_HELP");
            });
            ui.vertical(|ui| {
                ui.label("Kept automatically: title, artist, album, track, year, genre and comment.");
                hint(ui, if self.st.format.keeps_cover() { "The album picture is kept too." } else { "This format can't hold the album picture, so it is left out." });
            });
            ui.end_row();
            audio_filters_ui(ui, "convaudio", &mut self.st.audio);
        });

        section(ui, "Output");
        egui::Grid::new("convaudio_o").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            folder_row(ui, "ca_out", "Output folder", &mut self.st.out_dir, &cx.settings.output_folder, &cx.settings.recent_folders, crate::ui::common::OUTPUT_BLANK_HINT);
            row_label_tip(ui, "Name suffix", "Added to each file name before the extension, for example _mp3. Leave it blank to keep the name; if that would write over the original, _converted is added.");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.st.suffix).desired_width(160.0));
                hint(ui, "blank = same name, new extension");
            });
            ui.end_row();
        });
    }

    fn build(&mut self, cx: &Ctx) -> Result<Plan, String> {
        if self.st.files.is_empty() {
            return Err("Add at least one audio file to convert.".into());
        }
        for f in &self.st.files {
            if !Path::new(f).is_file() {
                return Err(format!("File not found: {f}"));
            }
        }
        if let Some(c) = self.st.suffix.chars().find(|c| BAD_NAME_CHARS.contains(c)) {
            return Err(format!("The name suffix can't contain “{c}”."));
        }
        let inputs = self.inputs()?;
        let outputs = self.outputs();
        let enc_warning = audio_convert::missing_encoder_warning(self.st.format, cx.encoders.as_ref());
        let mut jobs = vec![];
        for (input, (output, note)) in inputs.into_iter().zip(outputs) {
            let duration = input.duration_s;
            let label = format!("Convert {} -> {}", input.name(), output.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
            let pr = ConvertParams { input, output: output.clone(), format: self.st.format, quality: self.st.quality, audio: self.st.audio.clone() };
            let mut cmd = audio_convert::build(&pr)?;
            if let Some(n) = note {
                cmd.warnings.push(n);
            }
            if let Some(w) = &enc_warning {
                cmd.warnings.push(w.clone());
            }
            jobs.push(JobSpec::new(label, cmd, output.clone(), log_path_for(&output), duration));
        }
        let n = jobs.len();
        Ok(Plan { jobs, group: (n > 1).then(|| ("Convert audio".into(), false, 0)), notes: if n > 1 { vec![format!("Prepared {n} conversion job(s).")] } else { vec![] }, cpu_only: true })
    }

    fn on_drop(&mut self, paths: &[PathBuf], _cx: &Ctx) {
        intake::add_dropped(&mut self.st.files, paths, is_audio);
    }
    fn save(&self) -> serde_json::Value {
        serde_json::to_value(&self.st).unwrap_or_default()
    }
    fn load(&mut self, v: &serde_json::Value, s: &Settings) {
        self.st = restore(v, State { audio: default_audio(s), ..Default::default() });
        self.probes.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_preset_maps_to_this_mode_and_state_round_trips() {
        let f = ffenc::presets::factory("builtin-audio-convert").expect("built-in preset");
        assert_eq!((f.kind.as_str(), f.name.as_str(), f.category.as_str()), ("audio_convert", "Convert audio", "Audio"));
        let mut m = super::super::new_mode(&f.kind).expect("mode for the preset kind");
        assert_eq!(m.title(), "Convert audio");
        assert!(!m.needs_encoders());
        m.load(&serde_json::Value::Null, &Settings::default());
        let v = m.save();
        assert_eq!(v["format"], "Mp3");
        assert_eq!(v["suffix"], "");
        assert_eq!(v["out_dir"], "");
        assert_eq!(v["quality"]["opus_k"], 128);
        assert_eq!(v["quality"]["vorbis_q"], 6);
        assert_eq!(v["quality"]["flac_level"], 5);
        assert_eq!(v["audio"]["mono"], false);
        assert_eq!(m.run_fields(), &["files"]);
        // a saved choice comes back; a partial one keeps the defaults for the rest
        m.load(&serde_json::json!({ "format": "Opus", "quality": { "opus_k": 96 }, "audio": { "mono": true }, "suffix": "_opus" }), &Settings::default());
        let v = m.save();
        assert_eq!((v["format"].as_str(), v["quality"]["opus_k"].as_u64(), v["quality"]["aac_k"].as_u64(), v["suffix"].as_str()), (Some("Opus"), Some(96), Some(192), Some("_opus")));
        assert_eq!(v["audio"]["mono"], true);
    }

    #[test]
    fn drop_takes_audio_files_and_folders_only() {
        let dir = std::env::temp_dir().join(format!("ffenc_ca_{}", ffenc::util::unique_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut want = vec![];
        for n in ["track 10.mp3", "track 2.FLAC", "voice.m4a", "a.opus", "clip.mp4", "notes.txt", "pic.png", "memo.amr"] {
            std::fs::write(dir.join(n), b"x").unwrap();
            if matches!(n, "track 10.mp3" | "track 2.FLAC" | "voice.m4a" | "a.opus") {
                want.push(n.to_string());
            }
        }
        let mut m = AudioConvertMode::default();
        let egui_ctx = egui::Context::default();
        let settings = Settings::default();
        let cx = Ctx { settings: &settings, ffprobe: None, egui: &egui_ctx, has_xfade: None, encoders: None, ff: None, managed_encoders: None, switch_to_managed: None, get_managed: None };
        m.on_drop(&ffenc::util::expand_dropped(std::slice::from_ref(&dir)), &cx);
        let mut got: Vec<String> = m.st.files.iter().map(|f| Path::new(f).file_name().unwrap().to_string_lossy().into_owned()).collect();
        got.sort();
        want.sort();
        assert_eq!(got, want);
        let pos = |n: &str| m.st.files.iter().position(|f| f.ends_with(n)).unwrap();
        assert!(pos("track 2.FLAC") < pos("track 10.mp3"), "natural order");
        m.on_drop(&ffenc::util::expand_dropped(std::slice::from_ref(&dir)), &cx);
        assert_eq!(m.st.files.len(), want.len(), "the same files again add nothing");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn outputs_never_land_on_their_sources() {
        let mut m = AudioConvertMode::default();
        m.st.files = vec!["/music/a.mp3".into(), "/music/b.wav".into(), "/music/b.ogg".into()];
        // MP3 -> MP3 in the same folder with no suffix
        let o = m.outputs();
        assert_eq!(o[0].0, PathBuf::from("/music/a_converted.mp3"));
        assert!(o[0].1.as_deref().unwrap().contains("saved over the file it is converted from"));
        assert_eq!(o[1].0, PathBuf::from("/music/b.mp3"));
        assert_eq!(o[2].0, PathBuf::from("/music/b_2.mp3"), "b.wav and b.ogg would both be b.mp3");
        // a suffix keeps a.mp3 away from itself; b.wav and b.ogg still meet each other
        m.st.suffix = "_mp3".into();
        let o = m.outputs();
        assert_eq!((o[0].0.clone(), o[0].1.clone(), o[1].1.clone()), (PathBuf::from("/music/a_mp3.mp3"), None, None));
        assert_eq!(o[2].0, PathBuf::from("/music/b_mp3_2.mp3"));
        m.st.files.pop();
        assert!(m.outputs().iter().all(|(_, n)| n.is_none()));
        m.st.out_dir = "/out".into();
        assert_eq!(m.outputs()[0].0, PathBuf::from("/out/a_mp3.mp3"));
    }

    #[test]
    fn a_bad_suffix_is_refused_before_anything_is_built() {
        let dir = std::env::temp_dir().join(format!("ffenc_cb_{}", ffenc::util::unique_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.wav");
        std::fs::write(&f, b"x").unwrap();
        let mut m = AudioConvertMode::default();
        m.st.files = vec![f.to_string_lossy().into_owned()];
        m.st.suffix = "a/b".into();
        let egui_ctx = egui::Context::default();
        let settings = Settings::default();
        let cx = Ctx { settings: &settings, ffprobe: None, egui: &egui_ctx, has_xfade: None, encoders: None, ff: None, managed_encoders: None, switch_to_managed: None, get_managed: None };
        assert!(m.build(&cx).err().unwrap().contains("suffix"));
        m.st.files.clear();
        assert!(m.build(&cx).err().unwrap().contains("at least one"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

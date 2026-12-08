//! Join audio files: several audio-only files (wav, mp3, flac, m4a, phone voice notes such as
//! .amr / .3ga / .opus) into one audio file. Lossless when the files allow it, otherwise a
//! re-encode; gain, loudness and the limiter (the shared Advanced audio section) force a re-encode.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui::{self, RichText};
use serde::{Deserialize, Serialize};

use super::join::{drag_handle, modified, move_item};
use super::{default_audio, restore, Ctx, Mode, Plan};
use crate::ui::common::*;
use crate::ui::option_tips;
use ffenc::cmd::audio_join::{self, AudioFormat, AudioJoinInput, AudioJoinMethod, AudioJoinParams, Mp3RateMode, Mp3Settings};
use ffenc::cmd::common::AudioEncode;
use ffenc::ffmpeg::probe;
use ffenc::ffmpeg::runner::JobSpec;
use ffenc::settings::Settings;
use ffenc::util::{fmt_hms, is_join_audio, stem, JOIN_AUDIO_EXTS, JOIN_AUDIO_FILTER_NAME};

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct State {
    files: Vec<String>,
    out_dir: String,
    out_name: String,
    last_auto: String,
    suffix: String,
    format: AudioFormat,
    method: AudioJoinMethod,
    chapters_per_file: bool,
    /// Bitrate, gain, compressor, loudness and limiter. The codec fields are not used here.
    audio: AudioEncode,
    /// CBR vs VBR quality, used only when the output is MP3 and the join is a re-encode.
    #[serde(default)]
    mp3: Mp3Settings,
}

impl Default for State {
    fn default() -> Self {
        State {
            files: vec![],
            out_dir: String::new(),
            out_name: String::new(),
            last_auto: String::new(),
            suffix: "_joined".into(),
            format: AudioFormat::Same,
            method: AudioJoinMethod::Auto,
            chapters_per_file: true,
            audio: AudioEncode::default(),
            mp3: Mp3Settings::default(),
        }
    }
}

enum Probe {
    Busy(Bg<Result<AudioJoinInput, String>>),
    Done(Result<AudioJoinInput, String>),
}

#[derive(Default)]
pub struct JoinAudioMode {
    st: State,
    probes: HashMap<PathBuf, Probe>,
}

impl JoinAudioMode {
    fn add(&mut self, paths: impl IntoIterator<Item = PathBuf>) {
        for p in paths {
            let sp = s(&p);
            if p.is_file() && is_join_audio(&p) && !self.st.files.contains(&sp) {
                self.st.files.push(sp);
            }
        }
        self.update_name();
    }
    /// The format the output will have, once the first file is known.
    fn resolved_format(&self) -> AudioFormat {
        let first: Vec<AudioJoinInput> = self.st.files.first().and_then(|f| self.input(f)).and_then(|r| r.as_ref().ok()).cloned().into_iter().collect();
        audio_join::resolve_format(self.st.format, &first)
    }
    fn update_name(&mut self) {
        if let Some(f) = self.st.files.first() {
            let n = format!("{}{}.{}", stem(Path::new(f)), self.st.suffix, self.resolved_format().ext());
            auto_name(&mut self.st.out_name, &mut self.st.last_auto, n);
        }
    }
    fn poll(&mut self, cx: &Ctx) {
        for f in &self.st.files {
            let p = PathBuf::from(f);
            match self.probes.get(&p) {
                None => {
                    let pr = match cx.ffprobe {
                        Some(fp) => {
                            let (fp, q) = (fp.to_path_buf(), p.clone());
                            Probe::Busy(Bg::spawn(cx.egui, move || probe::probe_basic(&fp, &q).and_then(|i| AudioJoinInput::from_info(&q, &i))))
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
    fn input(&self, f: &str) -> Option<&Result<AudioJoinInput, String>> {
        match self.probes.get(Path::new(f)) {
            Some(Probe::Done(r)) => Some(r),
            _ => None,
        }
    }
    fn inputs(&self) -> Result<Vec<AudioJoinInput>, String> {
        self.st
            .files
            .iter()
            .map(|f| match self.input(f) {
                Some(Ok(i)) => Ok(i.clone()),
                Some(Err(e)) => Err(format!("{f}: {e}")),
                None => Err(format!("{}: still probing, try again in a moment", Path::new(f).file_name().unwrap_or_default().to_string_lossy())),
            })
            .collect()
    }
}

impl Mode for JoinAudioMode {
    fn key(&self) -> &'static str {
        "join_audio"
    }
    fn title(&self) -> &'static str {
        "Join audio files"
    }
    fn description(&self) -> &'static str {
        "Join several audio files (WAV, MP3, FLAC, M4A, Opus, phone voice notes such as AMR) into one: lossless when they match, otherwise re-encoded. Gain, loudness and a limiter are available."
    }
    fn needs_encoders(&self) -> bool {
        false
    }
    fn run_fields(&self) -> &'static [&'static str] {
        &["files", "out_name", "last_auto"]
    }
    fn ui(&mut self, ui: &mut egui::Ui, cx: &Ctx) {
        self.poll(cx);
        if !self.st.files.is_empty() {
            // follows the format once the first file has been probed
            self.update_name();
        }
        let hovering = files_hovering(ui.ctx());
        section(ui, "Files (joined top to bottom)");
        ui.horizontal_wrapped(|ui| {
            if ui.button("Add files…").clicked() {
                let mut d = rfd::FileDialog::new().add_filter(JOIN_AUDIO_FILTER_NAME, JOIN_AUDIO_EXTS).add_filter("All files", &["*"]);
                if !cx.settings.input_folder.is_empty() {
                    d = d.set_directory(&cx.settings.input_folder);
                }
                if let Some(mut v) = d.pick_files() {
                    ffenc::util::natural_sort_paths(&mut v);
                    self.add(v);
                }
            }
            if ui.button("Add folder…").clicked() {
                if let Some(d) = rfd::FileDialog::new().pick_folder() {
                    self.add(ffenc::util::expand_dropped(&[d]));
                }
            }
            ui.separator();
            let some = !self.st.files.is_empty();
            if ui.add_enabled(some, egui::Button::new("Sort by name")).on_hover_text("Natural order: file2 before file10").clicked() {
                self.st.files.sort_by(|a, b| ffenc::util::natural_cmp(&stem(Path::new(a)), &stem(Path::new(b))).then_with(|| ffenc::util::natural_cmp(a, b)));
                self.update_name();
            }
            if ui.add_enabled(some, egui::Button::new("Sort by modified date")).on_hover_text("Oldest first – handy for voice notes in the order you recorded them").clicked() {
                self.st.files.sort_by_key(|f| modified(f));
                self.update_name();
            }
            if ui.add_enabled(some, egui::Button::new("Reverse")).clicked() {
                self.st.files.reverse();
                self.update_name();
            }
            if ui.add_enabled(some, egui::Button::new("Clear")).clicked() {
                self.st.files.clear();
            }
        });

        // the list (also the drop zone)
        let frame = egui::Frame::group(ui.style()).inner_margin(6.0);
        let out = frame.show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if self.st.files.is_empty() {
                ui.add_space(18.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("Drop audio files or a folder here, or use Add files…").size(15.0));
                    hint(ui, "WAV, MP3, FLAC, M4A, AAC, Opus, OGG and phone voice notes (M4A from iPhone and Samsung, AMR, 3GA, 3GP, WhatsApp Opus). Files are added in natural name order; drag the dotted grip or use ⬆ ⬇ to reorder.");
                });
                ui.add_space(18.0);
                return;
            }
            let mut action: Option<(usize, usize)> = None; // (from, before)
            let mut remove: Option<usize> = None;
            let n = self.st.files.len();
            egui::ScrollArea::vertical().max_height(300.0).id_salt("joinaudiofiles").show(ui, |ui| {
                for i in 0..n {
                    let f = self.st.files[i].clone();
                    let row = ui.horizontal(|ui| {
                        let h = drag_handle(ui);
                        h.dnd_set_drag_payload(i);
                        ui.label(RichText::new(format!("{:>2}.", i + 1)).monospace());
                        if icon_button(ui, i > 0, "⬆", &format!("Move file {} up", i + 1)).clicked() {
                            action = Some((i, i - 1));
                        }
                        if icon_button(ui, i + 1 < n, "⬇", &format!("Move file {} down", i + 1)).clicked() {
                            action = Some((i, i + 2));
                        }
                        if icon_button(ui, true, "✖", &format!("Remove file {} from the list", i + 1)).clicked() {
                            remove = Some(i);
                        }
                        match self.input(&f) {
                            Some(Ok(j)) => {
                                ui.label(RichText::new(fmt_hms(j.duration_s)).monospace().color(crate::ui::theme::c().ok));
                            }
                            Some(Err(e)) => {
                                ui.label(RichText::new("error").color(crate::ui::theme::c().err)).on_hover_text(e);
                            }
                            None => {
                                ui.spinner();
                            }
                        }
                        ui.label(Path::new(&f).file_name().unwrap_or_default().to_string_lossy()).on_hover_text(&f);
                        match self.input(&f) {
                            Some(Ok(j)) => hint(ui, j.describe()),
                            Some(Err(e)) => hint(ui, e.clone()),
                            None => {}
                        }
                    });
                    let r = row.response;
                    if let (Some(pos), Some(from)) = (ui.ctx().pointer_interact_pos(), r.dnd_hover_payload::<usize>()) {
                        let before = if pos.y < r.rect.center().y { i } else { i + 1 };
                        let y = if before == i { r.rect.top() } else { r.rect.bottom() };
                        ui.painter().hline(r.rect.x_range(), y, egui::Stroke::new(2.0_f32, crate::ui::theme::c().accent));
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                        if r.dnd_release_payload::<usize>().is_some() {
                            action = Some((*from, before));
                        }
                    }
                }
            });
            if let Some((from, before)) = action {
                move_item(&mut self.st.files, from, before);
                self.update_name();
            }
            if let Some(i) = remove {
                self.st.files.remove(i);
                self.update_name();
            }
        });
        if hovering {
            paint_drop_target(ui, out.response.rect);
        }

        // totals + which way it will be joined
        let ready: Vec<AudioJoinInput> = self.st.files.iter().filter_map(|f| self.input(f).and_then(|r| r.as_ref().ok()).cloned()).collect();
        let all_ready = !self.st.files.is_empty() && ready.len() == self.st.files.len();
        if !self.st.files.is_empty() {
            let pending = self.st.files.len() - ready.len();
            ui.label(format!(
                "{} file(s), total duration {}{}",
                self.st.files.len(),
                fmt_hms(audio_join::total_duration(&ready)),
                if pending > 0 { format!(" ({pending} still probing or failed)") } else { String::new() }
            ));
        }
        let plan_now = (all_ready && ready.len() >= 2).then(|| audio_join::plan(&ready, self.st.format, self.st.method, &self.st.audio, self.st.mp3));
        if let Some(pl) = &plan_now {
            if pl.copy {
                ui.label(RichText::new(format!("✔ {}", pl.summary(&self.st.audio))).color(crate::ui::theme::c().ok));
            } else {
                let blockers = audio_join::lossless_blockers(&ready, pl.format);
                ui.horizontal_wrapped(|ui| {
                    if blockers.is_empty() {
                        ui.label(pl.summary(&self.st.audio));
                    } else {
                        warn(ui, pl.summary(&self.st.audio));
                    }
                });
                if !blockers.is_empty() {
                    crate::ui::layout::section(ui, "joinaudio.differences", egui::CollapsingHeader::new("Why it can't be lossless"), false, |ui| {
                        for b in &blockers {
                            hint(ui, b);
                        }
                    });
                }
            }
            if ready.iter().any(|f| f.audio_tracks > 1) {
                warn(ui, "Some files have more than one audio track. Only the first track of each file is in the joined file.");
            }
        }

        section(ui, "Method");
        for m in [AudioJoinMethod::Auto, AudioJoinMethod::Reencode] {
            ui.radio_value(&mut self.st.method, m, m.label());
        }
        hint(ui, "A lossless join copies the audio exactly. It needs files with the same codec, sample rate and channels; anything else is re-encoded, with every file converted to one sample rate and channel layout.");

        section(ui, "Audio");
        hint(ui, "Gain, loudness and the limiter change the sound, so turning any of them on re-encodes the join. Bitrate (or, for MP3, a VBR quality) only matters when it is re-encoded to a lossy format.");
        let mut rename = false;
        let fmt_now = self.resolved_format();
        egui::Grid::new("joinaudio_a").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            row_label_tip(ui, "Output format", "What the joined file is. \"Same as the first file\" keeps WAV, FLAC, MP3, M4A or Opus as they are (so a lossless join is possible); anything else, such as AMR voice notes, becomes M4A (AAC).");
            ui.vertical(|ui| {
                egui::ComboBox::from_id_salt("joinaudio_fmt").width(300.0).selected_text(self.st.format.label()).show_ui(ui, |ui| {
                    for f in AudioFormat::ALL {
                        rename |= ui.selectable_value(&mut self.st.format, f, f.label()).changed();
                    }
                });
                if self.st.format == AudioFormat::Same && !self.st.files.is_empty() {
                    hint(ui, format!("Will be {}", fmt_now.short()));
                }
                let will_encode = !plan_now.as_ref().is_some_and(|p| p.copy);
                if let Some(msg) = audio_join::missing_encoder_warning(fmt_now, will_encode, cx.encoders.as_ref()) {
                    warn(ui, msg);
                }
            });
            ui.end_row();
            // nothing is encoded in a lossless join, and FLAC / WAV have no bitrate
            let show_rate = !matches!(fmt_now, AudioFormat::Flac | AudioFormat::Wav) && !plan_now.as_ref().is_some_and(|p| p.copy);
            if show_rate && fmt_now == AudioFormat::Mp3 {
                mp3_rate_ui(ui, "joinaudio", &mut self.st.audio.bitrate_k, &mut self.st.mp3);
            } else if show_rate {
                bitrate_ui(ui, "Bitrate", &mut self.st.audio.bitrate_k);
            }
            audio_filters_ui(ui, "joinaudio", &mut self.st.audio);
        });

        section(ui, "Chapters & output");
        egui::Grid::new("joinaudio_o").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            row_label_tip(ui, "Chapters", option_tips::CHAPTERS_JOIN);
            ui.vertical(|ui| {
                ui.add_enabled(fmt_now.has_chapters(), egui::Checkbox::new(&mut self.st.chapters_per_file, "One chapter per source file (titled with the file name)"));
                if !fmt_now.has_chapters() {
                    hint(ui, format!("{} files can't hold chapters.", fmt_now.short()));
                }
            });
            ui.end_row();
            rename |= output_rows_sfx(ui, "ja_out", &mut self.st.out_dir, &mut self.st.out_name, &mut self.st.suffix, &cx.settings.output_folder, &cx.settings.recent_folders);
        });
        if rename {
            // keep a typed name, but follow the format
            let n = self.st.out_name.trim().to_string();
            if !n.is_empty() && n != self.st.last_auto {
                self.st.out_name = format!("{}.{}", stem(Path::new(&n)), self.resolved_format().ext());
            }
            self.update_name();
        }
    }
    fn build(&mut self, cx: &Ctx) -> Result<Plan, String> {
        if self.st.files.len() < 2 {
            return Err("Add at least two files to join.".into());
        }
        for f in &self.st.files {
            if !Path::new(f).is_file() {
                return Err(format!("File not found: {f}"));
            }
        }
        let inputs = self.inputs()?;
        let format = audio_join::resolve_format(self.st.format, &inputs);
        let mut name = self.st.out_name.trim().to_string();
        if ffenc::util::ext_lower(Path::new(&name)) != format.ext() {
            name = format!("{}.{}", stem(Path::new(&name)), format.ext());
        }
        let dir = if self.st.out_dir.trim().is_empty() { Path::new(&self.st.files[0]).parent().map(s).unwrap_or_default() } else { self.st.out_dir.clone() };
        let output = check_output(&dir, &name)?;
        let pr = AudioJoinParams {
            inputs,
            output: output.clone(),
            format: self.st.format,
            method: self.st.method,
            chapters_per_file: self.st.chapters_per_file,
            audio: self.st.audio.clone(),
            mp3: self.st.mp3,
            list_file: ffenc::cmd::join::temp_list_path(),
            chapter_file: ffenc::cmd::chapters::temp_chapter_path(),
        };
        let mut cmd = audio_join::build(&pr)?;
        let will_encode = !audio_join::plan(&pr.inputs, pr.format, pr.method, &pr.audio, pr.mp3).copy;
        if let Some(msg) = audio_join::missing_encoder_warning(format, will_encode, cx.encoders.as_ref()) {
            cmd.warnings.push(msg);
        }
        Ok(Plan {
            jobs: vec![JobSpec::new(format!("Join {} audio files -> {name}", pr.inputs.len()), cmd, output.clone(), log_path_for(&output), Some(pr.output_duration()))],
            cpu_only: true,
            ..Default::default()
        })
    }
    fn on_drop(&mut self, paths: &[PathBuf], _cx: &Ctx) {
        // folders were already expanded (natural order); several loose files come in
        // Explorer's order, which is not reliable – sort those naturally too
        let mut v: Vec<PathBuf> = paths.iter().filter(|p| is_join_audio(p)).cloned().collect();
        ffenc::util::natural_sort_paths(&mut v);
        self.add(v);
    }
    fn save(&self) -> serde_json::Value {
        serde_json::to_value(&self.st).unwrap_or_default()
    }
    fn load(&mut self, v: &serde_json::Value, s: &Settings) {
        self.st = restore(v, State { out_dir: String::new(), audio: default_audio(s), ..Default::default() });
        self.probes.clear();
    }
}


/// CBR / VBR choice for an MP3 re-encode, plus the matching bitrate or quality row.
fn mp3_rate_ui(ui: &mut egui::Ui, id: &str, bitrate_k: &mut u32, mp3: &mut Mp3Settings) {
    ui.horizontal(|ui| {
        row_label_tip(ui, "MP3 encoding", option_tips::MP3_ENCODING);
        mp3_help_button(ui, id);
    });
    ui.vertical(|ui| {
        for m in [Mp3RateMode::Cbr, Mp3RateMode::Vbr] {
            ui.radio_value(&mut mp3.mode, m, m.label());
        }
    });
    ui.end_row();
    match mp3.mode {
        Mp3RateMode::Cbr => bitrate_ui(ui, "Bitrate", bitrate_k),
        Mp3RateMode::Vbr => {
            row_label_tip(ui, "VBR quality", option_tips::MP3_ENCODING);
            let q = mp3.clamped_quality();
            egui::ComboBox::from_id_salt(format!("{id}_mp3_vbr")).width(300.0).selected_text(Mp3Settings::quality_label(q)).show_ui(ui, |ui| {
                for i in 0..=9u8 {
                    if ui.selectable_label(q == i, Mp3Settings::quality_label(i)).clicked() {
                        mp3.quality = i;
                    }
                }
            });
            ui.end_row();
        }
    }
}

/// Clickable (?) next to the MP3 CBR / VBR choice; opens a short pop-up. Never changes the value.
fn mp3_help_button(ui: &mut egui::Ui, id: &str) {
    let open_id = ui.id().with(("mp3_help", id));
    let r = ui.add(egui::Button::new("(?)").small()).on_hover_text("What constant bitrate and VBR quality mean");
    if r.clicked() {
        ui.data_mut(|d| d.insert_temp(open_id, true));
    }
    let mut open = ui.data(|d| d.get_temp::<bool>(open_id)).unwrap_or(false);
    if std::env::var("FFENC_GUIDE_MP3_HELP").ok().as_deref() == Some("1") {
        open = true;
    }
    if open {
        egui::Window::new("About MP3 bitrate and quality")
            .id(open_id)
            .collapsible(false)
            .resizable(false)
            .pivot(egui::Align2::LEFT_TOP)
            .default_pos(r.rect.right_top() + egui::vec2(8.0, 0.0))
            .open(&mut open)
            .show(ui.ctx(), |ui| {
                ui.set_max_width(420.0);
                ui.label(option_tips::MP3_ENCODING);
            });
        ui.data_mut(|d| d.insert_temp(open_id, open));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drop_takes_voice_note_formats_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!("ffenc_ja_{}", ffenc::util::unique_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut want = vec![];
        for n in ["note 10.amr", "note 2.AMR", "memo.m4a", "wa.opus", "a.3ga", "b.wav", "clip.mp4", "notes.txt", "pic.png"] {
            let f = dir.join(n);
            std::fs::write(&f, b"x").unwrap();
            if !matches!(n, "clip.mp4" | "notes.txt" | "pic.png") {
                want.push(n.to_string());
            }
        }
        let mut m = JoinAudioMode::default();
        let egui_ctx = egui::Context::default();
        let settings = Settings::default();
        let cx = Ctx { settings: &settings, ffprobe: None, egui: &egui_ctx, has_xfade: None, encoders: None, ff: None, managed_encoders: None, switch_to_managed: None, get_managed: None };
        let dropped: Vec<PathBuf> = ffenc::util::expand_dropped(&[dir.clone()]);
        m.on_drop(&dropped, &cx);
        let mut got: Vec<String> = m.st.files.iter().map(|f| Path::new(f).file_name().unwrap().to_string_lossy().into_owned()).collect();
        got.sort();
        want.sort();
        assert_eq!(got, want);
        // natural order: note 2 before note 10
        let pos = |n: &str| m.st.files.iter().position(|f| f.ends_with(n)).unwrap();
        assert!(pos("note 2.AMR") < pos("note 10.amr"));
        // dropping the same files again adds nothing
        m.on_drop(&dropped, &cx);
        assert_eq!(m.st.files.len(), want.len());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn built_in_preset_maps_to_this_mode_and_state_round_trips() {
        let f = ffenc::presets::factory("builtin-join-audio").expect("built-in preset");
        assert_eq!((f.kind.as_str(), f.name.as_str()), ("join_audio", "Join audio files"));
        let mut m = super::super::new_mode(&f.kind).expect("mode for the preset kind");
        assert_eq!(m.title(), "Join audio files");
        m.load(&serde_json::Value::Null, &Settings::default());
        let v = m.save();
        assert_eq!(v["format"], "Same");
        assert_eq!(v["method"], "Auto");
        assert_eq!(v["chapters_per_file"], true);
        assert_eq!(v["mp3"]["mode"], "Cbr");
        assert_eq!(v["mp3"]["quality"], 2);
        assert!(m.run_fields().contains(&"files"));

        // a saved VBR choice comes back; an older preset without the field stays CBR at V2
        m.load(&serde_json::json!({ "format": "Mp3", "mp3": { "mode": "Vbr", "quality": 0 } }), &Settings::default());
        let v = m.save();
        assert_eq!(v["format"], "Mp3");
        assert_eq!(v["mp3"]["mode"], "Vbr");
        assert_eq!(v["mp3"]["quality"], 0);
        m.load(&serde_json::json!({ "format": "Mp3" }), &Settings::default());
        let v = m.save();
        assert_eq!(v["mp3"]["mode"], "Cbr");
        assert_eq!(v["mp3"]["quality"], 2);
    }
}

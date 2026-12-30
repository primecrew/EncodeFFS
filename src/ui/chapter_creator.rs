//! Chapter creator: detects whether the source already has chapters, edits
//! automatic / manual chapters (add at a timestamp, import a text list, load the
//! source's chapters, sort, validate) and previews the exact FFMETADATA1 file
//! that is written to a temp file for ffmpeg (`-f ffmetadata -i … -map_chapters N`).

use eframe::egui::{self, Color32, RichText, Ui};
use ffenc::cmd::chapters::{self, ChapterMode, ManualChapter};
use ffenc::ffmpeg::probe::MediaInfo;
use ffenc::util::fmt_hms;

use super::common::{hint, icon_button, num_f64};
use super::option_tips;

const WIZARD_HOVER: &str = "Paste a chapter list from anywhere, check it against the video, then use it or save it";

/// The preset fields the creator edits.
pub struct Spec<'a> {
    pub mode: &'a mut ChapterMode,
    pub interval_min: &'a mut f64,
    pub manual: &'a mut Vec<ManualChapter>,
    pub auto_if_none: &'a mut bool,
}

/// What is known about the input.
#[derive(Default)]
pub struct Source<'a> {
    pub info: Option<&'a MediaInfo>,
    pub probing: bool,
    /// Output duration after trimming, when known.
    pub out_dur: Option<f64>,
    pub trim_start: f64,
    /// Batch: replaces the per-file detection line.
    pub batch_note: Option<String>,
    /// The input file, when there is one (used for the exported file name).
    pub path: Option<&'a str>,
}

#[derive(Default)]
pub struct ChapterCreator {
    open: bool,
    ts: String,
    ts_title: String,
    import_text: String,
    msg: Option<(bool, String)>,
    show_meta: bool,
    /// Shift amount in seconds, as typed.
    shift_secs: String,
    /// The manual list before the last shift (for Undo shift).
    shift_undo: Option<Vec<ManualChapter>>,
    wizard: super::chapter_wizard::ChapterWizard,
}


/// One-line detection text + whether the input lacks chapters.
pub fn detection(src: &Source) -> (String, Color32, bool) {
    if let Some(n) = &src.batch_note {
        return (n.clone(), crate::ui::theme::c().muted, false);
    }
    if src.probing {
        return ("checking with ffprobe…".into(), crate::ui::theme::c().muted, false);
    }
    match src.info {
        None => ("choose an input to check for chapters".into(), crate::ui::theme::c().muted, false),
        Some(i) if i.chapters.is_empty() => ("No chapters found in this file".into(), crate::ui::theme::c().warn, true),
        Some(i) => (format!("{} chapter(s) found in this file", i.chapters.len()), crate::ui::theme::c().ok, false),
    }
}

/// Validation line for the current settings (None when nothing to say).
pub fn status(spec: &Spec, src: &Source) -> Option<(String, Color32)> {
    let has = src.info.map(|i| i.has_chapters()).unwrap_or(true);
    let mode = if *spec.mode == ChapterMode::Off && *spec.auto_if_none && !has { ChapterMode::Auto } else { *spec.mode };
    if mode == ChapterMode::Off {
        return None;
    }
    let d = src.out_dur?;
    if d <= 0.0 {
        return Some(("Trim is longer than the input".into(), crate::ui::theme::c().err));
    }
    match chapters::build_chapters(d, mode, *spec.interval_min * 60.0, spec.manual).and_then(|l| chapters::validate(&l, d).map(|_| l)) {
        Ok(l) if l.is_empty() => Some(("No chapters would be generated".into(), crate::ui::theme::c().warn)),
        Ok(l) => Some((format!("OK: {} chapter(s), last one ends at {}", l.len(), fmt_hms(d)), crate::ui::theme::c().ok)),
        Err(e) => Some((e, crate::ui::theme::c().err)),
    }
}

impl ChapterCreator {
    /// Rows for a two-column `Grid`, then (outside the grid) the creator window.
    pub fn grid_rows(&mut self, ui: &mut Ui, id: &str, spec: &mut Spec, src: &Source) {
        let (det, col, none) = detection(src);
        crate::ui::common::row_label(ui, "Source chapters");
        ui.horizontal(|ui| {
            ui.label(RichText::new(det).color(col));
            if none && *spec.mode == ChapterMode::Off && ui.button("Create chapters…").clicked() {
                if spec.manual.is_empty() {
                    *spec.mode = ChapterMode::Auto;
                }
                self.open = true;
            }
            if none && *spec.mode == ChapterMode::Off && ui.button("Chapter wizard…").on_hover_text(WIZARD_HOVER).clicked() {
                self.wizard.open();
            }
        });
        ui.end_row();

        crate::ui::common::row_label_tip(ui, "Chapters", option_tips::CHAPTERS);
        ui.horizontal(|ui| {
            mode_combo(ui, &format!("{id}_mode"), spec.mode);
            if ui.button("Chapter creator…").on_hover_text("Auto / manual chapters, import a list, preview and validate").clicked() {
                self.open = true;
            }
            if ui.button("Chapter wizard…").on_hover_text(WIZARD_HOVER).clicked() {
                self.wizard.open();
            }
        });
        ui.end_row();
        if spec.mode.auto() {
            crate::ui::common::row_label_tip(ui, "Interval", option_tips::INTERVAL);
            num_f64(ui, spec.interval_min, 0.1..=600.0, 0.1, " min");
            ui.end_row();
        }
        if *spec.mode == ChapterMode::Off {
            ui.label("");
            ui.horizontal(|ui| {
                ui.checkbox(spec.auto_if_none, "If the input has no chapters, create one every");
                ui.add_enabled_ui(*spec.auto_if_none, |ui| num_f64(ui, spec.interval_min, 0.1..=600.0, 0.1, " min"));
            });
            ui.end_row();
        }
        if spec.mode.manual() {
            crate::ui::common::row_label(ui, "Manual chapters");
            ui.horizontal(|ui| {
                let bad = spec.manual.iter().filter(|m| chapters::parse_hms(&m.time).is_err()).count();
                ui.label(format!("{} entr{}", spec.manual.len(), if spec.manual.len() == 1 { "y" } else { "ies" }));
                if bad > 0 {
                    ui.colored_label(crate::ui::theme::c().err, format!("({bad} invalid time{})", if bad == 1 { "" } else { "s" }));
                }
                if ui.small_button("Edit…").clicked() {
                    self.open = true;
                }
            });
            ui.end_row();
        }
        if let Some((t, c)) = status(spec, src) {
            ui.label("");
            ui.label(RichText::new(t).color(c).small());
            ui.end_row();
        }
        self.guide_hook();
        self.wizard.guide_hook();
        self.window(ui.ctx(), id, spec, src);
        if let Some(m) = self.wizard.show(ui.ctx(), id, spec, src) {
            self.msg = Some((true, m));
        }
    }

    /// Hidden screenshot hook (see `ui/shot.rs`): open the creator.
    fn guide_hook(&mut self) {
        if std::env::var("FFENC_GUIDE_CHAPTER_CREATOR").ok().as_deref() == Some("1") {
            self.open = true;
        }
    }

    /// The floating "Chapter creator" window.
    pub fn window(&mut self, ctx: &egui::Context, id: &str, spec: &mut Spec, src: &Source) {
        if !self.open {
            return;
        }
        let mut open = true;
        let close = std::cell::Cell::new(false);
        crate::ui::common::fit(egui::Window::new("Chapter creator")
            .id(egui::Id::new(("chapter_creator", id)))
            .open(&mut open)
            .default_size([680.0, 600.0])
            .resizable(true)
            .collapsible(false)
            , ctx, false).remember("chapter_creator", true).show(ctx, |ui| {
                egui::TopBottomPanel::bottom(egui::Id::new(("chapter_creator_bottom", id))).show_separator_line(true).show_inside(ui, |ui| {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui.button(RichText::new("Save and close").strong()).clicked() {
                            close.set(true);
                        }
                    });
                    hint(ui, "Your chapter changes are kept as you edit; closing with × keeps them too.");
                    ui.add_space(2.0);
                });
                egui::CentralPanel::default().frame(egui::Frame::NONE).show_inside(ui, |ui| {
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.body(ui, id, spec, src));
                });
            });
        self.open = open && !close.get();
    }

    fn body(&mut self, ui: &mut Ui, id: &str, spec: &mut Spec, src: &Source) {
        let (det, col, _) = detection(src);
        ui.horizontal(|ui| {
            ui.label("Source:");
            ui.label(RichText::new(det).color(col));
        });
        match src.out_dur {
            Some(d) => hint(ui, format!("Output duration after trim: {} – chapter times are relative to the trimmed output.", fmt_hms(d))),
            None => hint(ui, "Output duration unknown (choose an input); times are relative to the trimmed output."),
        }
        if src.info.map(|i| i.has_chapters()).unwrap_or(false) {
            hint(ui, "Generated chapters replace the file's own chapters in the output.");
        }
        ui.separator();

        ui.horizontal(|ui| {
            ui.label("Mode");
            for m in ChapterMode::ALL {
                ui.radio_value(spec.mode, m, m.label());
            }
        });
        if spec.mode.auto() {
            ui.horizontal(|ui| {
                ui.label("Every");
                num_f64(ui, spec.interval_min, 0.1..=600.0, 0.1, " min");
                hint(ui, "untitled chapters are named \"Chapter N\" by position");
            });
        }
        if *spec.mode == ChapterMode::Off {
            ui.horizontal(|ui| {
                ui.checkbox(spec.auto_if_none, "Auto-create when the input has none, every");
                num_f64(ui, spec.interval_min, 0.1..=600.0, 0.1, " min");
            });
            hint(ui, "Switch the mode to Manual or Auto + manual to use the list below.");
        }

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Manual chapters").strong());
            if ui.button("Chapter wizard…").on_hover_text(WIZARD_HOVER).clicked() {
                self.wizard.open();
            }
        });
        egui::Grid::new(format!("{id}_cc_grid")).num_columns(5).striped(true).spacing([8.0, 4.0]).show(ui, |ui| {
            crate::ui::common::row_label(ui, "#");
            ui.label("Time (hh:mm:ss[.mmm])");
            ui.label("Title");
            ui.label("");
            ui.label("");
            ui.end_row();
            let mut remove = None;
            let mut swap = None;
            let n = spec.manual.len();
            for (i, c) in spec.manual.iter_mut().enumerate() {
                crate::ui::common::row_label(ui, format!("{}", i + 1));
                let bad = !c.time.trim().is_empty() && chapters::parse_hms(&c.time).is_err();
                let mut te = egui::TextEdit::singleline(&mut c.time).hint_text("00:15:30");
                if bad {
                    te = te.text_color(crate::ui::theme::c().err);
                }
                // fixed sizes: a Grid cell is otherwise limited to last frame's column width
                ui.add_sized([120.0, 20.0], te).on_hover_text("hh:mm:ss or hh:mm:ss.mmm");
                ui.add_sized([300.0, 20.0], egui::TextEdit::singleline(&mut c.title).hint_text("Chapter N"));
                ui.horizontal(|ui| {
                    if icon_button(ui, i > 0, "⬆", &format!("Move chapter {} up", i + 1)).clicked() {
                        swap = Some(i - 1);
                    }
                    if icon_button(ui, i + 1 < n, "⬇", &format!("Move chapter {} down", i + 1)).clicked() {
                        swap = Some(i);
                    }
                    if icon_button(ui, true, "✖", &format!("Delete chapter {}", i + 1)).clicked() {
                        remove = Some(i);
                    }
                });
                if bad {
                    ui.colored_label(crate::ui::theme::c().err, "invalid time");
                } else {
                    ui.label("");
                }
                ui.end_row();
            }
            if let Some(i) = remove {
                spec.manual.remove(i);
            }
            if let Some(i) = swap {
                spec.manual.swap(i, i + 1);
            }
        });
        ui.horizontal(|ui| {
            if ui.button("+ Add row").clicked() {
                spec.manual.push(ManualChapter::default());
                self.manual_on(spec);
            }
            if ui.button("Sort by time").clicked() {
                chapters::sort_manual(spec.manual);
            }
            if ui.add_enabled(!spec.manual.is_empty(), egui::Button::new("Clear")).clicked() {
                spec.manual.clear();
            }
            if let Some(i) = src.info.filter(|i| i.has_chapters()) {
                if ui.button(format!("Load the file's {} chapter(s)", i.chapters.len())).on_hover_text("Copy the existing chapters into the list (shifted by the trim start)").clicked() {
                    let d = src.out_dur.unwrap_or(f64::MAX);
                    let list: Vec<(f64, String)> = i.chapters.iter().map(|c| (c.start, c.title.clone())).collect();
                    *spec.manual = chapters::from_source(&list, src.trim_start, d);
                    self.manual_on(spec);
                    self.msg = Some((true, format!("Loaded {} chapter(s) from the file.", spec.manual.len())));
                }
            }
        });

        ui.add_space(6.0);
        ui.label(RichText::new("Set from timestamp").strong());
        ui.horizontal(|ui| {
            let r1 = ui.add(egui::TextEdit::singleline(&mut self.ts).hint_text("750.5 / 12:30 / 1:02:03.250 / 1h2m3s").desired_width(200.0));
            let r2 = ui.add(egui::TextEdit::singleline(&mut self.ts_title).hint_text("Title (optional)").desired_width(200.0));
            let enter = (r1.lost_focus() || r2.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.button("Add chapter").clicked() || (enter && !self.ts.trim().is_empty()) {
                match chapters::parse_timestamp(&self.ts) {
                    Ok(ms) => {
                        spec.manual.push(ManualChapter { time: chapters::fmt_ms(ms), title: self.ts_title.trim().to_string() });
                        chapters::sort_manual(spec.manual);
                        self.manual_on(spec);
                        self.msg = Some((true, format!("Added {}", chapters::fmt_ms(ms))));
                        self.ts.clear();
                        self.ts_title.clear();
                    }
                    Err(e) => self.msg = Some((false, e)),
                }
            }
        });
        hint(ui, "Paste a time from your player (seconds, mm:ss, hh:mm:ss.mmm or 1h2m3s); it is normalised to hh:mm:ss.mmm.");

        ui.add_space(6.0);
        crate::ui::layout::section(ui, &format!("chapters.import:{id}"), egui::CollapsingHeader::new("Import from text"), false, |ui| {
            hint(ui, "Paste a chapter list: one chapter per line, such as \"00:12:30 Title\" or YouTube-style \"0:00 Intro\". Numbered lists, tables (tabs, commas or |), OGM chapter lists (CHAPTER01=…) and Matroska chapter XML work too, and so does an FFmpeg chapter file (FFMETADATA1), even if it starts at [CHAPTER]. Lines without a time are left out.");
            ui.add(egui::TextEdit::multiline(&mut self.import_text).desired_rows(5).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace));
            ui.horizontal(|ui| {
                let mut go = None;
                if ui.button("Append").clicked() {
                    go = Some(false);
                }
                if ui.button("Replace list").clicked() {
                    go = Some(true);
                }
                if ui.button("Open .txt…").clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter("Text", &["txt", "ffmeta"]).add_filter("All files", &["*"]).pick_file() {
                        match std::fs::read_to_string(&p) {
                            Ok(t) if chapters::looks_like_ffmetadata(&t) => match chapters::parse_ffmetadata(&t) {
                                Ok(l) => {
                                    self.import_text = l.iter().map(|c| format!("{} {}", chapters::fmt_ms(c.start_ms), c.title.replace('\n', " "))).collect::<Vec<_>>().join("\n");
                                }
                                Err(e) => self.msg = Some((false, e)),
                            },
                            Ok(t) => self.import_text = t,
                            Err(e) => self.msg = Some((false, format!("{}: {e}", p.display()))),
                        }
                    }
                }
                if ui.add_enabled(!spec.manual.is_empty(), egui::Button::new("Copy list as text")).clicked() {
                    let t = spec.manual.iter().map(|m| format!("{} {}", m.time.trim(), m.title)).collect::<Vec<_>>().join("\n");
                    ui.ctx().copy_text(t);
                    self.msg = Some((true, "Copied.".into()));
                }
                if let Some(replace) = go {
                    let read = chapters::read_chapter_text(&self.import_text, chapters::ChapterTextFormat::Auto, false);
                    let parsed = match read.error {
                        Some(e) => Err(e),
                        None => Ok(read.chapters),
                    };
                    match parsed {
                        Ok(l) if l.is_empty() => self.msg = Some((false, "Nothing to import.".into())),
                        Ok(l) => {
                            let n = l.len();
                            if replace {
                                *spec.manual = l;
                            } else {
                                spec.manual.extend(l);
                                chapters::sort_manual(spec.manual);
                            }
                            self.manual_on(spec);
                            self.msg = Some((true, format!("Imported {n} chapter(s).")));
                        }
                        Err(e) => self.msg = Some((false, e)),
                    }
                }
            });
        });

        self.export_shift_ui(ui, spec, src);

        if let Some((ok, m)) = &self.msg {
            ui.colored_label(if *ok { crate::ui::theme::c().ok } else { crate::ui::theme::c().err }, m);
        }

        ui.separator();
        ui.label(RichText::new("Preview").strong());
        let has = src.info.map(|i| i.has_chapters()).unwrap_or(true);
        let mode = if *spec.mode == ChapterMode::Off && *spec.auto_if_none && !has { ChapterMode::Auto } else { *spec.mode };
        if mode == ChapterMode::Off {
            hint(ui, "Chapters are off: the output keeps the input's chapters (if any).");
            return;
        }
        let Some(d) = src.out_dur.filter(|d| *d > 0.0) else {
            hint(ui, "Choose an input to preview the final chapter list.");
            return;
        };
        match chapters::build_chapters(d, mode, *spec.interval_min * 60.0, spec.manual).and_then(|l| chapters::validate(&l, d).map(|_| l)) {
            Err(e) => {
                ui.colored_label(crate::ui::theme::c().err, e);
            }
            Ok(list) => {
                ui.colored_label(crate::ui::theme::c().ok, format!("{} chapter(s) – valid: increasing, no zero-length, last ends at {}", list.len(), fmt_hms(d)));
                egui::Grid::new(format!("{id}_cc_prev")).num_columns(5).striped(true).spacing([12.0, 2.0]).show(ui, |ui| {
                    for h in ["#", "Start", "End", "Length", "Title"] {
                        ui.label(RichText::new(h).strong());
                    }
                    ui.end_row();
                    for (i, c) in list.iter().enumerate() {
                        crate::ui::common::row_label(ui, format!("{}", i + 1));
                        ui.monospace(chapters::fmt_ms(c.start_ms));
                        ui.monospace(chapters::fmt_ms(c.end_ms));
                        ui.monospace(chapters::fmt_ms(c.end_ms - c.start_ms));
                        ui.label(&c.title);
                        ui.end_row();
                    }
                });
                ui.checkbox(&mut self.show_meta, "Show the FFMETADATA1 file");
                if self.show_meta {
                    let mut t = chapters::ffmetadata(&list);
                    ui.add(egui::TextEdit::multiline(&mut t).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY).interactive(false));
                    hint(ui, "Written as UTF-8 (no BOM) to a temp .ffmeta file for the job and deleted afterwards.");
                }
            }
        }
    }

    /// The chapter file text to export or copy: the same FFMETADATA1 text as the
    /// preview when the final list can be built, otherwise the manual list itself.
    /// Returns the text and a short note (empty when it is exactly the preview).
    fn export_text(&self, spec: &Spec, src: &Source) -> Option<(String, String)> {
        let crlf = cfg!(windows);
        let has = src.info.map(|i| i.has_chapters()).unwrap_or(true);
        let mode = if *spec.mode == ChapterMode::Off && *spec.auto_if_none && !has { ChapterMode::Auto } else { *spec.mode };
        if mode != ChapterMode::Off {
            if let Some(d) = src.out_dur.filter(|d| *d > 0.0) {
                if let Ok(list) = chapters::build_chapters(d, mode, *spec.interval_min * 60.0, spec.manual).and_then(|l| chapters::validate(&l, d).map(|_| l)) {
                    if !list.is_empty() {
                        return Some((chapters::ffmetadata_with(&list, crlf), String::new()));
                    }
                }
            }
        }
        if !spec.manual.iter().any(|m| !m.time.trim().is_empty()) {
            return None;
        }
        let (text, skipped) = chapters::manual_ffmetadata(spec.manual, crlf);
        let mut note = String::from(" This is the manual list");
        if src.out_dur.filter(|d| *d > 0.0).is_none() {
            note.push_str("; the video length isn't known, so the last chapter is saved as 1 second long");
        }
        note.push('.');
        if skipped > 0 {
            note.push_str(&format!(" {skipped} row(s) with an unreadable time left out."));
        }
        Some((text, note))
    }

    fn export_file_name(src: &Source) -> String {
        let stem = src
            .path
            .filter(|_| src.batch_note.is_none())
            .map(|p| p.trim())
            .filter(|p| !p.is_empty())
            .and_then(|p| std::path::Path::new(p).file_stem())
            .map(|s| s.to_string_lossy().trim().to_string())
            .filter(|s| !s.is_empty());
        match stem {
            Some(s) => format!("{s}-chapters.txt"),
            None => "chapters.txt".into(),
        }
    }

    fn shift_by(&mut self, spec: &mut Spec, src: &Source, forward: bool) {
        let amount = match chapters::parse_shift_seconds(&self.shift_secs) {
            Ok(ms) => ms.abs(),
            Err(e) => {
                self.msg = Some((false, e));
                return;
            }
        };
        if amount == 0 {
            self.msg = Some((true, "Nothing shifted: the amount is 0 seconds.".into()));
            return;
        }
        let delta = if forward { amount } else { -amount };
        let before = spec.manual.clone();
        let r = chapters::shift_manual(spec.manual, delta, src.out_dur);
        if r.moved == 0 && r.clamped == 0 {
            self.msg = Some((false, if r.invalid > 0 { "Nothing shifted: no chapter has a readable time.".into() } else { "Nothing to shift: add chapters or load the file's chapters first.".into() }));
            return;
        }
        self.shift_undo = Some(before);
        self.manual_on(spec);
        let secs = chapters::fmt_shift_secs(amount);
        let readable = spec.manual.iter().filter(|c| chapters::parse_hms(&c.time).is_ok()).count();
        let n = readable;
        let mut m = format!("Shifted {n} chapter{} {} by {secs} s.", if n == 1 { "" } else { "s" }, if forward { "forward" } else { "back" });
        if r.clamped > 0 {
            m.push_str(&format!(" {} set to 00:00:00 (would have gone before the start).", r.clamped));
        }
        if r.past_end > 0 {
            m.push_str(&format!(" {} now at or past the end of the video.", r.past_end));
        }
        if r.invalid > 0 {
            m.push_str(&format!(" {} row(s) with an unreadable time left as they were.", r.invalid));
        }
        // chapters pushed together at 00:00:00 share a time; the preview says so
        let zeros = spec.manual.iter().filter(|c| chapters::parse_hms(&c.time).ok() == Some(0)).count();
        if r.clamped > 0 && zeros > 1 {
            m.push_str(" Some chapters now share 00:00:00; edit or delete one if needed.");
        }
        self.msg = Some((true, m));
    }

    /// Export, copy and shift controls for the chapter list.
    fn export_shift_ui(&mut self, ui: &mut Ui, spec: &mut Spec, src: &Source) {
        let export = self.export_text(spec, src);
        let have_manual = spec.manual.iter().any(|m| chapters::parse_hms(&m.time).is_ok());
        let file_chapters = src.info.filter(|i| i.has_chapters()).map(|i| i.chapters.len()).unwrap_or(0);
        let disabled_tip = if file_chapters > 0 && spec.manual.is_empty() {
            format!("Click 'Load the file's {file_chapters} chapter(s)' above, or add chapters first.")
        } else {
            String::new()
        };
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Save or copy chapters").strong());
            let ex = ui.add_enabled(export.is_some(), egui::Button::new("Export .txt…"));
            let ex = if export.is_some() { ex.on_hover_text("Save the chapters as a .txt file in the FFMETADATA1 format shown in the preview. Open it later with Import from text › Open .txt…, or paste its contents into Import from text.") } else { ex.on_disabled_hover_text(if disabled_tip.is_empty() { "Add chapters, or load the file's chapters, to export them.".to_string() } else { disabled_tip.clone() }) };
            if ex.clicked() {
                if let Some((text, note)) = &export {
                    let mut dlg = rfd::FileDialog::new().set_title("Export chapters").add_filter("Text files (*.txt)", &["txt"]).set_file_name(Self::export_file_name(src));
                    if let Some(dir) = src.path.filter(|_| src.batch_note.is_none()).and_then(|p| std::path::Path::new(p.trim()).parent()).filter(|d| d.is_dir()) {
                        dlg = dlg.set_directory(dir);
                    }
                    if let Some(path) = dlg.save_file() {
                        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.display().to_string());
                        self.msg = Some(match std::fs::write(&path, text.as_bytes()) {
                            Ok(()) => (true, format!("Exported chapters to {name}.{note}")),
                            Err(e) => (false, format!("Could not export {name}: {e}")),
                        });
                    }
                }
            }
            let cp = ui.add_enabled(export.is_some(), egui::Button::new("Copy"));
            let cp = if export.is_some() { cp.on_hover_text("Copy the chapters to the clipboard in the FFMETADATA1 format shown in the preview.") } else { cp.on_disabled_hover_text(if disabled_tip.is_empty() { "Add chapters, or load the file's chapters, to copy them.".to_string() } else { disabled_tip.clone() }) };
            if cp.clicked() {
                if let Some((text, note)) = &export {
                    ui.ctx().copy_text(text.clone());
                    self.msg = Some((true, format!("Copied to clipboard.{note}")));
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Shift all chapters by");
            ui.add_enabled(have_manual, egui::TextEdit::singleline(&mut self.shift_secs).hint_text("1.5").desired_width(60.0))
                .on_hover_text("Seconds, whole or decimal, for example 1.5 or 0.25");
            ui.label("seconds");
            let tip_back = "Move every chapter earlier by this many seconds. Chapters that would go before 00:00:00 stay at 00:00:00.";
            let tip_fwd = "Move every chapter later by this many seconds.";
            if ui.add_enabled(have_manual, egui::Button::new("Shift back (-)")).on_hover_text(tip_back).on_disabled_hover_text("Add chapters, or load the file's chapters, to shift them.").clicked() {
                self.shift_by(spec, src, false);
            }
            if ui.add_enabled(have_manual, egui::Button::new("Shift forward (+)")).on_hover_text(tip_fwd).on_disabled_hover_text("Add chapters, or load the file's chapters, to shift them.").clicked() {
                self.shift_by(spec, src, true);
            }
            if self.shift_undo.is_some() && ui.button("Undo shift").on_hover_text("Put the chapter times back to how they were before the last shift.").clicked() {
                if let Some(prev) = self.shift_undo.take() {
                    *spec.manual = prev;
                    self.msg = Some((true, "Shift undone.".into()));
                }
            }
        });
        hint(ui, "Moves every chapter in the list earlier or later, keeping the titles. Handy when the same movie in another version starts a little differently.");
    }

    /// Editing the manual list implies a manual mode.
    fn manual_on(&self, spec: &mut Spec) {
        *spec.mode = match *spec.mode {
            ChapterMode::Off | ChapterMode::Manual => ChapterMode::Manual,
            _ => ChapterMode::Both,
        };
    }
}

pub fn mode_combo(ui: &mut Ui, id: &str, mode: &mut ChapterMode) {
    egui::ComboBox::from_id_salt(id).selected_text(mode.label()).show_ui(ui, |ui| {
        for m in ChapterMode::ALL {
            ui.selectable_value(mode, m, m.label());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffenc::ffmpeg::probe::ProbeChapter;

    #[test]
    fn detection_and_status() {
        let mut mode = ChapterMode::Off;
        let mut iv = 1.0;
        let mut manual = vec![];
        let mut aif = true;
        let none = MediaInfo::default();
        let src = Source { info: Some(&none), out_dur: Some(150.0), ..Default::default() };
        assert!(detection(&src).2);
        let spec = Spec { mode: &mut mode, interval_min: &mut iv, manual: &mut manual, auto_if_none: &mut aif };
        let (t, _) = status(&spec, &src).unwrap();
        assert!(t.starts_with("OK: 3 chapter"), "{t}");
        let with = MediaInfo { chapters: vec![ProbeChapter { start: 0.0, end: 1.0, title: "x".into() }], ..Default::default() };
        let src2 = Source { info: Some(&with), out_dur: Some(150.0), ..Default::default() };
        assert!(!detection(&src2).2);
        assert!(status(&spec, &src2).is_none(), "has chapters -> auto-if-none does nothing");
        *spec.mode = ChapterMode::Manual;
        spec.manual.push(ManualChapter { time: "00:05:00".into(), title: String::new() });
        assert_eq!(status(&spec, &src).unwrap().1, crate::ui::theme::c().err, "manual chapter beyond the output");
    }
}

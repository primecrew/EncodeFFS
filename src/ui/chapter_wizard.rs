//! Chapter wizard: paste a chapter list from anywhere, check it against the video, then
//! put it in the manual chapter list or save it as a chapter file. One window, three
//! steps. The reading and checking is in `ffenc::cmd::chapter_text`.

use eframe::egui::{self, RichText, Ui};
use ffenc::cmd::chapter_text::{self as ct, Found};
use ffenc::cmd::chapters::{self, ChapterMode};

use super::chapter_creator::{Source, Spec};
use super::common::hint;

const SHIFT_TIP: &str = "Chapter times in the creator count from the start of the trimmed video. A list copied from a web page or a video description usually counts from the start of the original video, so the trim start is taken off every time. Chapters before the trim start are left out.";
const SORT_TIP: &str = "Puts the chapters in time order. Chapters that are out of order, or share a time, will show in red in the Chapter creator.";
const START_TIP: &str = "Most players expect the first chapter to start at the very beginning. This adds one called \"Start\" at 00:00:00.";
const FORMAT_TIP: &str = "Auto-detect reads any of these.\n\nSimple list, one chapter per line:\n0:00 Intro\n12:30 Boss fight\n\nNumbered or table lists, for example:\n1    Intro    00:00:00\n2    Boss fight    00:12:30\nRow numbers are left off the titles.\n\nAlso OGM chapter lists (CHAPTER01=… with CHAPTER01NAME=…) and Matroska chapter XML.\n\nFFmpeg chapter file (FFMETADATA1):\n;FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=750000\ntitle=Intro\n\nPick a format only if you want to force one. A file exported from the Chapter creator is an FFmpeg chapter file.";
const KIND_TIP: &str = "FFmpeg chapter file (FFMETADATA) is what FFmpeg reads with -i and -map_chapters; it also works in some other tools. Simple list is plain text like \"00:12:30 Boss fight\", handy for pasting back here or into a video description.";

#[derive(Default, Clone, Copy, PartialEq)]
enum FileKind {
    #[default]
    Ffmetadata,
    TextList,
}

#[derive(Default)]
pub struct ChapterWizard {
    /// How the pasted or opened text is read.
    format: chapters::ChapterTextFormat,
    open: bool,
    text: String,
    guide_done: bool,
    /// Off by default: times are taken as counting from the original video.
    keep_times: bool,
    sort: bool,
    add_start: bool,
    kind: FileKind,
    msg: Option<(bool, String)>,
    /// Set when the chapters were put in the manual list; the Chapter creator shows it.
    used: Option<String>,
}

/// The pasted list after the steps the user ticked.
struct Built {
    pasted: ct::Pasted,
    ffmetadata: bool,
    kind: ct::ListKind,
    error: Option<String>,
    /// Chapters left out because they are before the trim start.
    dropped: usize,
    /// After shifting, before sorting (to say whether sorting is needed).
    unsorted: Vec<Found>,
    /// Nothing starts at 0:00 before the "add a first chapter" step.
    lacks_start: bool,
    list: Vec<Found>,
}

fn rows_text(rows: &[usize]) -> String {
    let shown: Vec<String> = rows.iter().take(6).map(|r| r.to_string()).collect();
    format!("{} {}{}", if rows.len() == 1 { "row" } else { "rows" }, shown.join(", "), if rows.len() > 6 { ", …" } else { "" })
}

fn tip(ui: &mut Ui, text: &str) {
    ui.label(RichText::new("(?)").weak()).on_hover_text(text);
}

impl ChapterWizard {
    pub fn open(&mut self) {
        self.open = true;
        self.msg = None;
    }

    /// Hidden screenshot hooks (see `ui/shot.rs`): open with sample text from a file.
    pub fn guide_hook(&mut self) {
        if self.guide_done {
            return;
        }
        self.guide_done = true;
        if std::env::var("FFENC_GUIDE_WIZARD").ok().as_deref() == Some("1") {
            self.open = true;
            if let Ok(p) = std::env::var("FFENC_GUIDE_WIZARD_TEXT") {
                self.text = std::fs::read_to_string(p).unwrap_or_default();
            }
        }
    }

    fn build(&self, trim: f64) -> Built {
        let read = chapters::read_chapter_text(&self.text, self.format, true);
        let pasted = if read.ffmetadata {
            ct::Pasted {
                chapters: read
                    .chapters
                    .iter()
                    .enumerate()
                    .map(|(i, m)| Found { ms: chapters::parse_hms(&m.time).unwrap_or(0), title: m.title.clone(), line: i + 1 })
                    .collect(),
                skipped: vec![],
                kind: ct::ListKind::Simple,
            }
        } else {
            ct::parse_pasted(&self.text)
        };
        let pasted = if read.error.is_some() { ct::Pasted::default() } else { pasted };
        let (shifted, dropped) = if trim > 0.0 && !self.keep_times { ct::shift_back(&pasted.chapters, trim) } else { (pasted.chapters.clone(), 0) };
        let mut list = shifted.clone();
        if self.sort {
            ct::sort_by_time(&mut list);
        }
        let lacks_start = !list.is_empty() && !list.iter().any(|f| f.ms == 0);
        if self.add_start {
            ct::add_start(&mut list, "Start");
        }
        Built { pasted, ffmetadata: read.ffmetadata, kind: read.kind, error: read.error, dropped, unsorted: shifted, lacks_start, list }
    }

    /// Returns a message when the chapters were put in the manual list this frame.
    pub fn show(&mut self, ctx: &egui::Context, id: &str, spec: &mut Spec, src: &Source) -> Option<String> {
        if !self.open {
            return None;
        }
        let mut open = true;
        let close = std::cell::Cell::new(false);
        crate::ui::common::fit(
            egui::Window::new("Chapter wizard").id(egui::Id::new(("chapter_wizard", id))).open(&mut open).default_size([720.0, 720.0]).resizable(true).collapsible(false),
            ctx,
            false,
        )
        .remember("chapter_wizard", true)
        .show(ctx, |ui| {
            egui::TopBottomPanel::bottom(egui::Id::new(("chapter_wizard_bottom", id))).show_separator_line(true).show_inside(ui, |ui| {
                ui.add_space(4.0);
                self.bottom_bar(ui, spec, src, &close);
                ui.add_space(2.0);
            });
            egui::CentralPanel::default().frame(egui::Frame::NONE).show_inside(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.body(ui, id, spec, src));
            });
        });
        self.open = open && !close.get();
        self.used.take()
    }

    fn body(&mut self, ui: &mut Ui, id: &str, _spec: &mut Spec, src: &Source) {
        let mut dur = src.out_dur;
        let mut trim = src.trim_start;
        if let Some(d) = std::env::var("FFENC_GUIDE_WIZARD_DURATION").ok().and_then(|v| v.parse::<f64>().ok()) {
            dur = Some(d);
        }
        if let Some(t) = std::env::var("FFENC_GUIDE_WIZARD_TRIM").ok().and_then(|v| v.parse::<f64>().ok()) {
            trim = t;
        }
        let b = self.build(trim);
        let c = crate::ui::theme::c();

        hint(ui, "Paste a chapter list from a web page, a video description or your notes. The wizard finds the times and titles, cleans them up, and lets you check them before you use or save them.");

        // ── Step 1 ────────────────────────────────────────────────
        ui.add_space(6.0);
        ui.label(RichText::new("1. Paste or open a chapter list").strong());
        ui.horizontal(|ui| {
            ui.label("Format");
            egui::ComboBox::from_id_salt(format!("{id}_wiz_format"))
                .selected_text(match self.format {
                    chapters::ChapterTextFormat::Auto => "Auto-detect",
                    chapters::ChapterTextFormat::Simple => "Simple list",
                    chapters::ChapterTextFormat::Ffmetadata => "FFmpeg (FFMETADATA1)",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.format, chapters::ChapterTextFormat::Auto, "Auto-detect");
                    ui.selectable_value(&mut self.format, chapters::ChapterTextFormat::Simple, "Simple list");
                    ui.selectable_value(&mut self.format, chapters::ChapterTextFormat::Ffmetadata, "FFmpeg (FFMETADATA1)");
                });
            tip(ui, FORMAT_TIP);
            if ui.button("Open .txt…").on_hover_text("Open a chapter list or an FFmpeg chapter file (.txt) into the box below.").clicked() {
                if let Some(pth) = rfd::FileDialog::new().set_title("Open chapter list").add_filter("Text files (*.txt)", &["txt"]).add_filter("All files", &["*"]).pick_file() {
                    match std::fs::read_to_string(&pth) {
                        Ok(t) => {
                            self.text = t.trim_start_matches('\u{feff}').to_string();
                            self.msg = None;
                        }
                        Err(e) => self.msg = Some((false, format!("Could not read {}: {e}", pth.display()))),
                    }
                }
            }
            if ui.add_enabled(!self.text.is_empty(), egui::Button::new("Clear")).on_hover_text("Empty the box.").clicked() {
                self.text.clear();
                self.msg = None;
            }
        });
        ui.add(
            egui::TextEdit::multiline(&mut self.text)
                .desired_rows(7)
                .desired_width(f32::INFINITY)
                .font(egui::TextStyle::Monospace)
                .hint_text("0:00 Intro\n12:30 – Boss fight [1]\n• Credits (1:02:03)\n\nor an FFmpeg chapter file:\n;FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\ntitle=Intro"),
        );
        if self.text.trim().is_empty() {
            hint(ui, "Paste a timestamp list, a numbered or table list, an OGM or Matroska XML chapter list, or an FFmpeg chapter file (FFMETADATA1), or click Open .txt…. The kind is detected automatically.");
        } else if let Some(e) = &b.error {
            ui.colored_label(c.warn, e);
        } else {
            let n = b.pasted.chapters.len();
            let plural = if n == 1 { "" } else { "s" };
            let forced = self.format != chapters::ChapterTextFormat::Auto;
            let mut line = if b.ffmetadata {
                format!("{}FFmpeg chapter file (FFMETADATA1) — found {n} chapter{plural}.", if forced { "" } else { "Detected " })
            } else {
                let kind = match b.kind {
                    ct::ListKind::Ogm => "OGM chapter list (CHAPTER01=)",
                    ct::ListKind::MatroskaXml => "Matroska chapter XML",
                    ct::ListKind::Simple => "simple chapter list",
                };
                format!("{}{kind} — found {n} chapter{plural}.", if forced { "" } else { "Detected " })
            };
            if !b.pasted.skipped.is_empty() {
                line.push_str(&format!(" {} line{} skipped (no time).", b.pasted.skipped.len(), if b.pasted.skipped.len() == 1 { "" } else { "s" }));
            }
            ui.colored_label(if n > 0 { c.ok } else { c.warn }, line);
            if !b.pasted.skipped.is_empty() {
                egui::CollapsingHeader::new("Skipped lines").id_salt(format!("{id}_wiz_skipped")).default_open(true).show(ui, |ui| {
                    for (n, t) in &b.pasted.skipped {
                        ui.label(RichText::new(format!("Line {n}: {t}")).small());
                    }
                });
            }
        }
        if !b.list.is_empty() {
            ui.add_space(4.0);
            let chk = ct::check(&b.list, dur);
            let bad_row = |i: usize| chk.past_end.contains(&i) || chk.out_of_order.contains(&i) || chk.duplicates.contains(&i);
            egui::ScrollArea::vertical().id_salt(format!("{id}_wiz_prev")).max_height(190.0).auto_shrink([false, true]).show(ui, |ui| {
                egui::Grid::new(format!("{id}_wiz_grid")).num_columns(3).striped(true).spacing([14.0, 2.0]).show(ui, |ui| {
                    for h in ["#", "Time", "Title"] {
                        ui.label(RichText::new(h).strong());
                    }
                    ui.end_row();
                    for (i, f) in b.list.iter().enumerate() {
                        let row = i + 1;
                        ui.label(row.to_string());
                        let t = RichText::new(chapters::fmt_ms(f.ms)).monospace();
                        ui.label(if bad_row(row) { t.color(c.warn) } else { t });
                        if f.title.is_empty() {
                            ui.label(RichText::new(format!("(no title – will be named Chapter {row})")).weak());
                        } else {
                            ui.label(&f.title);
                        }
                        ui.end_row();
                    }
                });
            });
        }

        // ── Step 2 ────────────────────────────────────────────────
        ui.add_space(8.0);
        ui.separator();
        ui.label(RichText::new("2. Check against the video").strong());
        if b.list.is_empty() {
            hint(ui, "Paste a list above first.");
        } else {
            match dur {
                Some(d) => hint(ui, format!("Video length after trim: {}", chapters::fmt_ms((d * 1000.0).round() as i64))),
                None => hint(ui, "Choose an input file to also check the times against the video length."),
            }
            if trim > 0.0 {
                ui.horizontal(|ui| {
                    let mut shift = !self.keep_times;
                    if ui.checkbox(&mut shift, format!("These times are from the original video – take off the trim start ({})", chapters::fmt_ms((trim * 1000.0).round() as i64))).changed() {
                        self.keep_times = !shift;
                    }
                    tip(ui, SHIFT_TIP);
                });
                if b.dropped > 0 {
                    crate::ui::common::warn(ui, format!("{} chapter{} before the trim start {} left out.", b.dropped, if b.dropped == 1 { " is" } else { "s are" }, if b.dropped == 1 { "and is" } else { "and are" }));
                }
            }
            let chk = ct::check(&b.list, dur);
            let was_unsorted = !ct::check(&b.unsorted, None).out_of_order.is_empty();
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.sort, "Sort by time");
                tip(ui, SORT_TIP);
            });
            if b.lacks_start || self.add_start {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.add_start, "Add a first chapter at 00:00:00 called \"Start\"");
                    tip(ui, START_TIP);
                });
            }
            ui.add_space(2.0);
            let mut all_good = true;
            if !chk.out_of_order.is_empty() {
                all_good = false;
                crate::ui::common::warn(ui, format!("Not in time order ({}). Tick Sort by time to fix this.", rows_text(&chk.out_of_order)));
            } else if self.sort && was_unsorted {
                ui.colored_label(c.ok, "Sorted by time.");
            }
            if !chk.duplicates.is_empty() {
                all_good = false;
                crate::ui::common::warn(ui, format!("Two chapters share a time ({}). Edit or delete one in the Chapter creator.", rows_text(&chk.duplicates)));
            }
            if !chk.past_end.is_empty() {
                all_good = false;
                crate::ui::common::warn(ui, format!("Past the end of the video ({}). Edit or delete them in the Chapter creator.", rows_text(&chk.past_end)));
            }
            if chk.no_start {
                all_good = false;
                crate::ui::common::warn(ui, "There is no chapter at 00:00:00. Tick the box above to add one, or carry on without.");
            } else if self.add_start {
                ui.colored_label(c.ok, "A first chapter at 00:00:00 is added.");
            }
            if all_good {
                ui.colored_label(c.ok, if dur.is_some() { "No problems found." } else { "No problems found (the video length is not known yet)." });
            }
            hint(ui, "These are warnings only; nothing is blocked.");
        }

        // ── Step 3 ────────────────────────────────────────────────
        ui.add_space(8.0);
        ui.separator();
        ui.label(RichText::new("3. Use or save").strong());
        ui.horizontal(|ui| {
            ui.label("File type");
            ui.radio_value(&mut self.kind, FileKind::Ffmetadata, "FFmpeg chapter file");
            ui.radio_value(&mut self.kind, FileKind::TextList, "Simple list (00:00:00 Title)");
            tip(ui, KIND_TIP);
        });
        if ui.add_enabled(!b.list.is_empty(), egui::Button::new("Save chapter file…")).clicked() {
            self.save(&b, dur);
        }
    }

    /// Fixed bar at the bottom of the wizard: use the chapters and close, or cancel.
    fn bottom_bar(&mut self, ui: &mut Ui, spec: &mut Spec, src: &Source, close: &std::cell::Cell<bool>) {
        let trim = std::env::var("FFENC_GUIDE_WIZARD_TRIM").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(src.trim_start);
        let b = self.build(trim);
        let have = !b.list.is_empty();
        ui.horizontal(|ui| {
            if ui.add_enabled(have, egui::Button::new(RichText::new("Use these chapters and close").strong()))
                .on_hover_text("Replace the manual chapter list with these chapters, set Chapters to Manual, and close the wizard")
                .clicked()
            {
                *spec.manual = ct::to_manual(&b.list);
                *spec.mode = ChapterMode::Manual;
                self.used = Some(format!("{} chapter{} placed in the manual list; Chapters is set to Manual.", b.list.len(), if b.list.len() == 1 { "" } else { "s" }));
                close.set(true);
            }
            if ui.add_enabled(have, egui::Button::new("Add to my list and close"))
                .on_hover_text("Add these chapters to the manual chapter list, set Chapters to Manual, and close the wizard")
                .clicked()
            {
                spec.manual.extend(ct::to_manual(&b.list));
                chapters::sort_manual(spec.manual);
                *spec.mode = ChapterMode::Manual;
                self.used = Some(format!("{} chapter{} added to the manual list; Chapters is set to Manual.", b.list.len(), if b.list.len() == 1 { "" } else { "s" }));
                close.set(true);
            }
            if ui.button("Cancel").on_hover_text("Close without using these chapters. The pasted text is kept, so it is still here when you reopen the wizard.").clicked() {
                close.set(true);
            }
        });
        hint(ui, "Closing the wizard with × or Cancel does not use the chapters, but keeps the pasted text for this session.");
        if let Some((ok, m)) = &self.msg {
            ui.colored_label(if *ok { crate::ui::theme::c().ok } else { crate::ui::theme::c().err }, m);
        }
    }

    fn save(&mut self, b: &Built, dur: Option<f64>) {
        let dlg = rfd::FileDialog::new().set_title("Save chapter file");
        let dlg = match self.kind {
            FileKind::Ffmetadata => dlg.add_filter("FFmpeg chapter file", &["ffmeta", "txt"]).set_file_name("chapters.ffmeta"),
            FileKind::TextList => dlg.add_filter("Text", &["txt"]).set_file_name("chapters.txt"),
        };
        let Some(path) = dlg.save_file() else { return };
        let crlf = cfg!(windows);
        let (text, note) = match self.kind {
            FileKind::TextList => (ct::to_text_list(&b.list, crlf), String::new()),
            FileKind::Ffmetadata => {
                let (list, dups, past) = ct::to_chapters(&b.list, dur);
                let mut note = String::new();
                if dups > 0 {
                    note.push_str(&format!(" {dups} with a repeated time left out."));
                }
                if past > 0 {
                    note.push_str(&format!(" {past} past the end of the video left out."));
                }
                if dur.is_none() {
                    note.push_str(" The video length is not known, so the last chapter is saved as 1 second long.");
                }
                (chapters::ffmetadata_with(&list, crlf), note)
            }
        };
        self.msg = Some(match std::fs::write(&path, text) {
            Ok(()) => (true, format!("Saved {}.{note}", path.display())),
            Err(e) => (false, format!("Could not save {}: {e}", path.display())),
        });
    }
}

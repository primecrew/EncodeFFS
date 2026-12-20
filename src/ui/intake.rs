//! File intake: the one place that knows how a preset takes files in.
//!
//! Three widgets, all with the same look (a bordered drop area), the same buttons
//! and the same drag-and-drop behaviour:
//!
//! * [`Slot`] – exactly one file (or one folder). A new file replaces the old one. The
//!   path stays an editable text field, so typing or pasting a path works. It is one
//!   row of the preset's form grid: label on the left, the drop area on the right, and
//!   (inside the drop area) the green info line the preset passes in.
//! * [`FileList`] – any number of files, with a heading, Add files… / Add folder… /
//!   Clear, and optionally reordering (grip, ⬆ ⬇, drag, sort buttons). The preset draws
//!   what follows each row's buttons.
//! * [`DropFile`] – exactly one file, laid out like [`FileList`] (heading, Choose file… / Clear,
//!   the bordered drop area with one row). For presets with a single video input.
//!
//! Both are configured with plain values (what they accept, the texts, the starting
//! folder) and keep no state of their own: the preset owns the `String` / `Vec<String>`
//! and its saved form stays exactly as it was.
//!
//! **Where a dropped file goes.** The window hands drops to [`claim_drop`] first. When
//! the pointer is over a [`Slot`] that accepts one of the files, that file goes to
//! that slot (the slot picks it up when it is drawn, a moment later in the same frame).
//! Everything else – no pointer position, the pointer over nothing, files the slot does
//! not take – goes to the preset's `on_drop`, which sorts files by type as before.
//!
//! Small pieces other lists reuse: [`drop_zone`], [`pick_files`], [`pick_folder`],
//! [`add_paths`], [`move_item`], [`drag_handle`] and [`modified`].

use std::path::{Path, PathBuf};

use eframe::egui::{self, Id, Pos2, Rect, RichText, Ui};
use ffenc::util::{expand_dropped, has_ext, natural_cmp, natural_sort_paths, stem};

use super::common::{
    browse_folder_button, button_room, combo_room, file_start_dir, files_hovering, hint, icon_button, last_input_dir, named, paint_drop_target, recent_combo, remember_input_dir, row_label, s, section,
};

// ---------------------------------------------------------------- shared pieces

/// The message in an empty drop area: a centred line, and a small hint under it.
pub fn empty_drop_message(ui: &mut Ui, text: &str, hint_text: &str, pad: f32) {
    ui.add_space(pad);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(text).size(15.0));
        hint(ui, hint_text);
    });
    ui.add_space(pad);
}

/// The bordered area files are dropped on. Highlighted while the OS drags files over the window.
pub fn drop_zone<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    let hovering = files_hovering(ui.ctx());
    let out = egui::Frame::group(ui.style()).inner_margin(6.0).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        add(ui)
    });
    if hovering {
        paint_drop_target(ui, out.response.rect);
    }
    out
}

/// "Add files…" dialog: the file type's filter plus "All files", starting in `start_dir`
/// (when it is not empty). The picked files come back in natural name order.
pub fn pick_files(file_type: &str, exts: &[&str], start_dir: &str) -> Option<Vec<PathBuf>> {
    let mut d = rfd::FileDialog::new().add_filter(file_type, exts).add_filter("All files", &["*"]);
    if !start_dir.is_empty() {
        d = d.set_directory(start_dir);
    }
    let mut v = d.pick_files()?;
    natural_sort_paths(&mut v);
    Some(v)
}

/// "Add folder…" dialog (opening in `start_dir` when it is not empty): the files directly inside
/// the picked folder, in natural order.
pub fn pick_folder(start_dir: &str) -> Option<Vec<PathBuf>> {
    let mut d = rfd::FileDialog::new();
    if !start_dir.is_empty() {
        d = d.set_directory(start_dir);
    }
    d.pick_folder().map(|d| expand_dropped(&[d]))
}

/// Add the files `accept` takes that are not in the list yet. Returns true when the list changed.
pub fn add_paths(files: &mut Vec<String>, paths: impl IntoIterator<Item = PathBuf>, accept: fn(&Path) -> bool) -> bool {
    let before = files.len();
    for p in paths {
        let sp = s(&p);
        if p.is_file() && accept(&p) && !files.contains(&sp) {
            files.push(sp);
        }
    }
    files.len() != before
}

/// Files dropped on the window: folders were already expanded (natural order), several loose
/// files come in Explorer's order, which is not reliable – so they are sorted naturally too.
pub fn add_dropped(files: &mut Vec<String>, paths: &[PathBuf], accept: fn(&Path) -> bool) -> bool {
    let mut v: Vec<PathBuf> = paths.iter().filter(|p| accept(p)).cloned().collect();
    natural_sort_paths(&mut v);
    add_paths(files, v, accept)
}

/// Move `v[from]` so it ends up just before the item currently at `before`
/// (`before == v.len()` = to the end).
pub fn move_item<T>(v: &mut Vec<T>, from: usize, before: usize) {
    if from >= v.len() || before > v.len() || before == from || before == from + 1 {
        return;
    }
    let item = v.remove(from);
    let to = if before > from { before - 1 } else { before };
    v.insert(to, item);
}

/// When the file was last changed (the epoch when unknown), for "Sort by modified date".
pub fn modified(p: impl AsRef<Path>) -> std::time::SystemTime {
    std::fs::metadata(p.as_ref()).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH)
}

/// A list row's file name (the whole path on hover).
pub fn file_name(ui: &mut Ui, path: &str) {
    ui.label(Path::new(path).file_name().unwrap_or_default().to_string_lossy()).on_hover_text(path);
}

/// Six-dot grip; returns the drag response. `scale` 1.0 fits a line of text, more suits taller rows.
pub fn drag_handle(ui: &mut Ui, scale: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(12.0, 18.0) * scale, egui::Sense::drag());
    let c = if resp.hovered() || resp.dragged() { ui.visuals().strong_text_color() } else { ui.visuals().weak_text_color() };
    for i in 0..3 {
        for j in 0..2 {
            ui.painter().circle_filled(egui::pos2(rect.left() + (3.5 + j as f32 * 5.0) * scale, rect.center().y + (i as f32 - 1.0) * 5.0 * scale), 1.4 * scale, c);
        }
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
    named(resp, egui::WidgetType::DragValue, "Drag handle: drag to reorder (or use the Move up / Move down buttons)")
}

// ---------------------------------------------------------------- single file / folder

enum SlotKind<'a> {
    File { what: &'a str, file_type: &'a str, exts: &'a [&'a str], accept: Option<fn(&Path) -> bool>, start_dir: &'a str },
    Folder { default_folder: &'a str, recents: &'a [String] },
}

/// One file (or one folder) of a preset's form. See the module docs.
pub struct Slot<'a> {
    key: &'a str,
    label: &'a str,
    kind: SlotKind<'a>,
}

impl<'a> Slot<'a> {
    /// A single file. `key` names the slot inside the preset (any short unique text),
    /// `what` completes "Drop … here" ("a video"), `file_type` + `exts` fill the Browse…
    /// dialog, and `start_dir` is where it opens when nothing better is known
    /// (usually Settings' input folder).
    pub fn file(key: &'a str, label: &'a str, what: &'a str, file_type: &'a str, exts: &'a [&'a str], start_dir: &'a str) -> Self {
        Slot { key, label, kind: SlotKind::File { what, file_type, exts, accept: None, start_dir } }
    }

    /// A video: what FFmpeg can open (the usual extensions, or any file that looks like one).
    pub fn video(key: &'a str, label: &'a str, start_dir: &'a str) -> Self {
        Self::file(key, label, "a video", ffenc::util::VIDEO_FILTER_NAME, ffenc::util::VIDEO_EXTS, start_dir).accept(ffenc::util::is_video_accept)
    }

    /// An audio file of one of `exts`.
    pub fn audio(key: &'a str, label: &'a str, exts: &'a [&'a str], start_dir: &'a str) -> Self {
        Self::file(key, label, "an audio file", "Audio", exts, start_dir)
    }

    /// A single folder with a Recent drop-down (Settings default first, then recents).
    pub fn folder(key: &'a str, label: &'a str, default_folder: &'a str, recents: &'a [String]) -> Self {
        Slot { key, label, kind: SlotKind::Folder { default_folder, recents } }
    }

    /// What a file may be when the extension list is not the whole story (for example any
    /// video FFmpeg can open). Without this, the extension list decides.
    pub fn accept(mut self, f: fn(&Path) -> bool) -> Self {
        if let SlotKind::File { accept, .. } = &mut self.kind {
            *accept = Some(f);
        }
        self
    }

    /// Draw the row (it ends the grid row). `info` draws under the field, inside the
    /// drop area (the green probe line). Returns true when the value changed – typed,
    /// browsed, cleared or dropped.
    pub fn show(self, ui: &mut Ui, value: &mut String, info: impl FnOnce(&mut Ui)) -> bool {
        let ctx = ui.ctx().clone();
        let id = ui.make_persistent_id(("intake_slot", self.key));
        let mut changed = false;
        row_label(ui, self.label);
        if let Some(p) = take_delivery(&ctx, id) {
            *value = p;
            changed = true;
        }
        let out = egui::Frame::group(ui.style()).inner_margin(4.0).show(ui, |ui| {
            // a grid cell lays out left to right: stack the field line and the info line
            ui.vertical(|ui| {
                ui.horizontal(|ui| changed |= self.controls(ui, value));
                info(ui);
            });
        });
        let rect = out.response.rect;
        if files_hovering(&ctx) {
            paint_drop_target(ui, rect);
        }
        register(&ctx, self.target(id, rect.intersect(ui.clip_rect())));
        if changed && matches!(self.kind, SlotKind::File { .. }) {
            if let Some(dir) = Path::new(value.trim()).parent().filter(|d| d.is_dir()) {
                remember_input_dir(&dir.to_string_lossy());
            }
        }
        ui.end_row();
        changed
    }

    /// Text field + buttons, on one line.
    fn controls(&self, ui: &mut Ui, value: &mut String) -> bool {
        let mut changed = false;
        let extra = match self.kind {
            SlotKind::File { .. } => button_room(ui, "Clear"),
            SlotKind::Folder { .. } => combo_room(ui),
        };
        // the field takes what's left, so the buttons stay inside the panel
        let w = (ui.available_width() - extra - button_room(ui, "Browse…")).max(80.0);
        let what = match self.kind {
            SlotKind::File { what, .. } => what,
            SlotKind::Folder { .. } => "a folder",
        };
        let field = egui::TextEdit::singleline(value).desired_width(w).hint_text(format!("Drop {what} here, or Browse…"));
        changed |= ui.add(field).changed();
        match self.kind {
            SlotKind::File { file_type, exts, start_dir, .. } => {
                if ui.button("Browse…").clicked() {
                    let mut d = rfd::FileDialog::new();
                    if let Some(s) = file_start_dir(value, &last_input_dir(), start_dir) {
                        d = d.set_directory(s);
                    }
                    if let Some(p) = d.add_filter(file_type, exts).add_filter("All files", &["*"]).pick_file() {
                        *value = s(&p);
                        changed = true;
                    }
                }
                if ui.add_enabled(!value.is_empty(), egui::Button::new("Clear")).clicked() {
                    value.clear();
                    changed = true;
                }
            }
            SlotKind::Folder { default_folder, recents } => {
                changed |= recent_combo(ui, self.key, value, default_folder, recents);
                changed |= browse_folder_button(ui, value, default_folder, recents);
            }
        }
        changed
    }

    fn target(&self, id: Id, rect: Rect) -> Target {
        match self.kind {
            SlotKind::File { exts, accept, .. } => Target { id, rect, folder: false, exts: exts.iter().map(|e| e.to_string()).collect(), accept },
            SlotKind::Folder { .. } => Target { id, rect, folder: true, exts: vec![], accept: None },
        }
    }
}

// ---------------------------------------------------------------- list of files

/// A list of files with its heading, buttons and drop area. See the module docs.
pub struct FileList<'a> {
    id: &'a str,
    heading: &'a str,
    file_type: &'a str,
    exts: &'a [&'a str],
    accept: fn(&Path) -> bool,
    empty_text: &'a str,
    empty_hint: &'a str,
    start_dir: &'a str,
    reorder_date_tip: Option<&'a str>,
    compact: bool,
}

impl<'a> FileList<'a> {
    /// `id` names the list's scroll area, `heading` is its section title, `file_type` + `exts`
    /// fill the Add files… dialog and `accept` decides which files may be in the list.
    pub fn new(id: &'a str, heading: &'a str, file_type: &'a str, exts: &'a [&'a str], accept: fn(&Path) -> bool) -> Self {
        FileList { id, heading, file_type, exts, accept, empty_text: "", empty_hint: "", start_dir: "", reorder_date_tip: None, compact: false }
    }

    /// What the empty drop area says: a line, and a small hint under it.
    pub fn empty(mut self, text: &'a str, hint: &'a str) -> Self {
        self.empty_text = text;
        self.empty_hint = hint;
        self
    }

    /// Where Add files… opens (usually Settings' input folder).
    pub fn start_dir(mut self, dir: &'a str) -> Self {
        self.start_dir = dir;
        self
    }

    /// The order matters (a join): numbered rows with a grip, ⬆ ⬇ and drag to reorder, and
    /// Sort by name / modified date / Reverse. `date_tip` is the hover text of the date sort.
    pub fn reorderable(mut self, date_tip: &'a str) -> Self {
        self.reorder_date_tip = Some(date_tip);
        self
    }

    /// Less tall (a list that is one section among many).
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    /// Draw the heading, the buttons and the list. `row` draws what follows each row's own
    /// buttons (the file's name, its info …). Returns true when the list changed (files added,
    /// removed, moved or sorted).
    pub fn show(self, ui: &mut Ui, files: &mut Vec<String>, mut row: impl FnMut(&mut Ui, &str)) -> bool {
        let mut changed = false;
        section(ui, self.heading);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Add files…").clicked() {
                if let Some(v) = pick_files(self.file_type, self.exts, self.start_dir) {
                    changed |= add_paths(files, v, self.accept);
                }
            }
            if ui.button("Add folder…").clicked() {
                if let Some(v) = pick_folder(self.start_dir) {
                    changed |= add_paths(files, v, self.accept);
                }
            }
            let some = !files.is_empty();
            if let Some(date_tip) = self.reorder_date_tip {
                ui.separator();
                if ui.add_enabled(some, egui::Button::new("Sort by name")).on_hover_text("Natural order: file2 before file10").clicked() {
                    files.sort_by(|a, b| natural_cmp(&stem(Path::new(a)), &stem(Path::new(b))).then_with(|| natural_cmp(a, b)));
                    changed = true;
                }
                if ui.add_enabled(some, egui::Button::new("Sort by modified date")).on_hover_text(date_tip).clicked() {
                    files.sort_by_key(|f| modified(f));
                    changed = true;
                }
                if ui.add_enabled(some, egui::Button::new("Reverse")).clicked() {
                    files.reverse();
                    changed = true;
                }
            }
            if ui.add_enabled(some, egui::Button::new("Clear")).clicked() {
                files.clear();
                changed = true;
            }
        });

        let (pad, max_height) = if self.compact { (12.0, 180.0) } else { (18.0, 300.0) };
        drop_zone(ui, |ui| {
            if files.is_empty() {
                empty_drop_message(ui, self.empty_text, self.empty_hint, pad);
                return;
            }
            let reorder = self.reorder_date_tip.is_some();
            let mut action: Option<(usize, usize)> = None; // (from, before)
            let mut remove: Option<usize> = None;
            let n = files.len();
            egui::ScrollArea::vertical().max_height(max_height).id_salt(self.id).show(ui, |ui| {
                for (i, f) in files.iter().enumerate() {
                    let line = ui.horizontal(|ui| {
                        if reorder {
                            drag_handle(ui, 1.0).dnd_set_drag_payload(i);
                            ui.label(RichText::new(format!("{:>2}.", i + 1)).monospace());
                            if icon_button(ui, i > 0, "⬆", &format!("Move file {} up", i + 1)).clicked() {
                                action = Some((i, i - 1));
                            }
                            if icon_button(ui, i + 1 < n, "⬇", &format!("Move file {} down", i + 1)).clicked() {
                                action = Some((i, i + 2));
                            }
                        }
                        if icon_button(ui, true, "✖", &format!("Remove file {} from the list", i + 1)).clicked() {
                            remove = Some(i);
                        }
                        row(ui, f);
                    });
                    let r = line.response;
                    if let (true, Some(pos), Some(from)) = (reorder, ui.ctx().pointer_interact_pos(), r.dnd_hover_payload::<usize>()) {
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
                move_item(files, from, before);
                changed = true;
            }
            if let Some(i) = remove {
                files.remove(i);
                changed = true;
            }
        });
        changed
    }
}

// ---------------------------------------------------------------- one file, as a drop box

/// One file, shown like [`FileList`]: a section heading, **Choose file…** / **Clear**, and the same
/// bordered drop area under them. Empty, the area shows the drop prompt and a small hint; with a
/// file, it shows one row with ✖, the file name (the full path on hover), the muted folder, and
/// the preset's own info line (probe result …). A **Type a path…** button shows a path box for
/// anyone who prefers to type or paste a path, as the old text field allowed.
///
/// Like the other widgets it keeps no state of its own: the preset owns the `String`.
pub struct DropFile<'a> {
    key: &'a str,
    heading: &'a str,
    what: &'a str,
    file_type: &'a str,
    exts: &'a [&'a str],
    empty_hint: &'a str,
    start_dir: &'a str,
}

impl<'a> DropFile<'a> {
    /// `key` names the box inside the preset (any short unique text), `heading` is its section
    /// title, `what` completes "Drop … here" ("a video"), `file_type` + `exts` fill the
    /// Choose file… dialog.
    pub fn new(key: &'a str, heading: &'a str, what: &'a str, file_type: &'a str, exts: &'a [&'a str]) -> Self {
        DropFile { key, heading, what, file_type, exts, empty_hint: "", start_dir: "" }
    }

    /// A video: what FFmpeg can open (the usual extensions, or any file that looks like one).
    pub fn video(key: &'a str, heading: &'a str) -> Self {
        Self::new(key, heading, "a video", ffenc::util::VIDEO_FILTER_NAME, ffenc::util::VIDEO_EXTS)
    }

    /// The small hint under the empty drop prompt.
    pub fn hint(mut self, text: &'a str) -> Self {
        self.empty_hint = text;
        self
    }

    /// Where Choose file… opens (usually Settings' input folder).
    pub fn start_dir(mut self, dir: &'a str) -> Self {
        self.start_dir = dir;
        self
    }

    /// Draw the heading, the buttons and the box. `info` draws the preset's status line under the
    /// file name. Returns true when the file changed (chosen, typed, cleared or removed).
    pub fn show(self, ui: &mut Ui, value: &mut String, info: impl FnOnce(&mut Ui)) -> bool {
        let mut changed = false;
        let typing_id = ui.make_persistent_id(("dropfile_typing", self.key));
        let mut typing = ui.data(|d| d.get_temp::<bool>(typing_id).unwrap_or(false));
        section(ui, self.heading);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Choose file…").clicked() {
                let mut d = rfd::FileDialog::new();
                if let Some(s) = file_start_dir(value, &last_input_dir(), self.start_dir) {
                    d = d.set_directory(s);
                }
                if let Some(p) = d.add_filter(self.file_type, self.exts).add_filter("All files", &["*"]).pick_file() {
                    *value = s(&p);
                    changed = true;
                }
            }
            if ui.add_enabled(!value.is_empty(), egui::Button::new("Clear")).clicked() {
                value.clear();
                changed = true;
            }
            let label = if typing { "Hide path box" } else { "Type a path…" };
            let tip = if typing { "Hide the box for typing or pasting a path" } else { "Type or paste the path of a file instead of choosing it" };
            if ui.small_button(label).on_hover_text(tip).clicked() {
                typing = !typing;
                ui.data_mut(|d| d.insert_temp(typing_id, typing));
            }
        });
        if typing {
            ui.horizontal(|ui| {
                ui.label("Path");
                let w = ui.available_width().max(80.0);
                if ui.add(egui::TextEdit::singleline(value).desired_width(w).hint_text(format!("Type or paste the path of {}", self.what))).changed() {
                    changed = true;
                }
            });
        }
        let mut remove = false;
        drop_zone(ui, |ui| {
            if value.trim().is_empty() {
                empty_drop_message(ui, &format!("Drop {} here, or use Choose file…", self.what), self.empty_hint, 12.0);
                return;
            }
            let path = value.trim().to_string();
            ui.horizontal(|ui| {
                if icon_button(ui, true, "✖", "Remove this file").clicked() {
                    remove = true;
                }
                ui.label(Path::new(&path).file_name().unwrap_or_default().to_string_lossy()).on_hover_text(&path);
                if let Some(dir) = Path::new(&path).parent().filter(|d| !d.as_os_str().is_empty()) {
                    hint(ui, dir.to_string_lossy());
                }
            });
            if !Path::new(&path).is_file() {
                ui.label(RichText::new(format!("File not found: {path}")).small().color(crate::ui::theme::c().err));
            }
            info(ui);
        });
        if remove {
            value.clear();
            changed = true;
        }
        if changed {
            if let Some(dir) = Path::new(value.trim()).parent().filter(|d| d.is_dir()) {
                remember_input_dir(&dir.to_string_lossy());
            }
        }
        changed
    }
}

// ---------------------------------------------------------------- routing a drop to a slot

/// A slot as the window sees it: where it is and what it takes.
#[derive(Clone)]
struct Target {
    id: Id,
    rect: Rect,
    folder: bool,
    exts: Vec<String>,
    accept: Option<fn(&Path) -> bool>,
}

impl Target {
    fn accepts(&self, p: &Path) -> bool {
        if self.folder {
            return p.is_dir();
        }
        match self.accept {
            Some(f) => f(p),
            None => {
                let exts: Vec<&str> = self.exts.iter().map(String::as_str).collect();
                has_ext(p, &exts)
            }
        }
    }
}

/// The slots drawn in the last frame.
#[derive(Clone, Default)]
struct Registry {
    pass: u64,
    targets: Vec<Target>,
}

/// A file handed to the slot `id` in pass `pass`.
#[derive(Clone)]
struct Delivery {
    pass: u64,
    id: Id,
    path: String,
}

fn registry_id() -> Id {
    Id::new("intake_targets")
}

fn delivery_id() -> Id {
    Id::new("intake_delivery")
}

fn register(ctx: &egui::Context, t: Target) {
    let now = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        let r = d.get_temp_mut_or_default::<Registry>(registry_id());
        if r.pass != now {
            r.pass = now;
            r.targets.clear();
        }
        r.targets.retain(|x| x.id != t.id);
        r.targets.push(t);
    });
}

fn take_delivery(ctx: &egui::Context, id: Id) -> Option<String> {
    let now = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        let del = d.get_temp::<Delivery>(delivery_id()).filter(|x| x.id == id && x.pass == now)?;
        d.remove::<Delivery>(delivery_id());
        Some(del.path)
    })
}

/// The slot under `pos` that takes one of `paths`: its index, the file, and the files left over
/// (the ones that slot would not take – it only keeps one).
fn pick_target(targets: &[Target], pos: Pos2, paths: &[PathBuf]) -> Option<(usize, PathBuf, Vec<PathBuf>)> {
    let ix = targets.iter().position(|t| t.rect.contains(pos))?;
    let t = &targets[ix];
    let files = if t.folder { paths.to_vec() } else { expand_dropped(paths) };
    let mine = files.iter().find(|p| t.accepts(p))?.clone();
    let rest = files.into_iter().filter(|p| !t.accepts(p)).collect();
    Some((ix, mine, rest))
}

/// Called by the window before it hands a drop to the preset. When the pointer is over a slot that
/// takes one of the files, that file is delivered to the slot (it applies it when it is drawn,
/// later in this frame) and the files left over are returned. `None` = nothing was placed
/// (no pointer position, not over a slot, or the slot takes none of the files): route
/// everything the usual way.
pub fn claim_drop(ctx: &egui::Context, paths: &[PathBuf]) -> Option<Vec<PathBuf>> {
    let pos = ctx.input(|i| i.pointer.hover_pos())?;
    let now = ctx.cumulative_pass_nr();
    let reg = ctx.data(|d| d.get_temp::<Registry>(registry_id()))?;
    // only slots drawn in the pass just before this one are on screen
    if reg.pass + 1 != now {
        return None;
    }
    let (ix, file, rest) = pick_target(&reg.targets, pos, paths)?;
    let delivery = Delivery { pass: now, id: reg.targets[ix].id, path: s(&file) };
    ctx.data_mut(|d| d.insert_temp(delivery_id(), delivery));
    ctx.request_repaint();
    Some(rest)
}

/// Called by the window after the form was drawn. A file that `claim_drop` handed to a slot but
/// that no slot took in this pass (the form did not draw that slot) is returned so the window can
/// route it through the preset's `on_drop` instead of losing the drop.
pub fn take_unplaced(ctx: &egui::Context) -> Option<PathBuf> {
    let now = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        let del = d.get_temp::<Delivery>(delivery_id()).filter(|x| x.pass == now)?;
        d.remove::<Delivery>(delivery_id());
        Some(PathBuf::from(del.path))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ffenc-intake-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn reorder() {
        let base = vec!['a', 'b', 'c', 'd'];
        let mv = |from, before| {
            let mut v = base.clone();
            move_item(&mut v, from, before);
            v.into_iter().collect::<String>()
        };
        assert_eq!(mv(0, 2), "bacd"); // drag a below b
        assert_eq!(mv(0, 4), "bcda"); // to the end
        assert_eq!(mv(3, 0), "dabc"); // to the top
        assert_eq!(mv(2, 1), "acbd"); // move up
        assert_eq!(mv(1, 3), "acbd"); // move down (before = i + 2)
        assert_eq!(mv(1, 1), "abcd");
        assert_eq!(mv(1, 2), "abcd"); // dropping onto its own lower edge
        assert_eq!(mv(9, 0), "abcd");
    }

    #[test]
    fn list_adds_only_what_it_accepts_once() {
        let d = tmp("add");
        let (a, b) = (d.join("a.mp4"), d.join("b.txt"));
        std::fs::write(&a, b"x").unwrap();
        std::fs::write(&b, b"x").unwrap();
        let mut files = vec![];
        fn mp4(p: &Path) -> bool {
            has_ext(p, &["mp4"])
        }
        assert!(add_paths(&mut files, [a.clone(), b.clone(), d.clone()], mp4));
        assert_eq!(files, vec![s(&a)]);
        assert!(!add_paths(&mut files, [a], mp4), "already in the list");
        assert!(!add_dropped(&mut files, &[b], mp4));
        let _ = std::fs::remove_dir_all(d);
    }

    fn target(id: &str, x: f32, exts: &[&str], folder: bool) -> Target {
        Target { id: Id::new(id), rect: Rect::from_min_size(egui::pos2(x, 0.0), egui::vec2(100.0, 20.0)), folder, exts: exts.iter().map(|e| e.to_string()).collect(), accept: None }
    }

    #[test]
    fn the_slot_under_the_pointer_takes_its_file_and_leaves_the_rest() {
        let d = tmp("pick");
        let (v, w, p) = (d.join("v.wav"), d.join("w.wav"), d.join("clip.mp4"));
        for f in [&v, &w, &p] {
            std::fs::write(f, b"x").unwrap();
        }
        let targets = vec![target("video", 0.0, &["mp4"], false), target("audio", 200.0, &["wav", "mp3"], false), target("dir", 400.0, &[], true)];
        let paths = vec![p.clone(), v.clone(), w.clone()];
        // over the audio slot: the first audio file goes there, the video is left for the preset
        let (ix, got, rest) = pick_target(&targets, egui::pos2(210.0, 5.0), &paths).unwrap();
        assert_eq!((ix, got, rest), (1, v.clone(), vec![p.clone()]));
        // over the video slot: the video goes there, the other files are left
        let (ix, got, rest) = pick_target(&targets, egui::pos2(10.0, 5.0), &paths).unwrap();
        assert_eq!((ix, got, rest), (0, p.clone(), vec![v.clone(), w.clone()]));
        // over a slot that takes none of them, or over nothing: not placed
        assert!(pick_target(&targets, egui::pos2(210.0, 5.0), std::slice::from_ref(&p)).is_none());
        assert!(pick_target(&targets, egui::pos2(150.0, 5.0), &paths).is_none());
        // a folder goes to a folder slot as it is; a file is not a folder
        assert_eq!(pick_target(&targets, egui::pos2(410.0, 5.0), std::slice::from_ref(&d)).map(|x| x.1), Some(d.clone()));
        assert!(pick_target(&targets, egui::pos2(410.0, 5.0), &paths).is_none());
        // a folder dropped on a file slot offers the files inside it
        assert_eq!(pick_target(&targets, egui::pos2(210.0, 5.0), std::slice::from_ref(&d)).map(|x| x.1), Some(v));
        let _ = std::fs::remove_dir_all(d);
    }

    /// End to end with a real egui context: draw a slot, then drop with the pointer over it.
    #[test]
    fn a_drop_over_a_slot_lands_in_that_slot() {
        let d = tmp("e2e");
        let wav = d.join("note.wav");
        std::fs::write(&wav, b"x").unwrap();
        let ctx = egui::Context::default();
        let mut value = String::new();
        let mut changed = false;
        let frame = |ctx: &egui::Context, pointer: Option<Pos2>, drop: Option<&Path>, value: &mut String, changed: &mut bool| -> Option<Vec<PathBuf>> {
            let mut raw = egui::RawInput::default();
            if let Some(p) = pointer {
                raw.events.push(egui::Event::PointerMoved(p));
            }
            let mut rest = None;
            let _ = ctx.run(raw, |ctx| {
                if let Some(p) = drop {
                    rest = claim_drop(ctx, &[p.to_path_buf()]);
                }
                egui::CentralPanel::default().show(ctx, |ui| {
                    egui::Grid::new("g").show(ui, |ui| {
                        *changed = Slot::file("audio", "Audio", "an audio file", "Audio", &["wav"], "").show(ui, value, |_| {});
                    });
                });
            });
            rest
        };
        // first frame draws the slot; find it
        frame(&ctx, None, None, &mut value, &mut changed);
        let rect = ctx.data(|d| d.get_temp::<Registry>(registry_id())).unwrap().targets[0].rect;
        // dropping with no pointer position changes nothing here (the preset's on_drop would route it)
        assert!(frame(&ctx, None, Some(&wav), &mut value, &mut changed).is_none());
        assert!(!changed && value.is_empty());
        // the pointer over the slot: the file lands in it
        frame(&ctx, Some(rect.center()), None, &mut value, &mut changed);
        let rest = frame(&ctx, Some(rect.center()), Some(&wav), &mut value, &mut changed);
        assert_eq!(rest, Some(vec![]));
        assert!(changed);
        assert_eq!(value, wav.to_string_lossy());
        let _ = std::fs::remove_dir_all(d);
    }

    /// A drop claimed for a slot that is then not drawn is handed back, not lost; one the slot took is not.
    #[test]
    fn a_claimed_drop_no_slot_took_is_handed_back() {
        let d = tmp("unplaced");
        let wav = d.join("note.wav");
        std::fs::write(&wav, b"x").unwrap();
        let ctx = egui::Context::default();
        let mut value = String::new();
        // pass 1: draw the slot
        let draw = |ctx: &egui::Context, pointer: Option<Pos2>, drop: Option<&Path>, show_slot: bool, value: &mut String| -> Option<PathBuf> {
            let mut raw = egui::RawInput::default();
            if let Some(p) = pointer {
                raw.events.push(egui::Event::PointerMoved(p));
            }
            let mut back = None;
            let _ = ctx.run(raw, |ctx| {
                if let Some(p) = drop {
                    let _ = claim_drop(ctx, &[p.to_path_buf()]);
                }
                egui::CentralPanel::default().show(ctx, |ui| {
                    if show_slot {
                        egui::Grid::new("g").show(ui, |ui| {
                            Slot::file("audio", "Audio", "an audio file", "Audio", &["wav"], "").show(ui, value, |_| {});
                        });
                    }
                });
                back = take_unplaced(ctx);
            });
            back
        };
        assert!(draw(&ctx, None, None, true, &mut value).is_none());
        let rect = ctx.data(|d| d.get_temp::<Registry>(registry_id())).unwrap().targets[0].rect;
        let at = Some(rect.center());
        draw(&ctx, at, None, true, &mut value);
        // the slot is drawn: it takes the file, nothing is handed back
        assert!(draw(&ctx, at, Some(&wav), true, &mut value).is_none());
        assert_eq!(value, wav.to_string_lossy());
        // the slot is not drawn in the pass of the drop: the file comes back for on_drop
        draw(&ctx, at, None, true, &mut value);
        value.clear();
        assert_eq!(draw(&ctx, at, Some(&wav), false, &mut value), Some(wav.clone()));
        assert!(value.is_empty());
        let _ = std::fs::remove_dir_all(d);
    }
}

//! Crop section and watermark placement (1.1), shared by every preset that re-encodes video.
//!
//! * [`Grabber`] – cached, background frame grabs (the app's FFmpeg) turned into textures.
//! * [`crop_row`] / [`crop_window`] – "Crop" row (Enable box, "Set up crop…", a one-line summary, the checks) and
//!   its window: the whole preview with draggable edges (Previous / Next step through 20/40/60/80 %), the four
//!   numbers, "Round to even", and the user's saved crops. [`crop_section`] is both for a form without a grid.
//! * [`watermark_row`] / [`watermark_window`] – "Add watermark" checkbox + "Set up watermark…"
//!   wizard for the encode presets; [`watermark_editor`] is the same editor, also used inline by
//!   the Add Watermark preset.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, TextureHandle, Ui, Vec2};
use ffenc::cmd::picture::{CropSettings, PictureSettings, Severity, Snap, WatermarkSettings};
use ffenc::ffmpeg::framegrab::{self, Frame};
use ffenc::ffmpeg::probe::MediaInfo;

use super::common::{hint, hover_tip, row_label_tip, Bg};
use super::intake;
use super::modes::Ctx;
use super::theme;

/// Watermark images offered by Browse (any file FFmpeg reads also works via "All files").
pub const WM_IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff"];
/// Where the 4 crop preview frames are taken.
pub const THUMB_AT: [f64; 4] = [0.2, 0.4, 0.6, 0.8];
/// Where the watermark preview frame is taken.
pub const PREVIEW_AT: f64 = 0.5;

pub const CROP_TIP: &str = "Cut pixels off the edges of the picture, for example black bars or a game HUD. One crop is used for every file. Off by default.";
pub const WM_TIP: &str = "Put an image (a logo, a name) on top of the video. PNG transparency is kept. Off by default.";

/// One video the previews can show.
#[derive(Debug, Clone, PartialEq)]
pub struct PicSource {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub duration: f64,
}

impl PicSource {
    pub fn from_info(path: &Path, i: &MediaInfo) -> Option<Self> {
        let v = i.video()?;
        Some(PicSource {
            path: path.to_path_buf(),
            width: v.width.unwrap_or(0),
            height: v.height.unwrap_or(0),
            duration: i.duration().or_else(|| i.any_duration()).unwrap_or(0.0),
        })
    }
    pub fn name(&self) -> String {
        self.path.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }
}

/// The FFmpeg the app is using (same folder as FFprobe when only that is known).
pub fn ffmpeg_path(cx: &Ctx) -> Option<PathBuf> {
    if let Some(f) = cx.ff {
        return Some(f.ffmpeg.clone());
    }
    cx.ffprobe.map(|fp| {
        let ext = fp.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
        fp.with_file_name(format!("ffmpeg{ext}"))
    })
}

// ---------------------------------------------------------------- frame cache

enum Slot {
    Busy(Bg<Result<(Frame, (u32, u32)), String>>),
    Ready(TextureHandle, (u32, u32)),
    Failed(String),
}

pub enum Got<'a> {
    Busy,
    Ready(&'a TextureHandle),
    Failed(&'a str),
}

/// Cached frame grabs. Keys: (file, position in ‰ or u32::MAX for still images, width).
#[derive(Default)]
pub struct Grabber {
    slots: HashMap<(PathBuf, u32, u32), Slot>,
}

const MAX_SLOTS: usize = 48;
const MAX_IMAGE_SIDE: u32 = 1024;

impl Grabber {
    fn poll(&mut self, ctx: &egui::Context) {
        for (k, slot) in self.slots.iter_mut() {
            if let Slot::Busy(t) = slot {
                if let Some(r) = t.poll() {
                    *slot = match r {
                        Ok((f, orig)) => {
                            let img = egui::ColorImage::from_rgba_unmultiplied([f.width as usize, f.height as usize], &f.rgba);
                            Slot::Ready(ctx.load_texture(format!("grab_{}_{}_{}", k.0.display(), k.1, k.2), img, egui::TextureOptions::LINEAR), orig)
                        }
                        Err(e) => Slot::Failed(e),
                    };
                }
            }
        }
    }

    fn request(&mut self, ctx: &egui::Context, ffmpeg: Option<&Path>, path: &Path, key: u32, at: Option<f64>, width: Option<u32>) -> Got<'_> {
        self.poll(ctx);
        let k = (path.to_path_buf(), key, width.unwrap_or(0));
        if !self.slots.contains_key(&k) {
            if self.slots.len() >= MAX_SLOTS {
                self.slots.retain(|_, s| matches!(s, Slot::Busy(_)));
            }
            let slot = match ffmpeg {
                None => Slot::Failed("FFmpeg not found – choose one in Settings › FFmpeg to use.".into()),
                Some(_) if !path.is_file() => Slot::Failed("File not found.".into()),
                Some(ff) => {
                    let (ff, p) = (ff.to_path_buf(), path.to_path_buf());
                    Slot::Busy(Bg::spawn(ctx, move || {
                        let f = framegrab::grab(&ff, &p, at, width)?;
                        let orig = (f.width, f.height);
                        Ok((shrink(f), orig))
                    }))
                }
            };
            self.slots.insert(k.clone(), slot);
        }
        match &self.slots[&k] {
            Slot::Busy(_) => Got::Busy,
            Slot::Ready(t, _) => Got::Ready(t),
            Slot::Failed(e) => Got::Failed(e),
        }
    }

    /// A frame `frac` (0–1) through `src`, `width` pixels wide.
    pub fn frame(&mut self, ctx: &egui::Context, ffmpeg: Option<&Path>, src: &PicSource, frac: f64, width: u32) -> Got<'_> {
        let w = if src.width > 0 { width.min(src.width) } else { width };
        self.request(ctx, ffmpeg, &src.path, (frac * 1000.0).round() as u32, Some(framegrab::time_at(src.duration, frac)), Some(w))
    }

    /// A still image (the watermark), with its own size.
    pub fn image(&mut self, ctx: &egui::Context, ffmpeg: Option<&Path>, path: &Path) -> Got<'_> {
        self.request(ctx, ffmpeg, path, u32::MAX, None, None)
    }

    /// Pixel size of a loaded still image.
    pub fn image_size(&self, path: &Path) -> Option<(u32, u32)> {
        match self.slots.get(&(path.to_path_buf(), u32::MAX, 0)) {
            Some(Slot::Ready(_, s)) => Some(*s),
            _ => None,
        }
    }
}

/// Keep textures small (big logos would waste memory).
fn shrink(f: Frame) -> Frame {
    if f.width <= MAX_IMAGE_SIDE && f.height <= MAX_IMAGE_SIDE {
        return f;
    }
    let Some(img) = image::RgbaImage::from_raw(f.width, f.height, f.rgba.clone()) else { return f };
    let s = MAX_IMAGE_SIDE as f64 / f.width.max(f.height) as f64;
    let (w, h) = (((f.width as f64 * s).round() as u32).max(1), ((f.height as f64 * s).round() as u32).max(1));
    let r = image::imageops::resize(&img, w, h, image::imageops::FilterType::Triangle);
    Frame { width: w, height: h, rgba: r.into_raw() }
}

// ---------------------------------------------------------------- runtime state

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Drag {
    Move,
    /// Corner: (moves left edge, moves top edge)
    Corner(bool, bool),
}

/// Per-form state that is not saved (selected file, open wizard, drags, frame cache).
#[derive(Default)]
pub struct PictureRt {
    pub grab: Grabber,
    pub sel: usize,
    pub wizard_open: bool,
    /// Which of the 4 crop preview frames is shown (index into THUMB_AT).
    pub frame: usize,
    /// The Crop window is open.
    pub crop_open: bool,
    /// Height the Crop window's controls took last frame (the preview gets what is left).
    crop_below: f32,
    /// Name typed in the Crop window's "Save these numbers as" box.
    crop_name: String,
    /// The saved crop last chosen or saved in the Crop window.
    crop_pick: Option<String>,
    /// The crop edge or corner being dragged on the preview (from press to release).
    crop_drag: Option<CropDrag>,
    drag: Option<(Drag, WatermarkSettings, Pos2)>,
}

impl PictureRt {
    /// Watermark image size, once it has been read.
    pub fn image_size(&self, wm: &WatermarkSettings) -> Option<(u32, u32)> {
        let p = wm.image.trim();
        (!p.is_empty()).then(|| self.grab.image_size(Path::new(p))).flatten()
    }
}

fn file_picker(ui: &mut Ui, id: &str, srcs: &[PicSource], sel: &mut usize) {
    if *sel >= srcs.len() {
        *sel = 0;
    }
    if srcs.len() > 1 {
        ui.horizontal(|ui| {
            ui.label("Show file");
            egui::ComboBox::from_id_salt((id, "pic_file")).width(320.0).selected_text(srcs[*sel].name()).show_ui(ui, |ui| {
                for (i, s) in srcs.iter().enumerate() {
                    ui.selectable_value(sel, i, format!("{}  ({}×{})", s.name(), s.width, s.height));
                }
            });
        });
    }
}

fn status_box(ui: &mut Ui, size: Vec2, text: &str, busy: bool) {
    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(r, 4.0, Color32::from_gray(40));
    ui.painter().rect_stroke(r, 4.0, Stroke::new(1.0_f32, Color32::from_gray(110)), StrokeKind::Inside);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink(8.0)).layout(egui::Layout::centered_and_justified(egui::Direction::TopDown)));
    if busy {
        child.spinner();
    } else {
        child.label(RichText::new(text).color(Color32::from_gray(230)));
    }
}

// ---------------------------------------------------------------- crop

fn crop_box(ui: &mut Ui, label: &str, v: &mut u32, max: u32) -> bool {
    ui.label(RichText::new(label).strong());
    let r = ui.add(egui::DragValue::new(v).range(0..=max.max(1)).speed(1.0).suffix(" px"));
    hover_tip(r, format!("Pixels to cut off the {} edge. Use even numbers.", label.to_lowercase())).changed()
}

/// The part of a picture shown in `r` (a `sw`×`sh` source) that the crop keeps.
fn crop_inner(r: Rect, sw: u32, sh: u32, c: &CropSettings) -> Rect {
    let (sx, sy) = (r.width() / sw.max(1) as f32, r.height() / sh.max(1) as f32);
    let min = egui::pos2(r.left() + c.left as f32 * sx, r.top() + c.top as f32 * sy);
    let max = egui::pos2(r.right() - c.right as f32 * sx, r.bottom() - c.bottom as f32 * sy);
    let min = min.min(r.max);
    Rect::from_min_max(min, max.max(min).min(r.max))
}

/// The crop drawn over a picture of a `sw`×`sh` source shown in `r`: what is cut is dimmed and the
/// kept part has a gold outline (also when nothing is cropped yet, so the edges can be grabbed).
fn paint_crop(p: &egui::Painter, r: Rect, sw: u32, sh: u32, c: &CropSettings) {
    if sw == 0 || sh == 0 {
        return;
    }
    let inner = crop_inner(r, sw, sh, c);
    if c.active() {
        let dim = Color32::from_black_alpha(170);
        p.rect_filled(Rect::from_min_max(r.min, egui::pos2(r.right(), inner.top())), 0.0, dim);
        p.rect_filled(Rect::from_min_max(egui::pos2(r.left(), inner.bottom()), r.max), 0.0, dim);
        p.rect_filled(Rect::from_min_max(egui::pos2(r.left(), inner.top()), egui::pos2(inner.left(), inner.bottom())), 0.0, dim);
        p.rect_filled(Rect::from_min_max(egui::pos2(inner.right(), inner.top()), egui::pos2(r.right(), inner.bottom())), 0.0, dim);
    }
    p.rect_stroke(inner, 0.0, Stroke::new(3.0_f32, Color32::BLACK), StrokeKind::Middle);
    p.rect_stroke(inner, 0.0, Stroke::new(2.0_f32, Color32::from_rgb(255, 215, 0)), StrokeKind::Middle);
}

/// Where a crop edge or corner can be grabbed on the preview.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Grip {
    Top,
    Right,
    Bottom,
    Left,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Grip {
    const ALL: [Grip; 8] = [Grip::Top, Grip::Right, Grip::Bottom, Grip::Left, Grip::TopLeft, Grip::TopRight, Grip::BottomLeft, Grip::BottomRight];
    fn moves_top(self) -> bool {
        matches!(self, Grip::Top | Grip::TopLeft | Grip::TopRight)
    }
    fn moves_bottom(self) -> bool {
        matches!(self, Grip::Bottom | Grip::BottomLeft | Grip::BottomRight)
    }
    fn moves_left(self) -> bool {
        matches!(self, Grip::Left | Grip::TopLeft | Grip::BottomLeft)
    }
    fn moves_right(self) -> bool {
        matches!(self, Grip::Right | Grip::TopRight | Grip::BottomRight)
    }
    fn cursor(self) -> egui::CursorIcon {
        match self {
            Grip::Top | Grip::Bottom => egui::CursorIcon::ResizeVertical,
            Grip::Left | Grip::Right => egui::CursorIcon::ResizeHorizontal,
            Grip::TopLeft | Grip::BottomRight => egui::CursorIcon::ResizeNwSe,
            Grip::TopRight | Grip::BottomLeft => egui::CursorIcon::ResizeNeSw,
        }
    }
    /// The point of the kept area this grip sits on, and the rectangle that catches the pointer.
    fn place(self, inner: Rect, reach: f32) -> (Pos2, Rect) {
        let c = inner.center();
        let at = match self {
            Grip::Top => egui::pos2(c.x, inner.top()),
            Grip::Bottom => egui::pos2(c.x, inner.bottom()),
            Grip::Left => egui::pos2(inner.left(), c.y),
            Grip::Right => egui::pos2(inner.right(), c.y),
            Grip::TopLeft => inner.left_top(),
            Grip::TopRight => inner.right_top(),
            Grip::BottomLeft => inner.left_bottom(),
            Grip::BottomRight => inner.right_bottom(),
        };
        let zone = match self {
            Grip::Top | Grip::Bottom => Rect::from_min_max(egui::pos2(inner.left(), at.y - reach), egui::pos2(inner.right(), at.y + reach)),
            Grip::Left | Grip::Right => Rect::from_min_max(egui::pos2(at.x - reach, inner.top()), egui::pos2(at.x + reach, inner.bottom())),
            _ => Rect::from_center_size(at, Vec2::splat(reach * 2.0 + 4.0)),
        };
        (at, zone)
    }
}

/// An edge dragged to `pos_px` (source pixels from that edge), kept even and at least 2 px of picture
/// away from the opposite edge.
fn dragged_edge(pos_px: f32, opposite: u32, total: u32) -> u32 {
    let max = total.saturating_sub(opposite.saturating_add(2));
    (pos_px.round().clamp(0.0, max as f32) as u32) & !1
}

/// A drag on the crop preview, fixed when the button goes down: which grip, where the pointer was,
/// the crop at that moment and the preview size (kept until release so the picture can't move).
#[derive(Clone, Copy, Debug)]
struct CropDrag {
    grip: Grip,
    from: Pos2,
    start: CropSettings,
    size: Vec2,
}

/// The preview with its crop on it and the edges and corners to drag. `r` is where the `sw`×`sh`
/// picture is drawn. The new edges follow the pointer's distance from where the drag started, measured
/// from the crop at that moment, so nothing builds up from frame to frame. Returns true when a drag
/// changed the crop.
fn crop_preview(ui: &mut Ui, id: egui::Id, r: Rect, sw: u32, sh: u32, crop: &mut CropSettings, drag: &mut Option<CropDrag>) -> bool {
    paint_crop(ui.painter(), r, sw, sh, crop);
    if sw == 0 || sh == 0 {
        *drag = None;
        return false;
    }
    const REACH: f32 = 7.0;
    let (sx, sy) = (r.width() / sw as f32, r.height() / sh as f32);
    let inner = crop_inner(r, sw, sh, crop);
    let (down, latest, origin) = ui.input(|i| (i.pointer.primary_down(), i.pointer.latest_pos(), i.pointer.press_origin()));
    if !down {
        *drag = None;
    }
    let mut hot: Option<Grip> = drag.map(|d| d.grip);
    // corners come last so they win where they overlap an edge
    for g in [Grip::Top, Grip::Right, Grip::Bottom, Grip::Left, Grip::TopLeft, Grip::TopRight, Grip::BottomLeft, Grip::BottomRight] {
        let (_, zone) = g.place(inner, REACH);
        let resp = ui.interact(zone, id.with(("crop_grip", g as u8)), Sense::drag());
        if drag.is_none() {
            if resp.hovered() {
                hot = Some(g);
            }
            if resp.drag_started() {
                if let Some(from) = origin.or(latest) {
                    *drag = Some(CropDrag { grip: g, from, start: *crop, size: r.size() });
                    hot = Some(g);
                }
            }
        }
    }
    let mut changed = false;
    if let (Some(d), Some(p)) = (*drag, latest) {
        let before = *crop;
        let (dx, dy) = ((p.x - d.from.x) / sx, (p.y - d.from.y) / sy);
        let s = d.start;
        if d.grip.moves_top() {
            crop.top = dragged_edge(s.top as f32 + dy, crop.bottom, sh);
        }
        if d.grip.moves_bottom() {
            crop.bottom = dragged_edge(s.bottom as f32 - dy, crop.top, sh);
        }
        if d.grip.moves_left() {
            crop.left = dragged_edge(s.left as f32 + dx, crop.right, sw);
        }
        if d.grip.moves_right() {
            crop.right = dragged_edge(s.right as f32 - dx, crop.left, sw);
        }
        changed = *crop != before;
    }
    if let Some(g) = hot {
        ui.ctx().set_cursor_icon(g.cursor());
    }
    // the handles, on the current (possibly just moved) crop
    let inner = crop_inner(r, sw, sh, crop);
    for g in Grip::ALL {
        let (at, _) = g.place(inner, REACH);
        let size = match g {
            Grip::Top | Grip::Bottom => egui::vec2(34.0, 8.0),
            Grip::Left | Grip::Right => egui::vec2(8.0, 34.0),
            _ => egui::vec2(12.0, 12.0),
        };
        let fill = if hot == Some(g) { Color32::WHITE } else { Color32::from_rgb(255, 215, 0) };
        let h = Rect::from_center_size(at, size);
        ui.painter().rect_filled(h, 2.0, fill);
        ui.painter().rect_stroke(h, 2.0, Stroke::new(1.5_f32, Color32::BLACK), StrokeKind::Outside);
    }
    changed
}

/// Plain text for one file's crop checks (worst first).
pub fn crop_issues(c: &CropSettings, srcs: &[PicSource]) -> Vec<(Severity, String)> {
    let mut sizes: Vec<(u32, u32)> = srcs.iter().filter(|s| s.width > 0 && s.height > 0).map(|s| (s.width, s.height)).collect();
    sizes.dedup();
    let multi = {
        let mut u = sizes.clone();
        u.sort();
        u.dedup();
        u.len() > 1
    };
    let mut out = vec![];
    for s in srcs.iter().filter(|s| s.width > 0) {
        for i in c.check(s.width, s.height) {
            let t = if multi { format!("{} ({}×{}): {}", s.name(), s.width, s.height, i.text) } else { i.text };
            if !out.iter().any(|(_, x)| *x == t) {
                out.push((i.severity, t));
            }
        }
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.0));
    out
}

/// The crop's checks as lines of text, with the "Round to even" fix when something is odd.
fn issues_ui(ui: &mut Ui, crop: &mut CropSettings, srcs: &[PicSource], sw: u32, sh: u32) {
    let issues = crop_issues(crop, srcs);
    for (sev, t) in &issues {
        match sev {
            Severity::Error => {
                ui.label(RichText::new(format!("✖ {t}")).color(theme::c().err).strong());
            }
            Severity::Warn => {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("⚠ {t}")).color(theme::c().err));
                });
            }
            Severity::Note => hint(ui, t.clone()),
        }
    }
    if issues.iter().any(|(s, _)| *s == Severity::Warn)
        && hover_tip(ui.button("Round to even"), "Change odd values to even numbers so normal video encodes cleanly.").clicked()
    {
        crop.round_to_even(sw, sh);
    }
}

/// One line about the crop: "Top 140, Bottom 140: result 1920×800".
fn crop_summary(crop: &CropSettings, src: Option<&PicSource>) -> String {
    if !crop.active() {
        return "No crop set yet".into();
    }
    match src.filter(|s| s.width > 0).and_then(|s| crop.result_size(s.width, s.height)) {
        Some((w, h)) => format!("{}: result {w}×{h}", crop.edges_text()),
        None => crop.edges_text(),
    }
}

/// Grid row: "Crop  [x] Enable cropping  [Set up crop…]  Top 140, Bottom 140: result 1920×800". Checking the
/// box while nothing is cropped yet opens the Crop window ([`crop_window`], shown by the caller).
pub fn crop_row(ui: &mut Ui, crop: &mut CropSettings, srcs: &[PicSource], rt: &mut PictureRt) {
    // user-guide screenshots only (see shot.rs): open the window once
    static GUIDE_OPENED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if crop.enabled && !srcs.is_empty() && std::env::var("FFENC_GUIDE_CROP_WINDOW").is_ok_and(|v| v == "1") && !GUIDE_OPENED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        rt.crop_open = true;
    }
    row_label_tip(ui, "Crop", CROP_TIP);
    ui.vertical(|ui| {
        ui.horizontal_wrapped(|ui| {
            let was = crop.enabled;
            hover_tip(ui.checkbox(&mut crop.enabled, "Enable cropping"), CROP_TIP);
            if crop.enabled && !was && !crop.active() {
                rt.crop_open = true; // walk the user through it
            }
            if hover_tip(ui.add_enabled(crop.enabled, egui::Button::new("Set up crop…")), "Open the preview: drag the edges or type the numbers, and use your saved crops.").clicked() {
                rt.crop_open = true;
            }
            if crop.enabled {
                let cur = srcs.get(rt.sel.min(srcs.len().saturating_sub(1)));
                let text = crop_summary(crop, cur);
                if crop.active() {
                    ui.label(text);
                } else {
                    hint(ui, text);
                }
            }
        });
        if crop.enabled {
            let (sw, sh) = srcs.get(rt.sel).map(|s| (s.width, s.height)).unwrap_or((0, 0));
            issues_ui(ui, crop, srcs, sw, sh);
        }
    });
    ui.end_row();
}

/// The Crop window (open while `rt.crop_open` and cropping is on). Like the watermark window it is a
/// normal movable window; changes apply as they are made, and Done (or the ✕) closes it.
pub fn crop_window(cx: &Ctx, id: &str, crop: &mut CropSettings, srcs: &[PicSource], rt: &mut PictureRt) {
    if !rt.crop_open || !crop.enabled {
        rt.crop_open = false;
        return;
    }
    let mut open = true;
    let mut done = false;
    super::common::fit(egui::Window::new("Set up crop").id(egui::Id::new((id, "crop_win"))).open(&mut open).collapsible(false).resizable(true).default_size([1040.0, 760.0]), cx.egui, false)
        .remember("crop", true)
        .show(cx.egui, |ui| crop_editor(ui, cx, id, crop, srcs, rt, &mut done));
    if !open || done {
        rt.crop_open = false;
    }
}

/// Width of the Saved crops list on the left of the Crop window.
const CROP_SIDEBAR_W: f32 = 210.0;

/// The Crop window's content: Saved crops on the left; on the right the whole preview (sized to the room
/// left by the controls under it), Previous / Next, the four edges, the checks and Done.
fn crop_editor(ui: &mut Ui, cx: &Ctx, id: &str, crop: &mut CropSettings, srcs: &[PicSource], rt: &mut PictureRt, done: &mut bool) {
    file_picker(ui, id, srcs, &mut rt.sel);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(CROP_SIDEBAR_W);
            saved_crops_ui(ui, cx, crop, rt);
        });
        ui.separator();
        ui.vertical(|ui| crop_main(ui, cx, id, crop, srcs, rt, done));
    });
}

/// The right side of the Crop window.
fn crop_main(ui: &mut Ui, cx: &Ctx, id: &str, crop: &mut CropSettings, srcs: &[PicSource], rt: &mut PictureRt, done: &mut bool) {
    let cur = srcs.get(rt.sel);
    let (sw, sh) = cur.map(|s| (s.width, s.height)).unwrap_or((0, 0));
    let maxw = if sw > 0 { sw } else { 8192 };
    let maxh = if sh > 0 { sh } else { 8192 };
    let below_from;
    if let Some(src) = cur {
        let n = THUMB_AT.len();
        rt.frame = rt.frame.min(n - 1);
        let f = THUMB_AT[rt.frame];
        let ff = ffmpeg_path(cx);
        // room for the picture: what the window has, minus the controls under it (measured when no drag
        // is going on). While an edge is dragged the size stays as it was, so the picture never moves.
        let size = match rt.crop_drag {
            Some(d) => d.size,
            None => {
                let room_h = ui.available_height().min(cx.egui.screen_rect().height() - 60.0);
                let below = if rt.crop_below > 0.0 { rt.crop_below } else { 230.0 };
                let max_h = (room_h - below - 16.0).max(140.0);
                let (iw, ih) = if src.width > 0 && src.height > 0 { (src.width as f32, src.height as f32) } else { (16.0, 9.0) };
                let scale = ((ui.available_width() - 16.0).max(200.0) / iw).min(max_h / ih);
                egui::vec2((iw * scale).round(), (ih * scale).round())
            }
        };
        let (outer, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), size.y + 12.0), Sense::hover());
        let r = Rect::from_center_size(outer.center(), size);
        match rt.grab.frame(cx.egui, ff.as_deref(), src, f, 1024) {
            Got::Ready(t) => {
                ui.painter().image(t.id(), r, Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
                crop_preview(ui, egui::Id::new((id, "crop_preview")), r, src.width, src.height, crop, &mut rt.crop_drag);
            }
            Got::Busy => {
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
                status_box(&mut child, size, "", true);
            }
            Got::Failed(e) => {
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
                status_box(&mut child, size, e, false);
            }
        }
        below_from = ui.cursor().top();
        ui.horizontal(|ui| {
            let prev = ui.add_enabled(rt.frame > 0, egui::Button::new("◀ Previous"));
            if hover_tip(prev, "Show the frame before this one.").clicked() {
                rt.frame -= 1;
            }
            ui.label(RichText::new(format!("{} of {n} ({} %)", rt.frame + 1, (f * 100.0).round() as u32)).strong());
            let next = ui.add_enabled(rt.frame + 1 < n, egui::Button::new("Next ▶"));
            if hover_tip(next, "Show the next frame.").clicked() {
                rt.frame += 1;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if sw > 0 {
                    match crop.result_size(sw, sh) {
                        Some((w, h)) => ui.label(RichText::new(format!("Source {sw}×{sh}, result {w}×{h}")).strong()),
                        None => ui.colored_label(theme::c().err, format!("Source {sw}×{sh}, nothing left")),
                    };
                }
            });
        });
        ui.add_space(2.0);
        hint(ui, "Drag a gold edge or corner on the picture, or type the numbers.");
        ui.add_space(2.0);
    } else {
        rt.crop_drag = None;
        hint(ui, "Choose a video to see a preview. You can still type the numbers and use your saved crops.");
        below_from = ui.cursor().top();
    }
    ui.horizontal_wrapped(|ui| {
        crop_box(ui, "Top", &mut crop.top, maxh);
        ui.add_space(10.0);
        crop_box(ui, "Right", &mut crop.right, maxw);
        ui.add_space(10.0);
        crop_box(ui, "Bottom", &mut crop.bottom, maxh);
        ui.add_space(10.0);
        crop_box(ui, "Left", &mut crop.left, maxw);
    });
    issues_ui(ui, crop, srcs, sw, sh);
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if ui.add(egui::Button::new(RichText::new("Done").strong())).clicked() {
            *done = true;
        }
        hint(ui, "The crop is kept with this job and saved with the preset.");
    });
    if rt.crop_drag.is_none() {
        rt.crop_below = (ui.min_rect().bottom() - below_from).max(0.0);
    }
}

/// "Saved crops", the list on the left of the Crop window: click one to use its four numbers, or save the
/// current numbers under a name. The list lives in the settings (shared by every preset with Crop);
/// changes are queued with [`queue_crop_edit`] and the app applies them.
fn saved_crops_ui(ui: &mut Ui, cx: &Ctx, crop: &mut CropSettings, rt: &mut PictureRt) {
    use ffenc::cmd::picture::{clean_crop_preset_name, find_crop_preset, CROP_PRESET_NAME_MAX};
    let list = &cx.settings.crop_presets;
    ui.label(RichText::new("Saved crops").strong());
    ui.add_space(2.0);
    if list.is_empty() {
        hint(ui, "Nothing saved yet. Set the numbers, type a name below and press Save.");
    } else {
        let list_h = (ui.available_height() - 170.0).clamp(80.0, 420.0);
        egui::ScrollArea::vertical().id_salt("saved_crops_list").max_height(list_h).auto_shrink([false, true]).show(ui, |ui| {
            ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
                for p in list {
                    let edges = p.crop().edges_text();
                    let tip = if edges.is_empty() { "No edges cut.".to_string() } else { format!("{edges}. Click to use these numbers.") };
                    let chosen = rt.crop_pick.as_deref() == Some(p.name.as_str());
                    if hover_tip(ui.selectable_label(chosen, &p.name), &tip).clicked() {
                        *crop = p.crop();
                        rt.crop_pick = Some(p.name.clone());
                        rt.crop_name = p.name.clone();
                    }
                }
            });
        });
    }
    let picked = rt.crop_pick.clone().filter(|n| find_crop_preset(list, n).is_some());
    ui.add_space(4.0);
    ui.separator();
    ui.label("Save these numbers as");
    ui.add(egui::TextEdit::singleline(&mut rt.crop_name).hint_text("for example TikTok 9:16").desired_width(f32::INFINITY).char_limit(CROP_PRESET_NAME_MAX));
    let name = clean_crop_preset_name(&rt.crop_name);
    let exists = find_crop_preset(list, &name).is_some();
    ui.horizontal(|ui| {
        let tip = if exists { "A saved crop with this name exists. Replace its numbers with the ones on the right." } else { "Keep the four numbers on the right under this name, to use again in any preset with Crop." };
        if hover_tip(ui.add_enabled(!name.is_empty(), egui::Button::new(if exists { "Replace" } else { "Save" })), tip).clicked() {
            queue_crop_edit(cx.egui, CropEdit::Save { name: name.clone(), crop: *crop });
            rt.crop_pick = Some(name.clone());
        }
        let del = ui.add_enabled(picked.is_some(), egui::Button::new("Delete"));
        if hover_tip(del, "Remove the saved crop chosen in the list. Presets that already use its numbers keep them.").clicked() {
            if let Some(n) = picked.clone() {
                queue_crop_edit(cx.egui, CropEdit::Delete(n));
                rt.crop_pick = None;
            }
        }
    });
    hint(ui, "Saved crops are in pixels, so they fit videos of the same size. Every preset with Crop shares them.");
}

/// A change to the saved crops, asked for by the Crop window and applied by the app (which owns the
/// settings and saves them).
#[derive(Clone)]
pub enum CropEdit {
    Save { name: String, crop: CropSettings },
    Delete(String),
}

fn crop_edits_id() -> egui::Id {
    egui::Id::new("crop_edits")
}

fn queue_crop_edit(ctx: &egui::Context, e: CropEdit) {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Vec<CropEdit>>(crop_edits_id()).push(e));
    ctx.request_repaint();
}

/// The saved-crop changes asked for since the last call.
pub fn take_crop_edits(ctx: &egui::Context) -> Vec<CropEdit> {
    ctx.data_mut(|d| std::mem::take(d.get_temp_mut_or_default::<Vec<CropEdit>>(crop_edits_id())))
}

/// The Crop row on its own (for forms that have no video-options grid) and its window.
pub fn crop_section(ui: &mut Ui, cx: &Ctx, id: &str, crop: &mut CropSettings, srcs: &[PicSource], rt: &mut PictureRt) {
    egui::Grid::new((id, "crop_sec")).num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| crop_row(ui, crop, srcs, rt));
    crop_window(cx, id, crop, srcs, rt);
}

// ---------------------------------------------------------------- watermark

/// Grid row: "Watermark  [x] Add watermark  [Set up watermark…]  logo.png".
pub fn watermark_row(ui: &mut Ui, wm: &mut WatermarkSettings, rt: &mut PictureRt) {
    row_label_tip(ui, "Watermark", WM_TIP);
    ui.horizontal_wrapped(|ui| {
        let was = wm.enabled;
        hover_tip(ui.checkbox(&mut wm.enabled, "Add watermark"), WM_TIP);
        if wm.enabled && !was && wm.image.trim().is_empty() {
            rt.wizard_open = true; // walk the user through it
        }
        if wm.enabled {
            if ui.button("Set up watermark…").clicked() {
                rt.wizard_open = true;
            }
            let img = wm.image.trim();
            if img.is_empty() {
                ui.colored_label(theme::c().err, "No image chosen yet");
            } else {
                let name = Path::new(img).file_name().unwrap_or_default().to_string_lossy().into_owned();
                ui.label(format!("{name} · {} % opacity", wm.opacity_pct));
            }
        }
    });
    ui.end_row();
}

/// The wizard window for encode presets (open while `rt.wizard_open`).
pub fn watermark_window(cx: &Ctx, id: &str, pic: &mut PictureSettings, srcs: &[PicSource], rt: &mut PictureRt) {
    if !rt.wizard_open || !pic.watermark.enabled {
        rt.wizard_open = false;
        return;
    }
    let mut open = true;
    let mut done = false;
    super::common::fit(egui::Window::new("Set up watermark").id(egui::Id::new((id, "wm_wizard"))).open(&mut open).collapsible(false).resizable(true).default_width(820.0), cx.egui, true)
        .remember("watermark", true)
        .show(cx.egui, |ui| {
            watermark_editor(ui, cx, id, pic, srcs, rt);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(RichText::new("Done").strong())).clicked() {
                    done = true;
                }
                hint(ui, "Settings are kept with this job and saved with the preset.");
            });
        });
    if !open || done {
        rt.wizard_open = false;
    }
}

/// Frame (cropped) size for placing the watermark on `src`.
fn frame_size(pic: &PictureSettings, src: Option<&PicSource>) -> (u32, u32) {
    match src {
        Some(s) if s.width > 0 && s.height > 0 => {
            if pic.crop.active() {
                pic.crop.result_size(s.width, s.height).unwrap_or((s.width, s.height))
            } else {
                (s.width, s.height)
            }
        }
        _ => (1920, 1080),
    }
}

/// The watermark editor: image, preview with drag + resize handles, numbers, snaps, opacity.
pub fn watermark_editor(ui: &mut Ui, cx: &Ctx, id: &str, pic: &mut PictureSettings, srcs: &[PicSource], rt: &mut PictureRt) {
    let ff = ffmpeg_path(cx);
    egui::Grid::new((id, "wm_img")).num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        intake::Slot::file("wm_image", "Watermark image", "an image", "Images", WM_IMAGE_EXTS, &cx.settings.input_folder).show(ui, &mut pic.watermark.image, |_| {});
    });
    let img_path = PathBuf::from(pic.watermark.image.trim());
    let mut img_tex: Option<TextureHandle> = None;
    let mut img_err: Option<String> = None;
    if !pic.watermark.image.trim().is_empty() {
        match rt.grab.image(cx.egui, ff.as_deref(), &img_path) {
            Got::Ready(t) => img_tex = Some(t.clone()),
            Got::Busy => {}
            Got::Failed(e) => img_err = Some(e.to_string()),
        }
    }
    let img_size = rt.image_size(&pic.watermark);
    if let Some(e) = &img_err {
        ui.colored_label(theme::c().err, format!("Can't read the image. {e}"));
    } else if let Some((w, h)) = img_size {
        hint(ui, format!("Image {w}×{h}"));
    } else if pic.watermark.image.trim().is_empty() {
        ui.colored_label(theme::c().warn, "Choose an image: a PNG with transparency works best.");
    }

    file_picker(ui, &format!("{id}_wm"), srcs, &mut rt.sel);
    let src = srcs.get(rt.sel);
    let (fw, fh) = frame_size(pic, src);
    let (fwf, fhf) = (fw as f64, fh as f64);

    // ---- preview canvas
    let avail = ui.available_width().clamp(320.0, 960.0);
    let mut cw = avail;
    let mut chh = cw * fh as f32 / fw as f32;
    if chh > 540.0 {
        chh = 540.0;
        cw = chh * fw as f32 / fh as f32;
    }
    let (resp, painter) = ui.allocate_painter(egui::vec2(cw, chh), Sense::click_and_drag());
    let r = resp.rect;
    let frame_tex = src.map(|s| rt.grab.frame(cx.egui, ff.as_deref(), s, PREVIEW_AT, 960));
    match frame_tex {
        Some(Got::Ready(t)) => {
            let s = src.unwrap();
            let c = &pic.crop;
            let uv = if c.active() && s.width > 0 && s.height > 0 && c.result_size(s.width, s.height).is_some() {
                Rect::from_min_max(
                    egui::pos2(c.left as f32 / s.width as f32, c.top as f32 / s.height as f32),
                    egui::pos2(1.0 - c.right as f32 / s.width as f32, 1.0 - c.bottom as f32 / s.height as f32),
                )
            } else {
                Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0))
            };
            painter.image(t.id(), r, uv, Color32::WHITE);
        }
        other => {
            painter.rect_filled(r, 0.0, Color32::from_gray(45));
            let msg = match other {
                Some(Got::Busy) => "Loading the preview frame…".to_string(),
                Some(Got::Failed(e)) => e.to_string(),
                _ => "Choose a video to see a frame from the middle of it.".to_string(),
            };
            painter.text(r.center(), egui::Align2::CENTER_CENTER, msg, egui::FontId::proportional(16.0), Color32::from_gray(225));
        }
    }
    painter.rect_stroke(r, 0.0, Stroke::new(1.0_f32, Color32::from_gray(120)), StrokeKind::Outside);

    let scale = r.width() as f64 / fwf;
    let wm = &mut pic.watermark;
    let (wpx, hpx) = wm.size_px(fwf, fhf, img_size);
    let wr = Rect::from_min_size(
        egui::pos2(r.left() + (wm.x * fwf * scale) as f32, r.top() + (wm.y * fhf * scale) as f32),
        egui::vec2((wpx * scale) as f32, (hpx * scale) as f32),
    );
    let clip = painter.with_clip_rect(r);
    if let Some(t) = &img_tex {
        let a = (wm.opacity() * 255.0).round() as u8;
        clip.image(t.id(), wr, Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::from_white_alpha(a));
    } else {
        clip.rect_filled(wr, 0.0, Color32::from_white_alpha(60));
        clip.text(wr.center(), egui::Align2::CENTER_CENTER, "Watermark", egui::FontId::proportional(14.0), Color32::WHITE);
    }
    clip.rect_stroke(wr, 0.0, Stroke::new(3.0_f32, Color32::BLACK), StrokeKind::Middle);
    clip.rect_stroke(wr, 0.0, Stroke::new(1.5_f32, Color32::from_rgb(255, 215, 0)), StrokeKind::Middle);
    let hs = 16.0;
    let corners = [(wr.left_top(), true, true), (wr.right_top(), false, true), (wr.left_bottom(), true, false), (wr.right_bottom(), false, false)];
    for (p, _, _) in corners {
        let h = Rect::from_center_size(p, egui::vec2(hs, hs));
        painter.rect_filled(h, 2.0, Color32::from_rgb(255, 215, 0));
        painter.rect_stroke(h, 2.0, Stroke::new(2.0_f32, Color32::BLACK), StrokeKind::Inside);
    }

    // ---- mouse: drag to move, corner handles resize
    let hit = |pos: Pos2| -> Option<Drag> {
        for (p, l, t) in corners {
            if Rect::from_center_size(p, egui::vec2(hs + 8.0, hs + 8.0)).contains(pos) {
                return Some(Drag::Corner(l, t));
            }
        }
        wr.contains(pos).then_some(Drag::Move)
    };
    if let Some(pos) = resp.hover_pos() {
        match rt.drag.as_ref().map(|d| d.0).or_else(|| hit(pos)) {
            Some(Drag::Move) => cx.egui.set_cursor_icon(egui::CursorIcon::Grab),
            Some(Drag::Corner(l, t)) => cx.egui.set_cursor_icon(if l == t { egui::CursorIcon::ResizeNwSe } else { egui::CursorIcon::ResizeNeSw }),
            None => {}
        }
    }
    if resp.drag_started() {
        if let Some(pos) = resp.interact_pointer_pos() {
            rt.drag = hit(pos).map(|d| (d, wm.clone(), pos));
        }
    }
    if let (Some((d, start, p0)), Some(pos)) = (rt.drag.clone(), resp.interact_pointer_pos()) {
        if resp.dragged() {
            let dx = (pos.x - p0.x) as f64 / scale;
            let dy = (pos.y - p0.y) as f64 / scale;
            let (sw, sh) = start.size_px(fwf, fhf, img_size);
            let (sx, sy) = (start.x * fwf, start.y * fhf);
            match d {
                Drag::Move => {
                    wm.x = ((sx + dx) / fwf).clamp(0.0, (1.0 - sw / fwf).max(0.0));
                    wm.y = ((sy + dy) / fhf).clamp(0.0, (1.0 - sh / fhf).max(0.0));
                }
                Drag::Corner(left, top) => {
                    let min = 8.0;
                    let mut nw = (if left { sw - dx } else { sw + dx }).max(min);
                    let mut nh = (if top { sh - dy } else { sh + dy }).max(min);
                    if wm.lock_aspect {
                        let aspect = sh / sw;
                        // follow whichever edge moved more
                        if (nw - sw).abs() * aspect >= (nh - sh).abs() {
                            nh = nw * aspect;
                        } else {
                            nw = nh / aspect;
                        }
                    }
                    let nx = if left { sx + sw - nw } else { sx };
                    let ny = if top { sy + sh - nh } else { sy };
                    wm.w = nw / fwf;
                    wm.h = nh / fhf;
                    wm.x = (nx / fwf).max(0.0);
                    wm.y = (ny / fhf).max(0.0);
                }
            }
        }
    }
    if resp.drag_stopped() || !resp.dragged() && !resp.drag_started() {
        rt.drag = None;
    }
    hint(ui, "Drag the image to move it. Drag a yellow corner to resize it.");

    // ---- precise numbers (pixels of this file's picture)
    ui.add_space(4.0);
    let (wpx, hpx) = wm.size_px(fwf, fhf, img_size);
    let (mut x, mut y, mut w, mut h) = ((wm.x * fwf).round(), (wm.y * fhf).round(), wpx.round(), hpx.round());
    egui::Grid::new((id, "wm_nums")).num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
        row_label_tip(ui, "Position", "Left and top edge of the watermark, in pixels of this file's picture (after cropping). Saved as a share of the frame, so other sizes match.");
        ui.horizontal(|ui| {
            ui.label("X");
            if ui.add(egui::DragValue::new(&mut x).range(0.0..=fwf).speed(1.0).suffix(" px")).changed() {
                wm.x = x / fwf;
            }
            ui.label("Y");
            if ui.add(egui::DragValue::new(&mut y).range(0.0..=fhf).speed(1.0).suffix(" px")).changed() {
                wm.y = y / fhf;
            }
        });
        ui.end_row();
        row_label_tip(ui, "Size", "Width and height in pixels. With “Maintain Aspect Ratio” on, changing one changes the other.");
        ui.horizontal(|ui| {
            ui.label("Width");
            let wc = ui.add(egui::DragValue::new(&mut w).range(1.0..=fwf * 2.0).speed(1.0).suffix(" px")).changed();
            ui.label("Height");
            let hc = ui.add(egui::DragValue::new(&mut h).range(1.0..=fhf * 2.0).speed(1.0).suffix(" px")).changed();
            if wc {
                wm.w = w / fwf;
                if !wm.lock_aspect {
                    wm.h = h / fhf;
                }
            } else if hc {
                if wm.lock_aspect && hpx > 0.0 {
                    wm.w = h * wpx / hpx / fwf;
                } else {
                    wm.h = h / fhf;
                }
            }
            let r = ui.checkbox(&mut wm.lock_aspect, "Maintain Aspect Ratio");
            if r.changed() && !wm.lock_aspect {
                wm.h = hpx / fhf; // start from the shape it has now
            }
            hover_tip(r, "Locks the aspect ratio so the image is never stretched. Untick to set width and height freely.");
        });
        ui.end_row();
        row_label_tip(ui, "Snap to", "Move the watermark to a corner or the center, keeping the margin from the edges.");
        ui.horizontal_wrapped(|ui| {
            for s in Snap::ALL {
                if ui.button(s.label()).clicked() {
                    wm.snap(s, fwf, fhf, img_size);
                }
            }
        });
        ui.end_row();
        row_label_tip(ui, "Margin", "Gap the snap buttons keep from the edges, as a share of the picture's shorter side.");
        ui.add(egui::DragValue::new(&mut wm.margin_pct).range(0.0..=25.0).speed(0.1).max_decimals(1).suffix(" %"));
        ui.end_row();
        row_label_tip(ui, "Opacity", "How solid the watermark is: 100 % = fully visible, lower = see-through.");
        ui.add(egui::Slider::new(&mut wm.opacity_pct, 0..=100).suffix(" %"));
        ui.end_row();
    });
    if let Ok((_, warns)) = wm.resolve(fw, fh, img_size) {
        for w in warns {
            ui.colored_label(theme::c().warn, format!("⚠ {w}"));
        }
    }
}

/// Resolve both options for a form's build step (single file); warnings go to the preview.
pub fn resolve_for(pic: &PictureSettings, rt: &PictureRt, w: u32, h: u32) -> Result<(ffenc::cmd::picture::PictureOps, Vec<String>), String> {
    if !pic.any() {
        return Ok(Default::default());
    }
    if pic.watermark.enabled && !pic.watermark.image.trim().is_empty() && !Path::new(pic.watermark.image.trim()).is_file() {
        return Err(format!("Watermark image not found: {}", pic.watermark.image.trim()));
    }
    pic.resolve(w, h, rt.image_size(&pic.watermark))
}

/// Checks before building a multi-file job (image exists).
pub fn check_image(pic: &PictureSettings) -> Result<(), String> {
    let p = pic.watermark.image.trim();
    if pic.watermark.enabled && !p.is_empty() && !Path::new(p).is_file() {
        return Err(format!("Watermark image not found: {p}"));
    }
    Ok(())
}

#[cfg(test)]
mod crop_drag_tests {
    use super::*;
    use egui::{Event, PointerButton, RawInput};

    /// Run one frame of the preview with the given pointer events; the picture is 1000×500 source
    /// pixels drawn at half size at (100, 100).
    fn frame(ctx: &egui::Context, crop: &mut CropSettings, drag: &mut Option<CropDrag>, events: Vec<Event>) {
        let input = RawInput { events, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))), ..Default::default() };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let r = Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(500.0, 250.0));
                crop_preview(ui, egui::Id::new("t"), r, 1000, 500, crop, drag);
            });
        });
    }

    fn drag(crop: &mut CropSettings, from: Pos2, to: Pos2) {
        drag_path(crop, from, &[from + (to - from) * 0.5, to]);
    }

    /// Press at `from`, move through `path` (one frame each), hold still for a few frames, release.
    /// Returns the crop seen after every move frame.
    fn drag_path(crop: &mut CropSettings, from: Pos2, path: &[Pos2]) -> Vec<CropSettings> {
        let ctx = egui::Context::default();
        let mut d: Option<CropDrag> = None;
        let btn = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(&ctx, crop, &mut d, vec![Event::PointerMoved(from)]);
        frame(&ctx, crop, &mut d, vec![btn(from, true)]);
        let mut seen = vec![];
        for p in path {
            frame(&ctx, crop, &mut d, vec![Event::PointerMoved(*p)]);
            seen.push(*crop);
        }
        let last = *path.last().unwrap_or(&from);
        for _ in 0..3 {
            frame(&ctx, crop, &mut d, vec![]);
            seen.push(*crop);
        }
        frame(&ctx, crop, &mut d, vec![btn(last, false)]);
        assert!(d.is_none(), "the drag ends on release");
        seen
    }

    #[test]
    fn dragging_the_top_edge_down_sets_top_in_source_pixels() {
        let mut c = CropSettings { enabled: true, ..Default::default() };
        // the top edge is at y 100; 25 screen px down is 50 source px
        drag(&mut c, egui::pos2(350.0, 100.0), egui::pos2(350.0, 125.0));
        assert_eq!((c.top, c.bottom, c.left, c.right), (50, 0, 0, 0));
    }

    #[test]
    fn dragging_a_corner_moves_two_edges_and_the_edge_stays_put_after() {
        let mut c = CropSettings { enabled: true, top: 100, bottom: 0, left: 0, right: 100 };
        // bottom-left corner of the kept area: x 100, y 350
        drag(&mut c, egui::pos2(100.0, 350.0), egui::pos2(120.0, 330.0));
        assert_eq!((c.left, c.bottom), (40, 40));
        assert_eq!((c.top, c.right), (100, 100));
    }

    #[test]
    fn dragging_past_the_other_edge_is_held_inside_the_picture() {
        let mut c = CropSettings { enabled: true, bottom: 400, ..Default::default() };
        drag(&mut c, egui::pos2(350.0, 100.0), egui::pos2(350.0, 340.0));
        assert_eq!(c.top, 98); // always leaves 2 px of picture
        assert_eq!(c.bottom, 400);
    }

    #[test]
    fn a_drag_is_steady_holding_still_and_going_back_and_forth() {
        let mut c = CropSettings { enabled: true, ..Default::default() };
        let x = 350.0;
        // top edge at y 100: down 25 px, back up to 10 px, down to 25 again, then held
        let seen = drag_path(&mut c, egui::pos2(x, 100.0), &[egui::pos2(x, 110.0), egui::pos2(x, 125.0), egui::pos2(x, 105.0), egui::pos2(x, 125.0)]);
        let tops: Vec<u32> = seen.iter().map(|c| c.top).collect();
        assert_eq!(tops, vec![20, 50, 10, 50, 50, 50, 50], "follows the pointer from where it started, no creep");
    }

    #[test]
    fn the_grabbed_edge_keeps_the_drag_when_the_pointer_crosses_another() {
        // left edge at x 100; drag it right over the middle of the picture, across where the top edge's
        // grip lies: it stays the left edge
        let mut c = CropSettings { enabled: true, ..Default::default() };
        drag_path(&mut c, egui::pos2(100.0, 225.0), &[egui::pos2(200.0, 150.0), egui::pos2(300.0, 101.0)]);
        assert_eq!((c.left, c.top, c.right, c.bottom), (400, 0, 0, 0));
    }

    #[test]
    fn dragged_values_are_even_and_never_negative() {
        assert_eq!(dragged_edge(51.0, 0, 500), 50);
        assert_eq!(dragged_edge(-30.0, 0, 500), 0);
        assert_eq!(dragged_edge(900.0, 100, 500), 398);
    }
}

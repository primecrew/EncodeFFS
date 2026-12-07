//! File › Analyze / check video…: pick a video, read a plain-English summary and details of what is
//! inside (ffprobe only), optionally "Scan to be sure" whether it is interlaced (a short `idet`
//! pass), and optionally run the read-only full-decode integrity check. Nothing is written, renamed
//! or changed. The engines are `ffenc::analyze` and `ffenc::integrity`; this is only the window.

use std::path::{Path, PathBuf};

use eframe::egui::{self, RichText};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use ffenc::analyze::{self, Analysis, ScanResult};
use ffenc::ffmpeg::locate::FfPaths;
use ffenc::ffmpeg::probe::{self, MediaInfo};
use ffenc::integrity::{self as ck, Handle, Kind, Pass, Report, Verdict};

use super::common::{copy_button, hint, section, Bg};
use super::theme;

/// Shown in the window and in the help popup.
pub const MENU_TIP: &str = "Describe a video in plain words (format, video and audio tracks, frame rate, interlaced or progressive, subtitles, chapters), and optionally check it for damage: broken frames, bad timestamps, a file that ends early, a damaged index. Read-only: nothing is written or changed.";
pub const WINDOW_TITLE: &str = "Analyze / check video";
pub const NOT_PLAYER_NOTE: &str = "This checks that the file reads and decodes cleanly. It does not tell you whether a particular player, TV or app will play it.";

#[derive(Default)]
pub struct IntegrityUi {
    last_content_h: f32,
    pub open: bool,
    path: String,
    /// The path that was last sent to ffprobe.
    loaded: Option<PathBuf>,
    probe: Option<Bg<Result<MediaInfo, String>>>,
    info: Option<Result<MediaInfo, String>>,
    run: Option<Handle>,
    report: Option<Report>,
    help_open: bool,
    /// The text box was edited and has not been applied yet.
    dirty: bool,
    /// Guide screenshots: start the check as soon as the file has been read.
    guide_run: bool,
    /// Guide screenshots: the raw messages section open.
    pub guide_raw_open: bool,
    /// Guide screenshots: kept for older screenshot scripts (the details are always shown now).
    pub guide_info_open: bool,
    /// Guide screenshots: run "Scan to be sure" as soon as the file has been read.
    pub guide_scan: bool,
    /// The preset's own input file, offered by a button when the window is empty.
    current_input: Option<PathBuf>,
    scan: Option<(Bg<ScanResult>, Arc<AtomicBool>)>,
    scan_result: Option<ScanResult>,
    scan_cancelling: bool,
}

impl IntegrityUi {
    /// Open the window. When it has no file yet and the selected preset has an input file, use that.
    pub fn open_window(&mut self, ctx: &egui::Context, ff: Option<&FfPaths>, current_input: Option<PathBuf>) {
        self.open = true;
        self.current_input = current_input.filter(|p| p.is_file());
        if self.path.trim().is_empty() {
            if let Some(p) = self.current_input.clone() {
                self.set_file(ctx, ff, p);
            }
        }
    }

    fn cancel_scan(&mut self) {
        if let Some((_, c)) = &self.scan {
            c.store(true, Ordering::Relaxed);
            self.scan_cancelling = true;
        }
    }

    fn start_scan(&mut self, ctx: &egui::Context, ff: Option<&FfPaths>, duration: Option<f64>) {
        let Some(ff) = ff else { return };
        let ffmpeg = analyze::ffmpeg_for(&ff.ffprobe).unwrap_or_else(|| ff.ffmpeg.clone());
        let file = PathBuf::from(self.path.trim());
        let cancel = Arc::new(AtomicBool::new(false));
        let c = cancel.clone();
        self.scan_result = None;
        self.scan_cancelling = false;
        self.scan = Some((Bg::spawn(ctx, move || analyze::run_scan(&ffmpeg, &file, duration, &c)), cancel));
    }

    /// Use this file (Browse…, a drop, or a screenshot setup).
    pub fn set_file(&mut self, ctx: &egui::Context, ff: Option<&FfPaths>, path: PathBuf) {
        self.open = true;
        self.path = path.to_string_lossy().into_owned();
        self.dirty = false;
        self.load(ctx, ff);
    }

    pub fn guide_load(&mut self, ctx: &egui::Context, ff: Option<&FfPaths>, path: PathBuf, run: bool) {
        self.guide_run = run;
        self.set_file(ctx, ff, path);
    }

    fn cancel_run(&mut self) {
        if let Some(h) = self.run.take() {
            h.cancel();
        }
    }

    fn load(&mut self, ctx: &egui::Context, ff: Option<&FfPaths>) {
        self.cancel_run();
        self.cancel_scan();
        self.scan = None;
        self.scan_result = None;
        self.report = None;
        self.info = None;
        self.probe = None;
        let p = PathBuf::from(self.path.trim());
        self.loaded = Some(p.clone());
        if self.path.trim().is_empty() {
            return;
        }
        if !p.is_file() {
            self.info = Some(Err("That file doesn't exist.".into()));
            return;
        }
        match ff {
            Some(ff) => {
                let fp = ff.ffprobe.clone();
                self.probe = Some(Bg::spawn(ctx, move || probe::probe_basic(&fp, &p)));
            }
            None => self.info = Some(Err("FFmpeg was not found. Use Help › Locate FFmpeg folder… first.".into())),
        }
    }

    fn poll(&mut self, ctx: &egui::Context, ff: Option<&FfPaths>) {
        if self.guide_scan && self.probe.is_none() && matches!(self.info, Some(Ok(_))) && self.scan.is_none() && self.scan_result.is_none() {
            self.guide_scan = false;
            let d = match &self.info {
                Some(Ok(i)) => i.any_duration(),
                _ => None,
            };
            self.start_scan(ctx, ff, d);
        }
        if let Some(t) = &self.probe {
            if let Some(r) = t.poll() {
                self.info = Some(r);
                self.probe = None;
                if self.guide_run {
                    self.guide_run = false;
                    self.start(ctx, ff);
                }
            }
        }
        if let Some((t, _)) = &self.scan {
            if let Some(r) = t.poll() {
                self.scan_result = Some(r);
                self.scan = None;
                self.scan_cancelling = false;
            }
        }
        if let Some(h) = &self.run {
            let live = h.snapshot();
            if let Some(r) = live.finished {
                self.report = Some(r);
                self.run = None;
            }
        }
    }

    fn start(&mut self, ctx: &egui::Context, ff: Option<&FfPaths>) {
        let (Some(ff), Some(Ok(info))) = (ff, &self.info) else { return };
        self.report = None;
        let c = ctx.clone();
        self.run = Some(ck::start(ff.ffmpeg.clone(), PathBuf::from(self.path.trim()), info.clone(), move || c.request_repaint()));
    }

    fn browse(&mut self, ctx: &egui::Context, ff: Option<&FfPaths>, start_dir: &str) {
        let mut d = rfd::FileDialog::new().set_title("Choose a video to analyze").add_filter(ffenc::util::VIDEO_FILTER_NAME, ffenc::util::ANY_VIDEO_EXTS).add_filter("All files", &["*"]);
        let cur = PathBuf::from(self.path.trim());
        let dir = cur.parent().filter(|p| p.is_dir()).map(Path::to_path_buf).or_else(|| Some(PathBuf::from(super::common::last_input_dir())).filter(|p| p.is_dir())).or_else(|| Some(PathBuf::from(start_dir)).filter(|p| p.is_dir()));
        if let Some(dir) = dir {
            d = d.set_directory(dir);
        }
        if let Some(f) = d.pick_file() {
            if let Some(parent) = f.parent() {
                super::common::remember_input_dir(&parent.to_string_lossy());
            }
            self.set_file(ctx, ff, f);
        }
    }

    /// The window. Call every frame.
    pub fn show(&mut self, ctx: &egui::Context, ff: Option<&FfPaths>, jobs_running: bool, start_dir: &str) {
        if !self.open {
            return;
        }
        self.poll(ctx, ff);
        let mut open = true;
        // Grows with the result and scrolls only when the screen is too small (any text size).
        let screen = ctx.screen_rect().size();
        let mut win = egui::Window::new(WINDOW_TITLE)
            .id(egui::Id::new("integrity_window"))
            .collapsible(false)
            .resizable(false)
            .default_width(700.0)
            .max_width((screen.x - 24.0).max(300.0))
            .constrain(true)
            .open(&mut open);
        win = if std::env::var("FFENC_SCREENSHOT").is_ok() { win.anchor(egui::Align2::CENTER_TOP, [0.0, 56.0]) } else { win.default_pos([(screen.x * 0.5 - 350.0).max(12.0), 56.0]) };
        win.show(ctx, |ui| {
            let max_h = (screen.y - 110.0).max(160.0);
            let out = egui::ScrollArea::vertical().id_salt("integrity_scroll").auto_shrink([false, true]).max_height(max_h).min_scrolled_height(self.last_content_h.min(max_h)).show(ui, |ui| {
                self.body(ui, ctx, ff, jobs_running, start_dir);
            });
            // The window follows its content one frame late. Ask for another frame while the
            // content height is still changing so the window never stays too short.
            let h = out.content_size.y;
            if (h - self.last_content_h).abs() > 0.5 {
                self.last_content_h = h;
                ctx.request_repaint();
            }
        });
        if !open {
            self.cancel_run();
            self.cancel_scan();
            self.open = false;
        }
        self.help_window(ctx);
        if self.run.is_some() || self.scan.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }

    fn body(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, ff: Option<&FfPaths>, jobs_running: bool, start_dir: &str) {
        let busy = self.run.is_some();
        ui.horizontal(|ui| {
            ui.label("Describes a video in plain words. Check integrity also reads the whole video and reports damage. Nothing is changed and no file is written.");
            if ui.small_button("?").on_hover_text("What this shows and checks, and what it can't").clicked() {
                self.help_open = true;
            }
        });
        if ff.is_none() {
            ui.colored_label(theme::c().err, "FFmpeg was not found, so nothing can be checked. Use Help › Locate FFmpeg folder….");
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label("Video file");
            let w = (ui.available_width() - 110.0).max(160.0);
            let r = ui.add_enabled(!busy, egui::TextEdit::singleline(&mut self.path).desired_width(w).hint_text("Choose or drop a video file here"));
            if r.changed() {
                self.dirty = true;
            }
            if self.dirty && (r.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter))) && !busy {
                self.dirty = false;
                self.load(ctx, ff);
            }
            if ui.add_enabled(!busy, egui::Button::new("Browse…")).clicked() {
                self.browse(ctx, ff, start_dir);
            }
        });
        let offer = self.current_input.clone().filter(|p| self.path.trim().is_empty() && p.is_file());
        if let Some(p) = offer {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if ui.add_enabled(!busy, egui::Button::new(format!("Use the preset's input file ({name})"))).clicked() {
                self.set_file(ctx, ff, p);
            }
        }

        // what is inside: the plain-English summary (ffprobe only, shown straight away)
        match (self.probe.is_some(), self.info.clone()) {
            (true, _) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Reading the file's details…");
                });
            }
            (false, Some(Err(e))) => {
                ui.colored_label(theme::c().err, &e);
            }
            (false, Some(Ok(info))) => {
                let path = PathBuf::from(self.path.trim());
                let report = Analysis::from_info(&info, Some(&path));
                ui.add_space(6.0);
                egui::Frame::group(ui.style()).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(egui::Label::new(RichText::new(&report.summary).strong()).wrap());
                });
            }
            (false, None) => {
                hint(ui, "Pick a video (MP4, MKV or any video FFmpeg can open) to see what is inside it.");
            }
        }

        ui.add_space(6.0);
        if jobs_running {
            ui.colored_label(theme::c().warn, "A job is running. You can still check, but both will be slower.");
        }
        let can_check = ff.is_some() && matches!(self.info, Some(Ok(_))) && !busy;
        ui.horizontal(|ui| {
            if busy {
                if ui.button("Cancel check").on_hover_text("Stop the integrity check. Nothing has been changed.").clicked() {
                    self.cancel_run();
                }
            } else if ui.add_enabled(can_check, egui::Button::new("Check integrity")).on_hover_text("Decode every stream from start to finish and report any damage. Read-only.").clicked() {
                self.start(ctx, ff);
            }
            if ui.button("Close").clicked() {
                self.cancel_run();
                self.cancel_scan();
                self.open = false;
            }
        });

        if let Some(h) = &self.run {
            let live = h.snapshot();
            self.progress(ui, &live);
        }
        if let (Some(r), Some(Ok(info))) = (self.report.clone(), self.info.clone()) {
            self.result(ui, ctx, &r, &info);
        }
        if let Some(Ok(info)) = self.info.clone() {
            self.details(ui, ctx, ff, &info);
        }
        ui.add_space(6.0);
        hint(ui, NOT_PLAYER_NOTE);
    }

    fn progress(&self, ui: &mut egui::Ui, live: &ck::Live) {
        ui.add_space(4.0);
        match live.pass {
            Pass::VideoAudio => {
                let f = live.fraction().unwrap_or(0.0);
                let mut text = format!("{:.0} %", f * 100.0);
                if let Some(r) = live.remaining() {
                    text.push_str(&format!("   ·   {}", ck::fmt_remaining(r)));
                }
                ui.add(egui::ProgressBar::new(f).desired_width(ui.available_width().min(520.0)).text(text));
                let mut st = format!("Checking video and audio… at {}", ck::fmt_clock(live.pos));
                if let Some(t) = live.expected {
                    st.push_str(&format!(" of {}", ck::fmt_clock(t)));
                }
                if let Some(s) = &live.speed {
                    st.push_str(&format!("   ·   speed {s}"));
                }
                ui.label(st);
            }
            Pass::Subtitles => {
                ui.add(egui::ProgressBar::new(1.0).desired_width(ui.available_width().min(520.0)).text("Almost done"));
                ui.label("Checking subtitles… (this reads the file once more)");
            }
        }
        if live.damage_so_far > 0 {
            ui.colored_label(theme::c().warn, format!("{} problem message{} found so far.", live.damage_so_far, if live.damage_so_far == 1 { "" } else { "s" }));
        }
    }

    fn result(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, r: &Report, info: &MediaInfo) {
        let pal = theme::c();
        let col = match r.verdict {
            Verdict::Clean => pal.ok,
            Verdict::Notes => pal.warn,
            Verdict::Problems | Verdict::CouldNotRun => pal.err,
            Verdict::Cancelled => pal.muted,
        };
        section(ui, "Result");
        egui::Frame::group(ui.style()).stroke(egui::Stroke::new(2.0_f32, col)).fill(col.gamma_multiply(0.10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(r.headline()).strong().color(col));
            if let Some(n) = &r.note {
                ui.label(n);
            }
        });
        ui.add_space(4.0);
        if let Some(d) = r.duration {
            if d.short {
                ui.colored_label(pal.err, format!("Length: the file says it is {} long, but only {} could be read. It looks cut off.", ck::fmt_clock(d.expected), ck::fmt_clock(d.decoded)));
            } else {
                hint(ui, format!("Length: the file says {} and {} was decoded.", ck::fmt_clock(d.expected), ck::fmt_clock(d.decoded)));
            }
        }
        for g in &r.groups {
            let damage = g.kind.is_damage() || (g.kind == Kind::Other && g.errors > 0);
            ui.add_space(4.0);
            ui.label(RichText::new(r.group_line(g)).strong().color(if damage { pal.err } else { pal.warn }));
            ui.label(g.kind.explain());
            if !g.streams.is_empty() {
                let names: Vec<String> = g.streams.iter().map(|s| ck::stream_name(info, *s)).collect();
                hint(ui, format!("In: {}", names.join(", ")));
            }
            if let Some(l) = r.spots_line(g) {
                hint(ui, l);
            }
        }
        if r.verdict == Verdict::Clean && info.streams.iter().any(|s| s.codec_type == "subtitle" && !ck::is_text_subtitle(&s.codec_name)) {
            hint(ui, "Picture subtitles (PGS, DVD, DVB) are read, but not decoded.");
        }
        if r.verdict != Verdict::Cancelled && r.verdict != Verdict::CouldNotRun {
            hint(ui, format!("Checked in {}.", fmt_took(r.elapsed)));
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if copy_button(ui, "Copy summary", "Copy this result as plain text").clicked() {
                let name = Path::new(self.path.trim()).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                ctx.copy_text(r.summary_text(&name));
            }
            if !r.raw.is_empty() && copy_button(ui, "Copy FFmpeg's messages", "Copy FFmpeg's raw messages, exactly as it printed them").clicked() {
                ctx.copy_text(r.raw_text());
            }
        });
        if r.raw.is_empty() {
            hint(ui, "FFmpeg printed no messages.");
        } else {
            let mut h = egui::CollapsingHeader::new(format!("Show FFmpeg's raw messages ({})", r.raw.len() + r.raw_dropped)).id_salt("integrity_raw");
            if self.guide_raw_open {
                h = h.open(Some(true));
            }
            h.show(ui, |ui| {
                hint(ui, "Each line starts with about where in the video the check was when it was printed.");
                egui::ScrollArea::both().id_salt("integrity_raw_scroll").max_height(220.0).auto_shrink([false, true]).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(r.raw_text()).monospace().small()).selectable(true));
                });
            });
        }
    }

    /// The shared details view (replaces the old "Show video information" fold-out): container,
    /// video, audio and subtitle tracks, the optional scan, chapters, attachments and data streams.
    fn details(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, ff: Option<&FfPaths>, info: &MediaInfo) {
        let pal = theme::c();
        let path = PathBuf::from(self.path.trim());
        let r = Analysis::from_info(info, Some(&path));
        ui.add_space(10.0);
        ui.separator();
        section(ui, "Details");
        egui::Grid::new("integrity_info_general").num_columns(2).spacing([12.0, 2.0]).show(ui, |ui| {
            for (k, v) in &r.general {
                super::common::row_label(ui, RichText::new(k).weak());
                ui.label(v);
                ui.end_row();
            }
        });
        for n in &r.notes {
            ui.add_space(4.0);
            ui.colored_label(pal.warn, n);
        }
        for b in &r.blocks {
            ui.add_space(8.0);
            ui.label(RichText::new(&b.heading).strong());
            egui::Grid::new(format!("analyze_block_{}", b.heading)).num_columns(2).spacing([12.0, 2.0]).show(ui, |ui| {
                for (k, v) in &b.rows {
                    super::common::row_label(ui, RichText::new(k).weak());
                    ui.add(egui::Label::new(v).wrap());
                    ui.end_row();
                }
            });
        }

        // Scan to be sure (only when there is a video track)
        let mut scan_text: Option<String> = None;
        if let Some(v) = info.video() {
            let claimed = analyze::claimed_scan(v.field_order.as_deref());
            ui.add_space(8.0);
            ui.label(RichText::new("Scan to be sure").strong());
            ui.horizontal(|ui| {
                if self.scan.is_some() {
                    ui.spinner();
                    ui.label(if self.scan_cancelling { "Stopping the scan…" } else { "Scanning some frames…" });
                    if ui.add_enabled(!self.scan_cancelling, egui::Button::new("Cancel scan")).clicked() {
                        self.cancel_scan();
                    }
                } else {
                    let label = if self.scan_result.is_some() { "Scan again" } else { "Scan to be sure" };
                    if ui
                        .add_enabled(ff.is_some(), egui::Button::new(label))
                        .on_hover_text("Decodes about 500 frames from a bit into the video and looks for interlacing. Read-only; can be cancelled.")
                        .clicked()
                    {
                        self.start_scan(ctx, ff, info.any_duration());
                    }
                    hint(ui, "Checks whether the picture is really interlaced or progressive. Files sometimes say this wrongly.");
                }
            });
            if let Some(sc) = &self.scan_result {
                let text = sc.words(claimed);
                let disagrees = text.contains("but the scan found");
                for (i, line) in text.lines().enumerate() {
                    if i == 0 && disagrees {
                        ui.add(egui::Label::new(RichText::new(line).color(pal.warn)).wrap());
                    } else if i == 0 {
                        ui.add(egui::Label::new(RichText::new(line).strong()).wrap());
                    } else {
                        hint(ui, line);
                    }
                }
                scan_text = Some(text);
            } else if claimed == analyze::Claimed::Unknown {
                hint(ui, "The file doesn't say whether it is interlaced or progressive.");
            }
        }

        for sec in &r.lists {
            ui.add_space(8.0);
            ui.label(RichText::new(&sec.title).strong());
            if sec.lines.is_empty() {
                hint(ui, "none");
            } else if sec.fold {
                egui::CollapsingHeader::new(format!("Show all {} entries", sec.lines.len())).id_salt(format!("integrity_info_{}", sec.title)).default_open(false).show(ui, |ui| {
                    for l in &sec.lines {
                        ui.label(l);
                    }
                });
            } else {
                for l in &sec.lines {
                    ui.label(l);
                }
            }
        }
        if let Some(a) = &r.angles {
            ui.add_space(6.0);
            ui.label(a);
        }

        ui.add_space(8.0);
        if copy_button(ui, "Copy report", "Copy the summary, the details and the scan result as plain text").clicked() {
            let mut text = r.text(Some(&path), scan_text.as_deref());
            if let Some(ir) = &self.report {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                text.push('\n');
                text.push_str(&ir.summary_text(&name));
            }
            ctx.copy_text(text);
        }
    }

    fn help_window(&mut self, ctx: &egui::Context) {
        if !self.help_open {
            return;
        }
        let mut open = true;
        let mut close = false;
        egui::Window::new("About Analyze / check video").id(egui::Id::new("integrity_help")).collapsible(false).resizable(true).default_width(560.0).min_width(420.0).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).open(&mut open).show(ctx, |ui| {
            help_body(ui);
            ui.add_space(8.0);
            if ui.button("Close").clicked() {
                close = true;
            }
        });
        if !open || close {
            self.help_open = false;
        }
    }
}

fn fmt_took(secs: f64) -> String {
    let s = secs.round().max(0.0) as u64;
    if s < 60 {
        format!("{s} s")
    } else if s < 3600 {
        format!("{} min {:02} s", s / 60, s % 60)
    } else {
        format!("{} h {:02} min", s / 3600, s / 60 % 60)
    }
}

/// What the check does and does not do, in plain words (same text styles as the rest of the app).
pub fn help_body(ui: &mut egui::Ui) {
    let head = |ui: &mut egui::Ui, s: &str| {
        ui.add_space(4.0);
        ui.label(RichText::new(s).strong());
    };
    head(ui, "What it checks");
    ui.label("FFmpeg reads the whole file and decodes every video and audio stream, as if playing it as fast as it can. Text subtitles are decoded too. Picture subtitles (PGS, DVD, DVB) are only read.");
    ui.label("It then tells you, in plain words: damaged video frames, damaged audio, broken timestamps, a damaged header or index, and a file that ends early (the length it says compared with what could be read).");
    head(ui, "What it can't tell you");
    ui.label(ck_not_player());
    ui.label("It cannot repair anything. A clean result means the data is intact, not that it looks or sounds good.");
    head(ui, "It is read-only");
    ui.label("It never changes, renames or writes next to your file. There is no output file at all: the decoded picture and sound are thrown away.");
    head(ui, "Good to know");
    ui.label("A big file takes a while: about as long as it takes FFmpeg to decode it, usually much faster than playing it. Cancel stops it at once.");
    ui.label("Amber means notes (for example timestamps that jump). Red means damage. If the file has video, \"ends early\" compares the picture with the length the file says it has.");
    head(ui, "The summary and details");
    ui.label("As soon as you pick a file, the summary at the top and the Details section describe it in plain words: the kind of file, how long it is, the video track (codec, size, shape, frame rate, colour, interlaced or progressive), the audio tracks, subtitles and chapters. This only reads the file's details with ffprobe, so it is quick.");
    ui.label("Scan to be sure decodes about 500 frames from a bit into the video to see whether the picture is really interlaced or progressive. Files sometimes say this wrongly, so the scan says when it disagrees. You can cancel it at any time.");
    ui.label("Copy report copies the summary, the details, the scan result and, if you ran it, the integrity check result as plain text.");
}

fn ck_not_player() -> &'static str {
    NOT_PLAYER_NOTE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_in_words() {
        assert_eq!(fmt_took(5.2), "5 s");
        assert_eq!(fmt_took(125.0), "2 min 05 s");
        assert_eq!(fmt_took(3725.0), "1 h 02 min");
    }

    #[test]
    fn help_says_what_it_cannot_do() {
        assert!(NOT_PLAYER_NOTE.contains("does not tell you whether a particular player"));
        assert!(MENU_TIP.contains("Read-only"));
    }

    #[test]
    fn merged_window_title_reads_plainly() {
        assert_eq!(WINDOW_TITLE, "Analyze / check video");
        assert_eq!(ck::info_summary(&ffenc::ffmpeg::probe::parse_probe_json(
            r#"{"streams":[{"index":0,"codec_type":"video","codec_name":"h264","width":2,"height":2},{"index":1,"codec_type":"audio","codec_name":"aac"},{"index":2,"codec_type":"audio","codec_name":"aac"},{"index":3,"codec_type":"subtitle","codec_name":"subrip"},{"index":4,"codec_type":"subtitle","codec_name":"subrip"}],"format":{"duration":"60","format_name":"matroska,webm"}}"#
        ).unwrap()), "Matroska, 1:00, 1 video, 2 audio, 2 subtitle tracks");
    }
}

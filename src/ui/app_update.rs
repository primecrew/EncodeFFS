//! Help › Check for updates… and the “a new Encode FFS is available” bar.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use eframe::egui::{self, RichText};
use ffenc::updater::app::{self, Available, CheckError};
use super::common::{hint, Bg};

type DownloadStage = Option<(u64, Option<u64>)>;

pub struct AppUpdateUi {
    pub open: bool,
    check: Option<Bg<Result<Option<Available>, CheckError>>>,
    pub available: Option<Available>,
    /// Last check message when already up to date or on error.
    message: Option<Result<String, String>>,
    /// Hidden for this session (“Later”).
    dismissed: bool,
    download: Option<Bg<Result<PathBuf, String>>>,
    stage: Arc<Mutex<DownloadStage>>,
    cancel: Arc<AtomicBool>,
    /// After a verified download, the helper was started and the app should quit.
    pub quit: bool,
}

impl Default for AppUpdateUi {
    fn default() -> Self {
        Self {
            open: false,
            check: None,
            available: None,
            message: None,
            dismissed: false,
            download: None,
            stage: Arc::new(Mutex::new(None)),
            cancel: Arc::new(AtomicBool::new(false)),
            quit: false,
        }
    }
}

impl AppUpdateUi {
    pub fn busy(&self) -> bool {
        self.download.is_some()
    }

    pub fn open_and_check(&mut self, ctx: &egui::Context) {
        self.open = true;
        self.dismissed = false;
        if self.download.is_none() {
            self.start_check(ctx);
        }
    }

    pub fn start_check(&mut self, ctx: &egui::Context) {
        self.message = None;
        let current = ffenc::APP_VERSION;
        self.check = Some(Bg::spawn(ctx, move || app::check_latest(current)));
    }

    /// Automatic daily check. Does nothing if a check or download is already running.
    pub fn start_auto(&mut self, ctx: &egui::Context) {
        if self.check.is_some() || self.download.is_some() || self.available.is_some() {
            return;
        }
        self.start_check(ctx);
    }

    pub fn poll(&mut self) {
        if let Some(t) = &self.check {
            if let Some(r) = t.poll() {
                self.check = None;
                match r {
                    Ok(Some(a)) => {
                        self.available = Some(a);
                        self.message = None;
                    }
                    Ok(None) => {
                        self.available = None;
                        self.message = Some(Ok(format!("Encode FFS {} is up to date.", ffenc::APP_VERSION)));
                    }
                    Err(e) => {
                        self.message = Some(Err(e.message().to_string()));
                    }
                }
            }
        }
        if let Some(t) = &self.download {
            if let Some(r) = t.poll() {
                self.download = None;
                match r {
                    Ok(path) => match self.launch(&path) {
                        Ok(()) => {
                            self.message = Some(Ok("The update will start when this window closes.".into()));
                            self.quit = true;
                        }
                        Err(e) => self.message = Some(Err(e)),
                    },
                    Err(e) => self.message = Some(Err(e)),
                }
            }
        }
    }

    fn launch(&self, path: &std::path::Path) -> Result<(), String> {
        if app::is_installed_copy() {
            app::schedule_setup(path, app::is_all_users_install())
        } else {
            app::prepare_portable_swap(path)
        }
    }

    fn begin_download(&mut self, ctx: &egui::Context, queue_busy: bool) {
        if queue_busy {
            self.message = Some(Err("Updating is disabled while jobs are running.".into()));
            return;
        }
        let Some(a) = self.available.clone() else { return };
        let portable = !app::is_installed_copy();
        let (url, name) = if portable { (a.zip_url, a.zip_name) } else { (a.setup_url, a.setup_name) };
        let sums = a.sums_url;
        let dest = app::staging_dir(portable).join(&name);
        self.cancel.store(false, Ordering::Relaxed);
        *self.stage.lock().unwrap() = Some((0, None));
        let stage = self.stage.clone();
        let cancel = self.cancel.clone();
        let c2 = ctx.clone();
        self.message = None;
        self.download = Some(Bg::spawn(ctx, move || {
            let expected = app::expected_hash(&sums, &name)?;
            app::download_and_verify(&url, &dest, &expected, &|done, total| {
                *stage.lock().unwrap() = Some((done, total));
                c2.request_repaint();
            }, &cancel)?;
            Ok(dest)
        }));
    }

    /// The bar under the menu (hidden after Later / Skip, or when nothing is available).
    pub fn banner(&mut self, ui: &mut egui::Ui, skipped: &str, queue_busy: bool, ctx: &egui::Context) -> Option<BannerAction> {
        let Some(a) = self.available.clone() else { return None };
        if self.dismissed || skipped == a.version {
            return None;
        }
        let mut act = None;
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(crate::ui::theme::c().warn, format!("ℹ Encode FFS {} is available (you have {}).", a.version, ffenc::APP_VERSION));
            if ui.add_enabled(!queue_busy && !self.busy(), egui::Button::new(RichText::new("Update now").strong()))
                .on_disabled_hover_text(if queue_busy { "Updating is disabled while jobs are running." } else { "Downloading…" })
                .on_hover_text("Download the update, check it, and install it. Your settings are kept.")
                .clicked()
            {
                self.begin_download(ctx, queue_busy);
            }
            if ui.small_button("Skip this version").on_hover_text("Don't offer this version again. Help › Check for updates… can still install it.").clicked() {
                act = Some(BannerAction::Skip(a.version.clone()));
                self.dismissed = true;
            }
            if ui.small_button("Later").on_hover_text("Hide this until the next time you start the app.").clicked() {
                self.dismissed = true;
            }
            if ui.link("Release notes").on_hover_text(&a.notes_url).clicked() {
                crate::ui::open_path(std::path::Path::new(&a.notes_url));
            }
        });
        if queue_busy {
            hint(ui, "Updating is disabled while jobs are running.");
        }
        self.progress_row(ui);
        act
    }

    fn progress_row(&mut self, ui: &mut egui::Ui) {
        if self.download.is_none() {
            return;
        }
        let st = *self.stage.lock().unwrap();
        if let Some((done, total)) = st {
            let f = total.map(|t| done as f32 / t.max(1) as f32).unwrap_or(0.0);
            let text = format!(
                "Downloading {:.1} / {} MB",
                done as f64 / 1e6,
                total.map(|t| format!("{:.1}", t as f64 / 1e6)).unwrap_or_else(|| "?".into())
            );
            ui.add(egui::ProgressBar::new(f).text(text));
        } else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Preparing the update…");
            });
        }
        if ui.button("Cancel download").clicked() {
            self.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Help › Check for updates… window.
    pub fn window(&mut self, ctx: &egui::Context, queue_busy: bool) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        crate::ui::common::fit(egui::Window::new("Encode FFS updates").open(&mut open).collapsible(false).resizable(true).default_width(520.0), ctx, true).show(ctx, |ui| {
            ui.label(format!("This copy is Encode FFS {}.", ffenc::APP_VERSION));
            if self.check.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Checking…");
                });
            }
            if let Some(a) = &self.available {
                ui.colored_label(crate::ui::theme::c().warn, format!("{} is available.", a.name));
                if ui.link("Open the release notes").clicked() {
                    crate::ui::open_path(std::path::Path::new(&a.notes_url));
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(!queue_busy && !self.busy(), egui::Button::new(RichText::new("Update now").strong())).clicked() {
                        self.begin_download(ctx, queue_busy);
                    }
                    if queue_busy {
                        hint(ui, "Updating is disabled while jobs are running.");
                    }
                });
            }
            match &self.message {
                Some(Ok(m)) => {
                    ui.colored_label(crate::ui::theme::c().ok, m);
                }
                Some(Err(e)) => {
                    ui.colored_label(crate::ui::theme::c().err, e);
                }
                None if self.available.is_none() && self.check.is_none() => {
                    hint(ui, "Press Check to look on GitHub for a newer release.");
                }
                None => {}
            }
            self.progress_row(ui);
            ui.separator();
            if ui.add_enabled(self.check.is_none() && !self.busy(), egui::Button::new("Check")).clicked() {
                self.start_check(ctx);
            }
        });
        self.open = open;
    }
}

pub enum BannerAction {
    Skip(String),
}

/// Inject a sample “update available” for screenshots (no network).
pub fn sample_available(version: &str) -> Available {
    Available {
        version: version.into(),
        tag: format!("v{version}"),
        name: format!("Encode FFS {version}"),
        notes_url: format!("https://github.com/primecrew/EncodeFFS/releases/tag/v{version}"),
        setup_name: app::setup_name(version),
        setup_url: "https://example.com/setup.exe".into(),
        zip_name: app::zip_name(version),
        zip_url: "https://example.com/app.zip".into(),
        sums_name: app::sums_name(version),
        sums_url: "https://example.com/sums.txt".into(),
    }
}

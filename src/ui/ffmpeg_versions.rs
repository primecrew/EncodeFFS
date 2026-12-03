//! Settings / Roll back: the list of kept app-managed FFmpeg builds, and
//! downloading a specific older BtbN build.

use std::path::PathBuf;

use eframe::egui::{self, RichText};

use ffenc::ffmpeg::locate::managed_root;
use ffenc::updater::history::{self, KeptBuild, BTBN_SOURCE_HELP, KEEP_BUILDS};
use ffenc::updater::{self, AvailableBuild};

use super::common::{hint, Bg};

pub struct VersionsUi {
    selected: Option<String>,
    /// Sample rows for user-guide screenshots (no disk).
    pub guide: Option<Vec<KeptBuild>>,
    older: Option<Bg<Result<Vec<AvailableBuild>, String>>>,
    older_result: Option<Result<Vec<AvailableBuild>, String>>,
    older_pick: usize,
}

impl Default for VersionsUi {
    fn default() -> Self {
        Self { selected: None, guide: None, older: None, older_result: None, older_pick: 0 }
    }
}

pub enum Event {
    None,
    /// Switched the current app-managed copy to this kept build.
    Switched { label: String },
    Failed(String),
    /// User asked to download this older BtbN build into the app-managed folder.
    Download(AvailableBuild),
}

fn list() -> Vec<KeptBuild> {
    history::list_kept(&managed_root())
}

fn row_label(b: &KeptBuild) -> String {
    if b.current {
        format!("{} (current)", b.meta.label)
    } else {
        b.meta.label.clone()
    }
}

impl VersionsUi {
    pub fn ensure_older_check(&mut self, ctx: &egui::Context) {
        if self.older.is_some() || self.older_result.is_some() {
            return;
        }
        self.older = Some(Bg::spawn(ctx, updater::list_btbn_history));
    }

    fn poll(&mut self) {
        if let Some(t) = &self.older {
            if let Some(r) = t.poll() {
                self.older_result = Some(r);
                self.older = None;
            }
        }
    }

    fn kept(&self) -> Vec<KeptBuild> {
        self.guide.clone().unwrap_or_else(list)
    }

    /// Settings › App-managed FFmpeg version.
    pub fn settings_section(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, queue_busy: bool, updater_busy: bool) -> Event {
        self.poll();
        if self.guide.is_none() {
            self.ensure_older_check(ctx);
        }
        let mut ev = Event::None;
        common_section(self, ui, queue_busy, updater_busy, true, &mut ev);
        ev
    }

    /// Help › Roll back FFmpeg… dialog body. Returns true when the user closes it.
    pub fn rollback_dialog(&mut self, ui: &mut egui::Ui, queue_busy: bool) -> (Event, bool) {
        let mut ev = Event::None;
        common_section(self, ui, queue_busy, false, false, &mut ev);
        let mut close = false;
        ui.add_space(8.0);
        if ui.button("Close").clicked() {
            close = true;
        }
        (ev, close)
    }
}

fn common_section(v: &mut VersionsUi, ui: &mut egui::Ui, queue_busy: bool, updater_busy: bool, show_download: bool, ev: &mut Event) {
    let kept = v.kept();
    if v.selected.as_ref().is_none_or(|id| !kept.iter().any(|b| &b.meta.id == id)) {
        v.selected = kept.iter().find(|b| !b.current).map(|b| b.meta.id.clone()).or_else(|| kept.first().map(|b| b.meta.id.clone()));
    }
    if kept.is_empty() {
        hint(ui, "No app-managed FFmpeg is installed yet. Use Help › Check for FFmpeg updates… to download one.");
    } else {
        hint(ui, format!("The app keeps the current build and up to {} older ones, then removes the oldest automatically.", KEEP_BUILDS.saturating_sub(1)));
        egui::ComboBox::from_id_salt("ff_kept_builds")
            .selected_text(kept.iter().find(|b| Some(&b.meta.id) == v.selected.as_ref()).map(row_label).unwrap_or_else(|| "Choose a build".into()))
            .width(420.0)
            .show_ui(ui, |ui| {
                for b in &kept {
                    ui.selectable_value(&mut v.selected, Some(b.meta.id.clone()), row_label(b));
                }
            });
        let picked = kept.iter().find(|b| Some(&b.meta.id) == v.selected.as_ref());
        let can_use = picked.is_some_and(|b| !b.current) && !queue_busy && !updater_busy;
        ui.horizontal(|ui| {
            if ui.add_enabled(can_use, egui::Button::new("Use this version")).on_disabled_hover_text(if queue_busy || updater_busy {
                "Can't change it while a job or an FFmpeg update is running."
            } else {
                "This is already the current app-managed build."
            }).clicked() {
                if let Some(b) = picked {
                    match history::switch_to(&managed_root(), &b.meta.id) {
                        Ok(m) => *ev = Event::Switched { label: m.label },
                        Err(e) => *ev = Event::Failed(e),
                    }
                }
            }
            hint(ui, "Roll back uses a build the app already kept. Your own FFmpeg folder is not changed.");
        });
    }
    hint(ui, BTBN_SOURCE_HELP);
    ui.hyperlink_to("BtbN FFmpeg-Builds on GitHub", ffenc::updater::sources::BTBN_RELEASES_URL);
    if !show_download {
        return;
    }
    ui.add_space(6.0);
    ui.label(RichText::new("Download an older build").strong());
    hint(ui, "If no older build is kept on this computer, you can download one that BtbN still publishes (win64 GPL static n… zip). BtbN keeps about the last 14 daily builds, and the last build of each month for two years.");
    if v.older.is_some() {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label("Looking up older BtbN builds…");
        });
    }
    match &v.older_result {
        Some(Ok(builds)) if builds.is_empty() => {
            hint(ui, "No older BtbN builds are listed right now (they may have been removed from GitHub).");
        }
        Some(Ok(builds)) => {
            if v.older_pick >= builds.len() {
                v.older_pick = 0;
            }
            let labels: Vec<String> = builds.iter().map(|b| format!("{} ({})", b.label, b.asset_name)).collect();
            egui::ComboBox::from_id_salt("ff_older_btbn")
                .selected_text(labels.get(v.older_pick).cloned().unwrap_or_default())
                .width(420.0)
                .show_ui(ui, |ui| {
                    for (i, t) in labels.iter().enumerate() {
                        if ui.selectable_label(v.older_pick == i, t).clicked() {
                            v.older_pick = i;
                        }
                    }
                });
            let can = !queue_busy && !updater_busy;
            if ui.add_enabled(can, egui::Button::new("Download & install")).clicked() {
                if let Some(b) = builds.get(v.older_pick) {
                    *ev = Event::Download(b.clone());
                }
            }
        }
        Some(Err(e)) => {
            ui.colored_label(crate::ui::theme::c().err, format!("Couldn't list older builds: {e}"));
            if ui.small_button("Try again").clicked() {
                v.older_result = None;
            }
        }
        None => {}
    }
}

/// Sample rows for Dark guide screenshots.
pub fn sample_kept() -> Vec<KeptBuild> {
    let root = PathBuf::from(r"C:\Users\you\AppData\Local\PrimeCrew Software\Encode FFS\ffmpeg");
    let row = |id: &str, label: &str, current: bool, folder: &str| KeptBuild {
        meta: history::BuildMeta { id: id.into(), label: label.into(), raw: id.into(), asset_name: None },
        dir: root.join(folder),
        current,
    };
    vec![
        row("n9.1-7-gb19b76de55-20261203", "n9.1 built 2026-12-03", true, "bin"),
        row("n9.1-7-gb19b76de55-20261130", "n9.1 built 2026-11-30", false, "versions/n9.1-2026-11-30"),
        row("n9.0.2-39-g7adfbe40dc-20261031", "n9.0.2 built 2026-10-31", false, "versions/n9.0.2-2026-10-31"),
    ]
}

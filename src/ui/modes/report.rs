//! "Video report" preset: shows a detailed, easy-to-read report on one video. Read-only: no jobs.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use eframe::egui::{self, RichText};
use serde::{Deserialize, Serialize};

use super::{restore, Ctx, Mode, Plan};
use crate::ui::common::*;
use crate::ui::intake::DropFile;
use ffenc::analyze::{self, ScanResult};
use ffenc::report::{Tone, VideoReport};
use ffenc::settings::Settings;
use ffenc::util::{is_video_accept, stem};

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
struct State {
    /// The video to report on – per run.
    input: String,
}

pub const RUN_FIELDS: &[&str] = &["input"];

#[derive(Default)]
pub struct ReportMode {
    st: State,
    probe: ProbeSlot,
    /// The file the frame scan belongs to.
    scan_for: String,
    scan: Option<Bg<ScanResult>>,
    scan_result: Option<ScanResult>,
    copied_at: Option<f64>,
    saved_note: Option<(String, bool)>,
}

fn is_video(p: &Path) -> bool {
    is_video_accept(p)
}

impl ReportMode {
    fn start_scan(&mut self, cx: &Ctx) {
        self.scan_result = None;
        self.scan = None;
        self.scan_for = self.st.input.trim().to_string();
        let file = PathBuf::from(&self.scan_for);
        let ffmpeg = cx.ff.and_then(|f| analyze::ffmpeg_for(&f.ffprobe)).or_else(|| cx.ff.map(|f| f.ffmpeg.clone())).or_else(|| cx.ffprobe.and_then(analyze::ffmpeg_for));
        let Some(ffmpeg) = ffmpeg.filter(|f| f.is_file()) else {
            self.scan_result = Some(ScanResult { verdict: analyze::ScanVerdict::Unclear, counts: None, start: 0.0, cancelled: false, error: Some("FFmpeg was not found".into()) });
            return;
        };
        let duration = self.probe.info().and_then(|i| i.any_duration());
        let cancel = Arc::new(AtomicBool::new(false));
        self.scan = Some(Bg::spawn(cx.egui, move || analyze::run_scan(&ffmpeg, &file, duration, &cancel)));
    }

    fn current_report(&self) -> Option<VideoReport> {
        let info = self.probe.info()?;
        Some(VideoReport::build(Path::new(self.st.input.trim()), info, self.scan_result.as_ref(), self.scan.is_some()))
    }

    fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
        egui::Frame::group(ui.style()).inner_margin(10.0).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add(ui);
        });
        ui.add_space(4.0);
    }

    fn grid(ui: &mut egui::Ui, id: &str, rows: &[(String, String)]) {
        egui::Grid::new(id).num_columns(2).spacing([18.0, 4.0]).show(ui, |ui| {
            for (k, v) in rows {
                ui.label(RichText::new(k).color(crate::ui::theme::c().muted));
                ui.add(egui::Label::new(v).wrap());
                ui.end_row();
            }
        });
    }

    fn heading(ui: &mut egui::Ui, text: &str) {
        ui.label(RichText::new(text).strong().size(15.0));
        ui.add_space(2.0);
    }
}

fn badge(ui: &mut egui::Ui, text: &str, tone: Tone) {
    let pal = crate::ui::theme::c();
    let bg = match tone {
        Tone::Good => pal.pill_ok,
        Tone::Note => pal.pill_warn,
        Tone::Info => pal.pill_accent,
    };
    egui::Frame::new().fill(bg).corner_radius(4.0).inner_margin(egui::Margin::symmetric(6, 1)).show(ui, |ui| {
        ui.label(RichText::new(text).color(pal.on_pill).strong());
    });
}

impl Mode for ReportMode {
    fn key(&self) -> &'static str {
        "video_report"
    }
    fn title(&self) -> &'static str {
        "Video report"
    }
    fn description(&self) -> &'static str {
        "Detailed, easy-to-read report on a video: codecs, tracks, colour range, interlacing and field order."
    }
    fn needs_encoders(&self) -> bool {
        false
    }
    fn run_fields(&self) -> &'static [&'static str] {
        RUN_FIELDS
    }
    fn runs_jobs(&self) -> bool {
        false
    }

    fn ui(&mut self, ui: &mut egui::Ui, cx: &Ctx) {
        // probe_basic: the frame scan is run separately so its counts can be shown.
        let changed_probe = self.probe.update(cx.egui, cx.ffprobe, &self.st.input);
        let _ = changed_probe;
        if let Some(t) = &self.scan {
            if let Some(r) = t.poll() {
                self.scan = None;
                self.scan_result = Some(r);
            }
        }
        let probe = &self.probe;
        DropFile::video("input", "Video")
            .hint("The report appears as soon as the file is read. Nothing is changed or written.")
            .start_dir(&cx.settings.input_folder)
            .show(ui, &mut self.st.input, |ui| probe.status_ui(ui, describe_video));

        let input = self.st.input.trim().to_string();
        if input.is_empty() {
            hint(ui, "Drop a video here or use Choose file…. The report appears as soon as the file is read. Nothing is changed or written.");
            if cx.ffprobe.is_none() {
                warn(ui, "FFprobe not found – set the FFmpeg folder first.");
            }
            return;
        }
        if !Path::new(&input).is_file() {
            warn(ui, format!("File not found: {input}"));
            return;
        }
        match &self.probe.result {
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Reading the file…");
                });
                return;
            }
            Some(Err(e)) => {
                ui.colored_label(crate::ui::theme::c().err, format!("Could not read this file: {e}"));
                return;
            }
            Some(Ok(_)) => {}
        }
        // Start the frame scan once per file, as soon as the file has been read.
        if self.scan_for != input {
            self.start_scan(cx);
        }
        let Some(report) = self.current_report() else { return };

        // Actions
        let now = ui.input(|i| i.time);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Copy report").on_hover_text("Copy the report as plain text").clicked() {
                ui.ctx().copy_text(report.text());
                self.copied_at = Some(now);
            }
            if self.copied_at.map(|t| now - t < 2.5).unwrap_or(false) {
                ui.colored_label(crate::ui::theme::c().ok, "Copied");
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
            }
            if ui.button("Save report…").on_hover_text("Save the report as a text file").clicked() {
                let suggested = format!("{}_report.txt", stem(Path::new(&input)));
                let mut d = rfd::FileDialog::new().set_file_name(&suggested).add_filter("Text file", &["txt"]);
                if let Some(dir) = Path::new(&input).parent() {
                    d = d.set_directory(dir);
                }
                if let Some(p) = d.save_file() {
                    match std::fs::write(&p, report.text()) {
                        Ok(()) => self.saved_note = Some((format!("Saved {}", p.file_name().unwrap_or_default().to_string_lossy()), true)),
                        Err(e) => self.saved_note = Some((format!("Could not save the report: {e}"), false)),
                    }
                }
            }
            let scanning = self.scan.is_some();
            if ui.add_enabled(!scanning, egui::Button::new("Re-scan frames")).on_hover_text("Check the frames for interlacing and field order again").clicked() {
                self.start_scan(cx);
            }
            if scanning {
                ui.spinner();
                ui.label("Scanning frames…");
            }
            if let Some((n, ok)) = &self.saved_note {
                let c = if *ok { crate::ui::theme::c().ok } else { crate::ui::theme::c().err };
                ui.colored_label(c, n);
            }
        });
        ui.add_space(6.0);

        Self::card(ui, |ui| {
            Self::heading(ui, "Overview");
            Self::grid(ui, "vr_overview", &report.overview);
        });

        Self::card(ui, |ui| {
            Self::heading(ui, "State & notes");
            for (tone, n) in &report.notes {
                ui.horizontal_top(|ui| {
                    let tag = match tone {
                        Tone::Good => "OK",
                        Tone::Note => "Note",
                        Tone::Info => "Info",
                    };
                    badge(ui, tag, *tone);
                    ui.add(egui::Label::new(n).wrap());
                });
            }
        });

        for (k, s) in report.video.iter().enumerate() {
            Self::card(ui, |ui| {
                Self::heading(ui, &s.heading);
                Self::grid(ui, &format!("vr_video_{k}"), &s.rows);
            });
        }
        if report.video.is_empty() {
            Self::card(ui, |ui| {
                Self::heading(ui, "Video");
                ui.label("No video stream found.");
            });
        }

        Self::card(ui, |ui| {
            Self::heading(ui, &format!("Audio tracks ({})", report.audio_count));
            if report.audio.is_empty() {
                ui.label("None");
            }
            for (k, s) in report.audio.iter().enumerate() {
                if k > 0 {
                    ui.separator();
                }
                ui.label(RichText::new(&s.heading).strong());
                Self::grid(ui, &format!("vr_audio_{k}"), &s.rows);
            }
        });

        Self::card(ui, |ui| {
            Self::heading(ui, &format!("Subtitle tracks ({})", report.subtitle_count));
            if report.subtitles.is_empty() {
                ui.label("None");
            }
            for (k, s) in report.subtitles.iter().enumerate() {
                if k > 0 {
                    ui.separator();
                }
                ui.label(RichText::new(&s.heading).strong());
                Self::grid(ui, &format!("vr_sub_{k}"), &s.rows);
            }
        });

        Self::card(ui, |ui| {
            Self::heading(ui, &format!("Chapters ({})", report.chapters.len()));
            if report.chapters.is_empty() {
                ui.label("None");
            } else {
                for c in &report.chapters {
                    ui.label(RichText::new(c).monospace());
                }
            }
        });

        if !report.other.is_empty() {
            Self::card(ui, |ui| {
                Self::heading(ui, "Other");
                for l in &report.other {
                    ui.label(l);
                }
            });
        }
    }

    fn build(&mut self, _cx: &Ctx) -> Result<Plan, String> {
        Err("Video report only shows information about a video; there is nothing to run.".into())
    }

    fn on_drop(&mut self, paths: &[PathBuf], _cx: &Ctx) {
        if let Some(p) = paths.iter().find(|p| p.is_file() && is_video(p)).or_else(|| paths.iter().find(|p| p.is_file())) {
            self.st.input = s(p);
        }
    }

    fn save(&self) -> serde_json::Value {
        serde_json::to_value(&self.st).unwrap_or_default()
    }

    fn load(&mut self, v: &serde_json::Value, _s: &Settings) {
        self.st = restore(v, State::default());
        self.probe = ProbeSlot::default();
        self.scan = None;
        self.scan_result = None;
        self.scan_for.clear();
        self.saved_note = None;
    }
}

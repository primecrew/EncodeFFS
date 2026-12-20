//! Remux – stream-copy into a chosen container (never overwrite).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui;
use serde::{Deserialize, Serialize};

use super::{restore, Ctx, Mode, Plan};
use crate::ui::intake::{self, FileList};
use crate::ui::common::*;
use ffenc::cmd::remux::{self, Container};
use ffenc::ffmpeg::probe::{self, MediaInfo};
use ffenc::ffmpeg::runner::{JobSpec, PostAction};
use ffenc::settings::Settings;

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
struct State {
    /// The videos, in list order (1.5.7).
    files: Vec<String>,
    /// The folder a blank Output folder means. Older saves (before 1.5.7) had only this
    /// "Source folder"; its videos are moved into `files` on load.
    src_dir: String,
    /// Empty = same as the source folder (script default).
    out_dir: String,
    /// Default is MP4 so older “Remux MKV -> MP4” presets load as Remux with MP4.
    container: Container,
    /// Never remembered: deleting sources must be an explicit choice each session.
    #[serde(skip)]
    delete_sources: bool,
}

#[derive(Default)]
pub struct RemuxMode {
    st: State,
    files: Vec<(PathBuf, bool)>,
    listed_dir: Option<String>,
    /// A folder from an old save that could not be read when it was loaded.
    folder_note: Option<String>,
    list_error: Option<String>,
    probes: HashMap<PathBuf, Result<MediaInfo, String>>,
    scan: Option<Bg<Vec<(PathBuf, Result<MediaInfo, String>)>>>,
}

fn list_videos(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("Cannot read {}: {e}", dir.display()))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_file() && ffenc::util::is_remux_container(p))
        .collect();
    v.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    Ok(v)
}

impl RemuxMode {
    /// Add the videos in the source folder again (the old "Refresh list").
    fn refresh(&mut self) {
        self.listed_dir = Some(self.st.src_dir.clone());
        self.list_error = None;
        match list_videos(Path::new(self.st.src_dir.trim())) {
            Ok(v) => self.add_files(v),
            Err(e) => self.list_error = Some(e),
        }
        self.sync_to_state();
    }
    /// The list on screen follows the saved list of paths.
    fn sync_from_state(&mut self) {
        let want: Vec<PathBuf> = self.st.files.iter().map(|f| PathBuf::from(f.trim())).collect();
        if want.iter().eq(self.files.iter().map(|(p, _)| p)) {
            return;
        }
        let old = std::mem::take(&mut self.files);
        self.files = want.into_iter().map(|p| {
            let on = old.iter().find(|(q, _)| *q == p).map(|(_, on)| *on).unwrap_or(true);
            (p, on)
        }).collect();
    }
    fn sync_to_state(&mut self) {
        self.st.files = self.files.iter().map(|(p, _)| s(p)).collect();
    }
    /// Files added: remember the first one's folder for a blank Output folder.
    fn files_changed(&mut self) {
        self.folder_note = None;
        if self.st.files.is_empty() {
            self.st.src_dir.clear();
        } else if self.st.src_dir.trim().is_empty() {
            if let Some(dir) = Path::new(self.st.files[0].trim()).parent().filter(|d| !d.as_os_str().is_empty()) {
                self.st.src_dir = s(dir);
            }
        }
    }
    fn add_files(&mut self, paths: impl IntoIterator<Item = PathBuf>) {
        for p in paths {
            if remux::is_remux_input(&p) && !self.files.iter().any(|(f, _)| *f == p) {
                self.files.push((p, true));
            }
        }
    }
    fn dest_dir(&self) -> PathBuf {
        if self.st.out_dir.trim().is_empty() {
            let src = self.st.src_dir.trim();
            if !src.is_empty() {
                PathBuf::from(src)
            } else {
                PathBuf::from(output_dir_or_source("", self.st.files.first().map(String::as_str).unwrap_or("")))
            }
        } else {
            PathBuf::from(self.st.out_dir.trim())
        }
    }

    fn dest_of(&self, src: &Path) -> PathBuf {
        self.dest_dir().join(format!("{}.{}", ffenc::util::stem(src), self.st.container.ext()))
    }

    fn poll_probes(&mut self, cx: &Ctx) {
        if let Some(t) = &self.scan {
            if let Some(list) = t.poll() {
                self.scan = None;
                for (p, r) in list {
                    self.probes.insert(p, r);
                }
            }
        }
        self.start_probes(cx);
    }

    fn start_probes(&mut self, cx: &Ctx) {
        if self.scan.is_some() {
            return;
        }
        let Some(fp) = cx.ffprobe.map(|p| p.to_path_buf()) else {
            return;
        };
        let pending: Vec<PathBuf> = self.files.iter().map(|(p, _)| p.clone()).filter(|p| !self.probes.contains_key(p)).collect();
        if pending.is_empty() {
            return;
        }
        self.scan = Some(Bg::spawn(cx.egui, move || pending.into_iter().map(|p| {
            let r = probe::probe(&fp, &p);
            (p, r)
        }).collect()));
    }

    fn warnings_for(&self, path: &Path) -> Vec<String> {
        let Some(Ok(info)) = self.probes.get(path) else {
            return vec![];
        };
        Self::warnings_for_info(path, info, self.st.container)
    }

    fn warnings_for_info(path: &Path, info: &MediaInfo, container: Container) -> Vec<String> {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string());
        remux::copy_warnings_for(info, container).into_iter().map(|w| format!("{name}: {w}")).collect()
    }

    fn will_skip(&self, path: &Path) -> Option<String> {
        let ext = self.st.container.ext();
        if ffenc::util::ext_lower(path) == ext {
            return Some(format!("(already {} – will be skipped)", self.st.container.a_name()));
        }
        if self.dest_of(path).exists() {
            return Some(format!("({} exists – will be skipped)", self.st.container.label()));
        }
        None
    }
}

impl Mode for RemuxMode {
    fn key(&self) -> &'static str {
        "remux"
    }
    fn title(&self) -> &'static str {
        "Remux"
    }
    fn description(&self) -> &'static str {
        "Container copy (-map 0 -c copy). Never overwrites; files already in the chosen container are skipped."
    }
    fn run_fields(&self) -> &'static [&'static str] {
        &["files", "src_dir"]
    }
    fn needs_encoders(&self) -> bool {
        false
    }
    fn ui(&mut self, ui: &mut egui::Ui, cx: &Ctx) {
        self.sync_from_state();
        self.poll_probes(cx);
        let (label, exts) = remux::INPUT_FILTER;
        let list = FileList::new("remuxfiles", "Videos to remux", label, exts, remux::is_remux_input)
            .empty(
                "Drop videos or a folder here, or use Add files…",
                "MP4, MKV, MOV, AVI and other video files, from one folder or several. Untick a video to leave it out.",
            )
            .start_dir(&cx.settings.input_folder);
        let skip_hints: Vec<Option<String>> = self.files.iter().map(|(p, _)| self.will_skip(p)).collect();
        let files = &mut self.files;
        let mut k = 0usize;
        let changed = list.show(ui, &mut self.st.files, |ui, f| {
            let i = files.iter().position(|(p, _)| s(p) == f);
            let _ = k;
            k += 1;
            match i {
                Some(i) => {
                    ui.checkbox(&mut files[i].1, "").on_hover_text("Tick to include this video");
                    intake::file_name(ui, f);
                    if let Some(h) = &skip_hints[i] {
                        hint(ui, h.clone());
                    }
                }
                None => intake::file_name(ui, f),
            }
        });
        if changed {
            self.sync_from_state();
            self.files_changed();
        }
        ui.horizontal(|ui| {
            if ui.add_enabled(PathBuf::from(self.st.src_dir.trim()).is_dir(), egui::Button::new("Add folder's videos again"))
                .on_hover_text("Add the videos in the folder these files came from again (videos added since then are added too)")
                .clicked()
            {
                self.refresh();
            }
            if !self.files.is_empty() {
                if ui.button("All").clicked() {
                    self.files.iter_mut().for_each(|f| f.1 = true);
                }
                if ui.button("None").clicked() {
                    self.files.iter_mut().for_each(|f| f.1 = false);
                }
            }
            ui.label(format!("{} of {} selected", self.files.iter().filter(|f| f.1).count(), self.files.len()));
        });
        if let Some(n) = &self.folder_note {
            warn(ui, n.clone());
        }
        egui::Grid::new("m9").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            folder_row(ui, "remux_out", "Output folder", &mut self.st.out_dir, &cx.settings.output_folder, &cx.settings.recent_folders, "(same as source folder)");
            crate::ui::common::row_label(ui, "Output container");
            ui.horizontal(|ui| {
                for c in Container::ALL {
                    ui.radio_value(&mut self.st.container, c, c.label());
                }
            });
            ui.end_row();
        });
        ui.add_space(6.0);
        ui.checkbox(&mut self.st.delete_sources, egui::RichText::new("Delete successfully remuxed source files").color(crate::ui::theme::c().err));
        if self.st.container == Container::Ts {
            hint(ui, remux::TS_CHAPTERS_NOTE);
        }
        for (p, on) in &self.files {
            if !*on {
                continue;
            }
            if self.will_skip(p).is_some() {
                continue;
            }
            for w in self.warnings_for(p) {
                warn(ui, w);
            }
        }
        if self.scan.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(format!("Checking tracks for {} compatibility…", self.st.container.label()));
            });
        }
        hint(ui, "All tracks are copied as they are. If a job fails, its source file is kept.");
    }
    fn build(&mut self, cx: &Ctx) -> Result<Plan, String> {
        let selected: Vec<PathBuf> = self.files.iter().filter(|f| f.1).map(|f| f.0.clone()).collect();
        if selected.is_empty() {
            return Err("Select at least one video file.".into());
        }
        let dest_dir = self.dest_dir();
        if dest_dir.as_os_str().is_empty() {
            return Err("Choose a source or output folder.".into());
        }
        std::fs::create_dir_all(&dest_dir).map_err(|e| format!("Cannot use output folder: {e}"))?;
        let plan = remux::plan(&selected, &dest_dir, self.st.container, &|p| p.exists(), ffenc::util::unique_id);
        let mut notes: Vec<String> = plan.skipped.iter().map(|(s, why)| format!("Skipping {}: {why}", s.display())).collect();
        if plan.jobs.is_empty() {
            return Err(format!(
                "No files to process. Files already in the chosen container and existing outputs were kept.\n{}",
                notes.join("\n")
            ));
        }
        if self.st.delete_sources {
            notes.push("Source files will be DELETED after each successful remux.".into());
        }
        if self.st.container == Container::Ts {
            notes.push(remux::TS_CHAPTERS_NOTE.into());
        }
        let container = self.st.container;
        let jobs = plan
            .jobs
            .iter()
            .map(|j| {
                let info = self.probes.get(&j.source).and_then(|r| r.as_ref().ok()).cloned().or_else(|| {
                    cx.ffprobe.and_then(|fp| probe::probe(fp, &j.source).ok())
                });
                let warnings = info.map(|i| Self::warnings_for_info(&j.source, &i, container)).unwrap_or_default();
                JobSpec {
                    label: format!("Remux {} -> {}", j.source.file_name().unwrap_or_default().to_string_lossy(), j.dest.file_name().unwrap_or_default().to_string_lossy()),
                    args: remux::args(j),
                    output: Some(j.temp.clone()),
                    log_file: Some(log_path_for(&j.dest)),
                    duration_s: None,
                    side_files: vec![],
                    keep_side_files: false,
                    post: PostAction::Remux { temp: j.temp.clone(), dest: j.dest.clone(), delete_source: self.st.delete_sources.then(|| j.source.clone()) },
                    warnings,
                    cpu_fallback: None,
                    loudnorm_measure: None,
                }
            })
            .collect();
        Ok(Plan { jobs, group: Some(("Remux".into(), true, plan.skipped.len())), notes, cpu_only: false })
    }
    fn wants_folders(&self) -> bool {
        true
    }
    fn on_drop(&mut self, paths: &[PathBuf], _cx: &Ctx) {
        self.sync_from_state();
        let before = self.files.len();
        for d in paths.iter().filter(|p| p.is_dir()) {
            if self.st.src_dir.trim().is_empty() {
                self.st.src_dir = s(d);
            }
            if let Ok(v) = list_videos(d) {
                self.add_files(v);
            }
        }
        self.add_files(paths.iter().filter(|p| p.is_file()).cloned());
        if self.files.len() != before {
            self.sync_to_state();
            self.files_changed();
        }
    }
    fn save(&self) -> serde_json::Value {
        serde_json::to_value(&self.st).unwrap_or_default()
    }
    fn load(&mut self, v: &serde_json::Value, s: &Settings) {
        let _ = s;
        self.st = restore(v, State::default());
        // Older presets have no `container` field; serde default is MP4.
        self.folder_note = None;
        // Before 1.5.7 there was only the Source folder: list its videos.
        if self.st.files.is_empty() && !self.st.src_dir.trim().is_empty() {
            match list_videos(Path::new(self.st.src_dir.trim())) {
                Ok(v) => self.st.files = v.iter().map(|f| f.to_string_lossy().into_owned()).collect(),
                Err(e) => self.folder_note = Some(format!("The folder saved earlier could not be read, so the list starts empty. {e}")),
            }
        }
        self.files.clear();
        self.sync_from_state();
        self.listed_dir = None;
        self.probes.clear();
        self.scan = None;
    }
}

#[cfg(test)]
mod drop_list_tests {
    use super::*;

    #[test]
    fn an_old_source_folder_is_listed_into_the_file_list() {
        let d = std::env::temp_dir().join(format!("ffenc_remux_old_{}", ffenc::util::unique_id()));
        std::fs::create_dir_all(&d).unwrap();
        for n in ["b.mkv", "a.mkv", "script.avs", "notes.txt"] {
            std::fs::write(d.join(n), b"x").unwrap();
        }
        let mut m = RemuxMode::default();
        m.load(&serde_json::json!({"src_dir": d.to_string_lossy()}), &Settings::default());
        let names: Vec<String> = m.st.files.iter().map(|f| Path::new(f).file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, vec!["a.mkv", "b.mkv"]);
        assert_eq!(m.files.len(), 2);
        assert!(m.files.iter().all(|f| f.1));
        assert_eq!(m.dest_dir(), d, "blank output folder = the old source folder");
        // a saved list round trips
        let mut m2 = RemuxMode::default();
        m2.load(&m.save(), &Settings::default());
        assert_eq!(m2.st.files, m.st.files);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn dropped_folders_add_their_videos_and_keep_the_first_folder() {
        let d = std::env::temp_dir().join(format!("ffenc_remux_drop_{}", ffenc::util::unique_id()));
        let other = d.join("other");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(d.join("a.mkv"), b"x").unwrap();
        std::fs::write(other.join("b.avi"), b"x").unwrap();
        let settings = Settings::default();
        let egui_ctx = egui::Context::default();
        let cx = Ctx { settings: &settings, ffprobe: None, egui: &egui_ctx, has_xfade: None, encoders: None, ff: None, managed_encoders: None, switch_to_managed: None, get_managed: None };
        let mut m = RemuxMode::default();
        m.on_drop(&[d.clone()], &cx);
        m.on_drop(&[other.join("b.avi")], &cx);
        m.on_drop(&[d.clone()], &cx);
        assert_eq!(m.st.files.len(), 2);
        assert_eq!(m.dest_dir(), d);
        // unticking survives the list being drawn again
        m.files[0].1 = false;
        m.sync_from_state();
        assert!(!m.files[0].1);
        let _ = std::fs::remove_dir_all(&d);
    }
}

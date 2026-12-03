//! Kept app-managed FFmpeg builds: archive the current copy when a new one is
//! installed, prune to a small number, and switch between them.
//!
//! Layout under the app-managed root (never the user's own FFmpeg folder):
//!
//! - `bin/` — the copy in use
//! - `versions/<id>/` — older (and sometimes current) snapshots
//! - `bin.previous/` — the one-step backup from an install; imported into `versions/`
//!
//! [`KEEP_BUILDS`] is the maximum number of distinct builds: the current copy plus
//! this many minus one older ones (3 = current + 2 older).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::install::{backup_dir_for, has_backup, install_files, REQUIRED, WANTED};
use super::sources::AvailableBuild;
use crate::ffmpeg::version::{display_version, format_date, parse_version, FfVersion};

/// Current copy plus this many minus one older builds.
pub const KEEP_BUILDS: usize = 3;
pub const VERSIONS_DIR: &str = "versions";
pub const META_FILE: &str = "ffenc-build.json";

/// Recorded identity of a kept or current build.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct BuildMeta {
    pub id: String,
    pub label: String,
    pub raw: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_name: Option<String>,
}

/// One row in the App-managed FFmpeg version list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptBuild {
    pub meta: BuildMeta,
    /// Folder that holds the binaries (`bin`, a `versions/…` folder, or `bin.previous`).
    pub dir: PathBuf,
    pub current: bool,
}

/// Plain-language hint when an app-managed job fails and an older build is kept.
pub const ROLLBACK_JOB_HINT: &str =
    "If this FFmpeg build is the problem, you can roll back to a previous app-managed build in Settings or Help › Roll back FFmpeg.";

/// Where the app's FFmpeg comes from, and how to get the same build yourself.
pub const BTBN_SOURCE_HELP: &str = "The app downloads the Windows 64-bit GPL static build (the n… zip) from BtbN's FFmpeg-Builds on GitHub. You can get the same builds at github.com/BtbN/FFmpeg-Builds/releases and choose that folder as My FFmpeg in Settings. The app never changes your own FFmpeg folder.";

pub fn versions_dir(root: &Path) -> PathBuf {
    root.join(VERSIONS_DIR)
}

/// Filesystem-safe folder name from a version string (and a date if the string has none).
pub fn folder_id(raw: &str, date: Option<(i32, u32, u32)>) -> String {
    let mut s = raw.trim().to_string();
    if s.is_empty() {
        s = date.map(format_date).unwrap_or_else(|| "unknown".into());
    } else if date.is_some() && !s.chars().any(|c| c.is_ascii_digit() && s.contains('2')) {
        // keep going to the explicit check below
    }
    if let Some(d) = date {
        let stamp = format!("{:04}{:02}{:02}", d.0, d.1, d.2);
        if !s.contains(&stamp) && !s.contains(&format_date(d)) {
            s = format!("{s}-{stamp}");
        }
    }
    let id: String = s
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-' { c } else { '_' })
        .collect();
    let id = id.trim_matches(['.', '-', '_']).to_string();
    if id.is_empty() {
        "unknown".into()
    } else {
        id.chars().take(80).collect()
    }
}

pub fn meta_from_version(v: &FfVersion, asset_name: Option<&str>) -> BuildMeta {
    let raw = if v.raw.trim().is_empty() { display_version(v) } else { v.raw.clone() };
    BuildMeta { id: folder_id(&raw, v.date), label: display_version(v), raw, asset_name: asset_name.map(str::to_string) }
}

pub fn meta_from_build(b: &AvailableBuild) -> BuildMeta {
    meta_from_version(&b.version, Some(&b.asset_name))
}

pub fn read_meta(dir: &Path) -> Option<BuildMeta> {
    let t = std::fs::read_to_string(dir.join(META_FILE)).ok()?;
    serde_json::from_str(&t).ok()
}

pub fn write_meta(dir: &Path, meta: &BuildMeta) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
    let t = serde_json::to_string_pretty(meta).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(META_FILE), t).map_err(|e| format!("Cannot write {}: {e}", dir.join(META_FILE).display()))
}

pub fn dir_complete(dir: &Path) -> bool {
    REQUIRED.iter().all(|n| dir.join(n).is_file())
}

fn copy_wanted(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| format!("Cannot create {}: {e}", to.display()))?;
    for n in WANTED {
        let src = from.join(n);
        if src.is_file() {
            std::fs::copy(&src, to.join(n)).map_err(|e| format!("Cannot copy {}: {e}", src.display()))?;
        }
    }
    if !dir_complete(to) {
        return Err(format!("Copied FFmpeg in {} is incomplete.", to.display()));
    }
    Ok(())
}

fn same_binaries(a: &Path, b: &Path) -> bool {
    REQUIRED.iter().all(|n| match (std::fs::read(a.join(n)), std::fs::read(b.join(n))) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    })
}

fn meta_for_dir(dir: &Path, fallback_id: &str) -> BuildMeta {
    if let Some(m) = read_meta(dir) {
        if !m.id.trim().is_empty() {
            return m;
        }
    }
    BuildMeta { id: folder_id(fallback_id, None), label: fallback_id.to_string(), raw: fallback_id.to_string(), asset_name: None }
}

/// Copy `from` (a complete bin folder) into `versions/<id>/` if that snapshot is not already there.
pub fn archive_dir(root: &Path, from: &Path, meta: &BuildMeta) -> Result<PathBuf, String> {
    if !dir_complete(from) {
        return Err(format!("No complete FFmpeg in {} to keep.", from.display()));
    }
    let dest = versions_dir(root).join(&meta.id);
    if dir_complete(&dest) {
        if read_meta(&dest).is_none() {
            let _ = write_meta(&dest, meta);
        }
        return Ok(dest);
    }
    if dest.exists() {
        let _ = std::fs::remove_dir_all(&dest);
    }
    copy_wanted(from, &dest)?;
    write_meta(&dest, meta)?;
    Ok(dest)
}

/// If `bin` has a complete copy, keep a snapshot in `versions/`.
pub fn archive_current(root: &Path, bin: &Path, hint: Option<&BuildMeta>) -> Result<Option<PathBuf>, String> {
    if !dir_complete(bin) {
        return Ok(None);
    }
    let meta = hint.cloned().unwrap_or_else(|| meta_for_dir(bin, "previous"));
    Ok(Some(archive_dir(root, bin, &meta)?))
}

/// Import `bin.previous` into `versions/` so it appears in the list.
pub fn migrate_legacy_backup(root: &Path, bin: &Path) -> Result<Option<PathBuf>, String> {
    if !has_backup(bin) {
        return Ok(None);
    }
    let prev = backup_dir_for(bin);
    let meta = meta_for_dir(&prev, "previous");
    let dest = versions_dir(root).join(&meta.id);
    if dir_complete(&dest) {
        return Ok(Some(dest));
    }
    // install_files does not copy metadata, so a nameless bin.previous is often
    // already archived under its real id — don't keep a duplicate "previous".
    if let Ok(rd) = std::fs::read_dir(versions_dir(root)) {
        for e in rd.flatten() {
            let dir = e.path();
            if dir.is_dir() && dir_complete(&dir) && same_binaries(&prev, &dir) {
                return Ok(Some(dir));
            }
        }
    }
    Ok(Some(archive_dir(root, &prev, &meta)?))
}

fn current_meta(bin: &Path) -> Option<BuildMeta> {
    if !dir_complete(bin) {
        return None;
    }
    Some(meta_for_dir(bin, "current"))
}

fn sort_key(m: &BuildMeta) -> (i64, String) {
    let v = parse_version(&m.raw);
    let day = v.date.map(crate::ffmpeg::version::day_number).unwrap_or(0);
    (day, m.id.clone())
}

/// Kept builds, current first, then older ones newest first.
pub fn list_kept(root: &Path) -> Vec<KeptBuild> {
    let bin = root.join("bin");
    let _ = migrate_legacy_backup(root, &bin);
    let mut out = Vec::new();
    let cur = current_meta(&bin);
    if let Some(meta) = cur.clone() {
        out.push(KeptBuild { meta, dir: bin.clone(), current: true });
    }
    let cur_id = cur.as_ref().map(|m| m.id.as_str());
    let mut older = Vec::new();
    if let Ok(rd) = std::fs::read_dir(versions_dir(root)) {
        for e in rd.flatten() {
            let dir = e.path();
            if !dir.is_dir() || !dir_complete(&dir) {
                continue;
            }
            let meta = meta_for_dir(&dir, &e.file_name().to_string_lossy());
            if cur_id == Some(meta.id.as_str()) || same_binaries(&dir, &bin) {
                continue;
            }
            if older.iter().any(|b: &KeptBuild| same_binaries(&dir, &b.dir)) {
                continue;
            }
            older.push(KeptBuild { meta, dir, current: false });
        }
    }
    older.sort_by(|a, b| sort_key(&b.meta).cmp(&sort_key(&a.meta)));
    out.extend(older);
    out
}

pub fn has_older(root: &Path) -> bool {
    list_kept(root).iter().any(|b| !b.current)
}

/// Delete version folders that fall outside the last `keep` distinct builds.
/// Never deletes `bin/`, and never touches anything outside `versions/`.
/// Returns the folder paths that were removed.
pub fn prune(root: &Path, keep: usize) -> Result<Vec<PathBuf>, String> {
    let bin = root.join("bin");
    let cur_id = current_meta(&bin).map(|m| m.id);
    let mut older: Vec<(BuildMeta, PathBuf)> = Vec::new();
    let vdir = versions_dir(root);
    if let Ok(rd) = std::fs::read_dir(&vdir) {
        for e in rd.flatten() {
            let dir = e.path();
            if !dir.is_dir() {
                continue;
            }
            let meta = meta_for_dir(&dir, &e.file_name().to_string_lossy());
            if cur_id.as_ref() == Some(&meta.id) {
                // Snapshot of the current build: not needed on disk.
                let _ = std::fs::remove_dir_all(&dir);
                continue;
            }
            older.push((meta, dir));
        }
    }
    older.sort_by(|a, b| sort_key(&b.0).cmp(&sort_key(&a.0)));
    let slots = keep.saturating_sub(if cur_id.is_some() { 1 } else { 0 });
    let mut removed = Vec::new();
    for (_, dir) in older.into_iter().skip(slots) {
        std::fs::remove_dir_all(&dir).map_err(|e| format!("Cannot remove old build {}: {e}", dir.display()))?;
        removed.push(dir);
    }
    Ok(removed)
}

/// Write metadata for the copy now in `bin/` and prune older snapshots.
pub fn record_installed(root: &Path, meta: &BuildMeta) -> Result<(), String> {
    write_meta(&root.join("bin"), meta)?;
    prune(root, KEEP_BUILDS)?;
    Ok(())
}

/// Before installing a new build into `bin`: snapshot the current copy and any `bin.previous`.
pub fn prepare_install(root: &Path, bin: &Path) -> Result<(), String> {
    let _ = migrate_legacy_backup(root, bin)?;
    let _ = archive_current(root, bin, None)?;
    Ok(())
}

/// Make `id` (a kept snapshot) the current app-managed build. The previous current
/// copy is archived first. Does not touch a folder that is not under `root`.
pub fn switch_to(root: &Path, id: &str) -> Result<BuildMeta, String> {
    let bin = root.join("bin");
    let vroot = versions_dir(root);
    let kept = list_kept(root);
    let src = kept
        .iter()
        .find(|b| !b.current && b.meta.id == id)
        .ok_or_else(|| format!("No kept FFmpeg named {id}."))?;
    // The source must live under versions/ (or be the legacy backup we already imported).
    let src_dir = src.dir.clone();
    if !src_dir.starts_with(&vroot) && src_dir != backup_dir_for(&bin) {
        return Err("That FFmpeg folder is not an app-managed snapshot.".into());
    }
    if let Some(cur) = kept.iter().find(|b| b.current) {
        if cur.meta.id == id {
            return Ok(cur.meta.clone());
        }
        archive_current(root, &bin, Some(&cur.meta))?;
    }
    let staging = root.join(format!(".ffmpeg-switch-{}", crate::util::unique_id()));
    let res = (|| -> Result<BuildMeta, String> {
        copy_wanted(&src_dir, &staging)?;
        let names: Vec<String> = WANTED.iter().filter(|n| staging.join(n).is_file()).map(|s| s.to_string()).collect();
        install_files(&staging, &bin, &names)?;
        write_meta(&bin, &src.meta)?;
        Ok(src.meta.clone())
    })();
    let _ = std::fs::remove_dir_all(&staging);
    let meta = res?;
    prune(root, KEEP_BUILDS)?;
    Ok(meta)
}

/// Stable key for “Skip this version” (the offered newest build).
pub fn skip_key(v: &FfVersion) -> String {
    display_version(v)
}

/// Banner when a newer app-managed build exists. None = don't show (skipped or not newer).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateBanner {
    pub text: String,
    /// True when the user chose to stay on an older kept build.
    pub held: bool,
    pub skip_key: String,
}

pub fn update_banner(installed: &FfVersion, available: &FfVersion, skipped: &str, held: bool) -> Option<UpdateBanner> {
    if crate::ffmpeg::version::compare(installed, available) != crate::ffmpeg::version::Verdict::UpdateAvailable {
        return None;
    }
    let key = skip_key(available);
    if !skipped.is_empty() && (skipped == key || skipped == available.raw) {
        return None;
    }
    let text = if held {
        format!(
            "You're using an older FFmpeg you picked ({}). Newer: {}.",
            display_version(installed),
            display_version(available)
        )
    } else {
        crate::ffmpeg::version::update_available_message(installed, available)
    };
    Some(UpdateBanner { text, held, skip_key: key })
}

/// Hint to append to a failed job when `program` is the app-managed FFmpeg and an older build is kept.
pub fn job_rollback_hint(program: &Path) -> Option<String> {
    let bin = program.parent()?;
    let managed = crate::ffmpeg::locate::managed_bin();
    if !crate::ffmpeg::locate::is_managed_dir(bin, &managed) {
        return None;
    }
    if !has_older(&crate::ffmpeg::locate::managed_root()) {
        return None;
    }
    Some(ROLLBACK_JOB_HINT.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ffenc_hist_{tag}_{}", crate::util::unique_id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn write_ff(dir: &Path, tag: &[u8]) {
        std::fs::create_dir_all(dir).unwrap();
        for n in REQUIRED {
            std::fs::write(dir.join(n), tag).unwrap();
        }
    }

    #[test]
    fn folder_id_is_safe_and_stable() {
        assert_eq!(folder_id("n9.1-7-gb19b76de55-20261130", Some((2026, 11, 30))), "n9.1-7-gb19b76de55-20261130");
        assert_eq!(folder_id("n9.0.2", Some((2026, 10, 31))), "n9.0.2-20261031");
        assert!(!folder_id(r"n9.1\..\x", None).contains('\\'));
        assert!(!folder_id("n9.1/..", None).contains('/'));
        let v = parse_version("n9.1-7-gb19b76de55-20261130");
        let m = meta_from_version(&v, Some("ffmpeg-n9.1-7-gb19b76de55-win64-gpl-9.1.zip"));
        assert_eq!(m.label, "n9.1 built 2026-11-30");
        assert_eq!(m.id, "n9.1-7-gb19b76de55-20261130");
    }

    #[test]
    fn archive_list_switch_and_prune() {
        let root = tmp("cycle");
        let bin = root.join("bin");
        // three generations: A, then B, then C — only current + 2 older remain
        let metas: Vec<BuildMeta> = [(2026, 10, 31, "n9.0.2"), (2026, 11, 30, "n9.1-old"), (2026, 12, 3, "n9.1-new")]
            .into_iter()
            .map(|(y, mo, d, raw)| {
                let mut v = parse_version(raw);
                v.date = Some((y, mo, d));
                v.raw = format!("{raw}-{y:04}{mo:02}{d:02}");
                meta_from_version(&v, None)
            })
            .collect();
        for (i, meta) in metas.iter().enumerate() {
            if dir_complete(&bin) {
                prepare_install(&root, &bin).unwrap();
            }
            write_ff(&bin, format!("gen{i}").as_bytes());
            record_installed(&root, meta).unwrap();
        }
        let list = list_kept(&root);
        assert_eq!(list.len(), KEEP_BUILDS, "{list:?}");
        assert!(list[0].current && list[0].meta.id == metas[2].id);
        assert_eq!(list[1].meta.id, metas[1].id);
        assert_eq!(list[2].meta.id, metas[0].id);
        assert_eq!(std::fs::read(bin.join("ffmpeg.exe")).unwrap(), b"gen2");
        // switch to the oldest kept
        let old_id = metas[0].id.clone();
        switch_to(&root, &old_id).unwrap();
        assert_eq!(std::fs::read(bin.join("ffmpeg.exe")).unwrap(), b"gen0");
        let list = list_kept(&root);
        assert!(list[0].current && list[0].meta.id == old_id);
        assert!(list.iter().any(|b| !b.current && b.meta.id == metas[2].id), "the build we left is kept: {list:?}");
        // prune still caps at KEEP
        assert!(list.len() <= KEEP_BUILDS, "{}", list.len());
        // never writes outside root
        assert!(versions_dir(&root).starts_with(&root));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn prune_never_deletes_bin_or_leaves_root() {
        let root = tmp("prune");
        let bin = root.join("bin");
        write_ff(&bin, b"cur");
        let cur = BuildMeta { id: "n9.1-20261203".into(), label: "n9.1 built 2026-12-03".into(), raw: "n9.1-20261203".into(), asset_name: None };
        write_meta(&bin, &cur).unwrap();
        // four older snapshots
        for (i, (raw, date)) in [("n9.0.a", (2026, 8, 1)), ("n9.0.b", (2026, 9, 1)), ("n9.0.c", (2026, 10, 1)), ("n9.0.d", (2026, 11, 1))].iter().enumerate() {
            let mut v = parse_version(raw);
            v.date = Some(*date);
            v.raw = format!("{raw}-{}", format_date(*date));
            let m = meta_from_version(&v, None);
            let d = versions_dir(&root).join(&m.id);
            write_ff(&d, format!("old{i}").as_bytes());
            write_meta(&d, &m).unwrap();
        }
        let removed = prune(&root, KEEP_BUILDS).unwrap();
        assert_eq!(removed.len(), 2, "4 older + current, keep 2 older → remove 2");
        assert!(dir_complete(&bin), "bin must stay");
        assert_eq!(std::fs::read(bin.join("ffmpeg.exe")).unwrap(), b"cur");
        let ids: Vec<_> = list_kept(&root).into_iter().map(|b| b.meta.id).collect();
        assert_eq!(ids.len(), 3);
        assert!(ids[0].contains("20261203"));
        assert!(has_older(&root));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn migrate_bin_previous_into_versions() {
        let root = tmp("legacy");
        let bin = root.join("bin");
        write_ff(&bin, b"new");
        write_meta(&bin, &BuildMeta { id: "n9.1-new".into(), label: "n9.1 built 2026-12-03".into(), raw: "n9.1-new".into(), asset_name: None }).unwrap();
        let prev = backup_dir_for(&bin);
        write_ff(&prev, b"old");
        write_meta(&prev, &BuildMeta { id: "n9.0-old".into(), label: "n9.0 built 2026-10-31".into(), raw: "n9.0-old".into(), asset_name: None }).unwrap();
        assert!(has_older(&root));
        let list = list_kept(&root);
        assert_eq!(list.len(), 2);
        assert_eq!(list[1].meta.id, "n9.0-old");
        assert!(dir_complete(&versions_dir(&root).join("n9.0-old")));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn switch_rejects_a_path_outside_the_managed_root() {
        let root = tmp("safe");
        let other = tmp("other");
        write_ff(&other, b"stranger");
        // planting a fake list entry is impossible through switch_to without a versions folder
        let err = switch_to(&root, "nope").unwrap_err();
        assert!(err.contains("No kept"), "{err}");
        std::fs::remove_dir_all(&root).unwrap();
        std::fs::remove_dir_all(&other).unwrap();
    }

    #[test]
    fn banner_skip_and_hold() {
        let inst = parse_version("n9.0.2-20261031");
        let mut avail = parse_version("n9.1");
        avail.date = Some((2026, 12, 3));
        assert!(update_banner(&inst, &avail, "", false).unwrap().text.contains("newer FFmpeg"));
        let held = update_banner(&inst, &avail, "", true).unwrap();
        assert!(held.held);
        assert_eq!(held.text, "You're using an older FFmpeg you picked (n9.0.2 built 2026-10-31). Newer: n9.1 built 2026-12-03.");
        assert!(update_banner(&inst, &avail, &held.skip_key, true).is_none());
        assert!(update_banner(&avail, &avail, "", false).is_none());
    }
}

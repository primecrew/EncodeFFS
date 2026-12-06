//! Encode FFS self-updater: GitHub releases for primecrew/EncodeFFS.
//!
//! Checks `releases/latest` (drafts and prereleases are skipped by that endpoint).
//! Downloads and SHA-256-checks the same asset names as the v1.1.0 release:
//! `EncodeFFS-vX.Y.Z-setup.exe`, `EncodeFFS-vX.Y.Z-win64.zip`, `EncodeFFS-vX.Y.Z-SHA256SUMS.txt`.
//! Settings stay in the JSON files; nothing is written to the registry.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use super::install::{download, fetch_text};

pub const GITHUB_LATEST: &str = "https://api.github.com/repos/primecrew/EncodeFFS/releases/latest";
pub const REPO: &str = "primecrew/EncodeFFS";

/// What a successful check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Available {
    /// Tag without a leading 'v', e.g. "1.2.0".
    pub version: String,
    pub tag: String,
    pub name: String,
    pub notes_url: String,
    pub setup_name: String,
    pub setup_url: String,
    pub zip_name: String,
    pub zip_url: String,
    pub sums_name: String,
    pub sums_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckError {
    /// No network, DNS, etc. Safe to ignore on an automatic check.
    Offline(String),
    /// GitHub 403/429 or a remaining=0 rate limit.
    RateLimited(String),
    /// Anything else (unexpected JSON, missing assets).
    Other(String),
}

impl CheckError {
    pub fn message(&self) -> &str {
        match self {
            CheckError::Offline(s) | CheckError::RateLimited(s) | CheckError::Other(s) => s,
        }
    }
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    name: Option<String>,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

/// Compare two version strings (`1.2.0`, `v1.2.0`, `1.1.0-rc.3`). `true` when `latest` is newer.
pub fn is_newer(latest: &str, current: &str) -> bool {
    parse_ver(latest) > parse_ver(current)
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Ver(u32, u32, u32, Pre);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Pre {
    /// A pre-release (rc.3, dev.1, …) sorts before a final release of the same numbers.
    Pre(String),
    Final,
}

fn parse_ver(s: &str) -> Ver {
    let s = s.trim().trim_start_matches('v').trim_start_matches('V');
    let (num, pre) = match s.split_once('-') {
        Some((n, p)) => (n, Pre::Pre(p.to_ascii_lowercase())),
        None => (s, Pre::Final),
    };
    let mut it = num.split('.');
    let a = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
    let b = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
    let c = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
    Ver(a, b, c, pre)
}

pub fn strip_v(tag: &str) -> String {
    tag.trim().trim_start_matches('v').trim_start_matches('V').to_string()
}

/// Asset names used by the v1.1.0 release, for version `1.2.0` → `EncodeFFS-v1.2.0-setup.exe`.
pub fn setup_name(version: &str) -> String {
    format!("EncodeFFS-v{version}-setup.exe")
}
pub fn zip_name(version: &str) -> String {
    format!("EncodeFFS-v{version}-win64.zip")
}
pub fn sums_name(version: &str) -> String {
    format!("EncodeFFS-v{version}-SHA256SUMS.txt")
}

fn find_asset<'a>(assets: &'a [GhAsset], name: &str) -> Option<&'a GhAsset> {
    assets.iter().find(|a| a.name == name)
}

/// Parse a GitHub release JSON object (the body of `releases/latest`).
pub fn parse_latest(json: &str, current: &str) -> Result<Option<Available>, String> {
    let r: GhRelease = serde_json::from_str(json).map_err(|e| format!("Could not read the GitHub release list: {e}"))?;
    if r.draft || r.prerelease {
        return Ok(None);
    }
    let version = strip_v(&r.tag_name);
    if version.is_empty() || !is_newer(&version, current) {
        return Ok(None);
    }
    let setup = setup_name(&version);
    let zip = zip_name(&version);
    let sums = sums_name(&version);
    let sa = find_asset(&r.assets, &setup).ok_or_else(|| format!("The {version} release has no {setup}."))?;
    let za = find_asset(&r.assets, &zip).ok_or_else(|| format!("The {version} release has no {zip}."))?;
    let sua = find_asset(&r.assets, &sums).ok_or_else(|| format!("The {version} release has no {sums}."))?;
    Ok(Some(Available {
        version: version.clone(),
        tag: r.tag_name,
        name: r.name.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| format!("Encode FFS {version}")),
        notes_url: r.html_url,
        setup_name: sa.name.clone(),
        setup_url: sa.browser_download_url.clone(),
        zip_name: za.name.clone(),
        zip_url: za.browser_download_url.clone(),
        sums_name: sua.name.clone(),
        sums_url: sua.browser_download_url.clone(),
    }))
}

fn classify_err(url: &str, err: &str) -> CheckError {
    let e = err.to_ascii_lowercase();
    if e.contains("429") || e.contains("rate limit") || e.contains("403") && e.contains("api.github.com") {
        CheckError::RateLimited(format!("GitHub is limiting requests right now. Try again later. ({err})"))
    } else if e.contains("timed out") || e.contains("timeout") || e.contains("connection") || e.contains("dns") || e.contains("network") || e.contains("offline") || e.contains("failed to lookup") || e.contains("could not connect") {
        CheckError::Offline(format!("Could not reach {url}. Check your internet connection."))
    } else {
        CheckError::Other(err.to_string())
    }
}

/// Talk to GitHub. `current` is `APP_VERSION`. Returns `Ok(None)` when we are up to date.
pub fn check_latest(current: &str) -> Result<Option<Available>, CheckError> {
    match fetch_text(GITHUB_LATEST) {
        Ok(body) => parse_latest(&body, current).map_err(CheckError::Other),
        Err(e) => Err(classify_err(GITHUB_LATEST, &e)),
    }
}

/// Parse a SHA256SUMS file (`<hex>  <filename>` or `<hex> *<filename>`).
pub fn hash_from_sums(text: &str, file_name: &str) -> Result<String, String> {
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (hash, name) = if let Some((h, n)) = line.split_once(" *") {
            (h, n)
        } else if let Some((h, n)) = line.split_once("  ") {
            (h, n)
        } else {
            continue;
        };
        let name = name.trim().trim_start_matches('*').rsplit(['/', '\\']).next().unwrap_or(name).trim();
        if name.eq_ignore_ascii_case(file_name) {
            let h = hash.trim().to_ascii_lowercase();
            if h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit()) {
                return Ok(h);
            }
            return Err(format!("The checksum for {file_name} is not a SHA-256."));
        }
    }
    Err(format!("No SHA-256 for {file_name} in the checksum file."))
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// Staging folder for a download (installed: under the local app data; portable: next to the exe).
pub fn staging_dir(portable: bool) -> PathBuf {
    if portable {
        crate::ffmpeg::locate::exe_dir().join("updates")
    } else {
        crate::ffmpeg::locate::local_app_dir().join("updates")
    }
}

/// Download `url` to `dest`, then check its SHA-256 against `expected` (lower-case hex).
pub fn download_and_verify(url: &str, dest: &Path, expected: &str, progress: &dyn Fn(u64, Option<u64>), cancel: &AtomicBool) -> Result<(), String> {
    if let Some(d) = dest.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("Cannot create {}: {e}", d.display()))?;
    }
    let got = download(url, dest, progress, cancel)?;
    if got != expected.to_ascii_lowercase() {
        let _ = std::fs::remove_file(dest);
        return Err("The downloaded file did not match its SHA-256 checksum, so it was discarded.".into());
    }
    Ok(())
}

/// Fetch the SUMS file and return the expected hash for `file_name`.
pub fn expected_hash(sums_url: &str, file_name: &str) -> Result<String, String> {
    let text = fetch_text(sums_url)?;
    hash_from_sums(&text, file_name)
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    std::ffi::OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// True when this copy was installed by the setup (marker next to the exe).
pub fn is_installed_copy() -> bool {
    crate::settings::has_installed_marker(&crate::ffmpeg::locate::exe_dir())
}

/// True when the current install is "for everyone" (HKLM uninstall key).
#[cfg(windows)]
pub fn is_all_users_install() -> bool {
    let exe = crate::ffmpeg::locate::exe_dir();
    hive_matches(windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE, &exe)
}

#[cfg(windows)]
fn hive_matches(root: windows_sys::Win32::System::Registry::HKEY, exe_dir: &Path) -> bool {
    use windows_sys::Win32::System::Registry::{RegCloseKey, RegOpenKeyExW, RegQueryValueExW, KEY_READ, REG_SZ};
    const KEYS: [&str; 2] = [
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall\EncodeFFS",
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall\FFmpegEncoder",
    ];
    fn norm(p: &Path) -> String {
        p.to_string_lossy().trim_end_matches(['\\', '/']).to_ascii_lowercase()
    }
    let want = norm(exe_dir);
    for key in KEYS {
        let k = wide(key);
        let mut h = std::ptr::null_mut();
        let err = unsafe { RegOpenKeyExW(root, k.as_ptr(), 0, KEY_READ, &mut h) };
        if err != 0 || h.is_null() {
            continue;
        }
        let name = wide("InstallLocation");
        let mut kind = 0u32;
        let mut buf = [0u16; 520];
        let mut len = (buf.len() * 2) as u32;
        let q = unsafe { RegQueryValueExW(h, name.as_ptr(), std::ptr::null_mut(), &mut kind, buf.as_mut_ptr() as *mut u8, &mut len) };
        unsafe { RegCloseKey(h) };
        if q != 0 || kind != REG_SZ {
            continue;
        }
        let n = (len as usize / 2).saturating_sub(1);
        let loc = String::from_utf16_lossy(&buf[..n]);
        if norm(Path::new(loc.trim())) == want {
            return true;
        }
    }
    false
}

#[cfg(not(windows))]
pub fn is_all_users_install() -> bool {
    false
}

/// Write a helper script that waits for `pid` to exit, then runs `action`, and start it.
/// `action` is a tiny PowerShell snippet (paths must already be escaped).
fn spawn_helper(pid: u32, action: &str) -> Result<(), String> {
    let dir = std::env::temp_dir().join("EncodeFFS-update");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot write the update helper: {e}"))?;
    let script = dir.join("apply.ps1");
    let body = format!(
        "while (Get-Process -Id {pid} -ErrorAction SilentlyContinue) {{ Start-Sleep -Seconds 1 }}\r\n{action}\r\n"
    );
    std::fs::write(&script, body).map_err(|e| format!("Cannot write the update helper: {e}"))?;
    #[cfg(windows)]
    {
        let ok = std::process::Command::new("powershell")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&script)
            .spawn()
            .is_ok();
        if !ok {
            return Err("Could not start the update helper.".into());
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = script;
        Err("Updating the app is only available on Windows.".into())
    }
}

fn ps_lit(p: &Path) -> String {
    format!("'{}'", p.display().to_string().replace('\'', "''"))
}

/// After the download is verified: schedule the setup to run once this process has exited.
pub fn schedule_setup(setup: &Path, elevate: bool) -> Result<(), String> {
    let pid = std::process::id();
    let path = ps_lit(setup);
    let verb = if elevate { " -Verb RunAs" } else { "" };
    let action = format!("Start-Process -FilePath {path} -ArgumentList '/S'{verb}");
    spawn_helper(pid, &action)
}

/// After the zip is verified: extract it (now), then schedule a swap + relaunch once we exit.
/// Settings, layout, presets, logs and any FFmpeg folder next to the exe are left alone.
pub fn prepare_portable_swap(zip: &Path) -> Result<(), String> {
    let exe_dir = crate::ffmpeg::locate::exe_dir();
    let staging = staging_dir(true).join("new");
    if staging.exists() {
        std::fs::remove_dir_all(&staging).map_err(|e| format!("Cannot clear the update folder: {e}"))?;
    }
    extract_zip(zip, &staging)?;
    let new_exe = staging.join(crate::EXE_FILE);
    if !new_exe.is_file() {
        return Err(format!("The zip did not contain {}.", crate::EXE_FILE));
    }
    let pid = std::process::id();
    let src = ps_lit(&staging);
    let dst = ps_lit(&exe_dir);
    let relaunch = ps_lit(&exe_dir.join(crate::EXE_FILE));
    // Copy everything from the extracted zip, skipping the user's own data files.
    let skip = format!(
        "@('Encode FFS.settings.json','Encode FFS.presets.json','Encode FFS.layout.json','FFmpegEncoder.settings.json','FFmpegEncoder.presets.json','FFmpegEncoder.layout.json','updates','logs','ffmpeg')"
    );
    let action = format!(
        "$src = {src}; $dst = {dst}; $skip = {skip}; \
         Get-ChildItem -LiteralPath $src | Where-Object {{ $skip -notcontains $_.Name }} | ForEach-Object {{ \
           $t = Join-Path $dst $_.Name; \
           if ($_.PSIsContainer) {{ Copy-Item -LiteralPath $_.FullName -Destination $t -Recurse -Force }} \
           else {{ Copy-Item -LiteralPath $_.FullName -Destination $t -Force }} \
         }}; \
         Start-Process -FilePath {relaunch}"
    );
    spawn_helper(pid, &action)
}

fn extract_zip(zip: &Path, dest: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dest).map_err(|e| format!("Cannot create {}: {e}", dest.display()))?;
    let f = std::fs::File::open(zip).map_err(|e| format!("Cannot read {}: {e}", zip.display()))?;
    let mut archive = zip::ZipArchive::new(f).map_err(|e| format!("The zip could not be opened: {e}"))?;
    for i in 0..archive.len() {
        let mut item = archive.by_index(i).map_err(|e| e.to_string())?;
        if item.is_symlink() {
            return Err("The zip has a shortcut or link.".to_string());
        }
        let name = item.enclosed_name().ok_or_else(|| "The zip has an unsafe path.".to_string())?;
        let out = dest.join(name);
        if item.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        } else {
            if let Some(p) = out.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            let mut w = std::fs::File::create(&out).map_err(|e| e.to_string())?;
            std::io::copy(&mut item, &mut w).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tmp() -> PathBuf {
        let d = std::env::temp_dir().join(format!("app_upd_{}", crate::util::unique_id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn make_zip(path: &Path, files: &[(&str, &[u8])], symlinks: &[(&str, &str)]) {
        let f = std::fs::File::create(path).unwrap();
        let mut z = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default();
        for (n, data) in files {
            z.start_file(*n, opts).unwrap();
            z.write_all(data).unwrap();
        }
        for (n, target) in symlinks {
            z.add_symlink(*n, *target, opts).unwrap();
        }
        z.finish().unwrap();
    }

    #[test]
    fn version_order() {
        assert!(is_newer("1.1.0", "1.0.0"));
        assert!(is_newer("v1.2.0", "1.1.0"));
        assert!(is_newer("1.1.0", "1.1.0-rc.3"));
        assert!(!is_newer("1.1.0-rc.3", "1.1.0"));
        assert!(!is_newer("1.1.0", "1.1.0"));
        assert!(!is_newer("1.0.9", "1.1.0"));
        assert!(is_newer("1.1.0-rc.3", "1.1.0-rc.2"));
        assert_eq!(strip_v("v1.1.0"), "1.1.0");
    }

    #[test]
    fn asset_names_match_the_1_1_0_release() {
        assert_eq!(setup_name("1.1.0"), "EncodeFFS-v1.1.0-setup.exe");
        assert_eq!(zip_name("1.1.0"), "EncodeFFS-v1.1.0-win64.zip");
        assert_eq!(sums_name("1.1.0"), "EncodeFFS-v1.1.0-SHA256SUMS.txt");
    }

    #[test]
    fn sums_parser() {
        let t = "\
ff03f3f410bade3bbf65efeb5bdb2929b2a28a687191376bfb0cb664b1586948  EncodeFFS-v1.1.0-win64.zip\n\
fbf3a7e5203c63efa13e1152128e7933332d2287dd5cfe512f1b8fdc2e127439  EncodeFFS-v1.1.0-setup.exe\n";
        assert_eq!(hash_from_sums(t, "EncodeFFS-v1.1.0-setup.exe").unwrap(), "fbf3a7e5203c63efa13e1152128e7933332d2287dd5cfe512f1b8fdc2e127439");
        assert!(hash_from_sums(t, "missing.bin").is_err());
    }

    #[test]
    fn parse_latest_skips_current_and_drafts_and_reads_assets() {
        let json = r#"{
            "tag_name": "v1.2.0",
            "name": "Encode FFS 1.2.0",
            "html_url": "https://github.com/primecrew/EncodeFFS/releases/tag/v1.2.0",
            "draft": false,
            "prerelease": false,
            "assets": [
                {"name": "EncodeFFS-v1.2.0-setup.exe", "browser_download_url": "https://example.com/setup.exe"},
                {"name": "EncodeFFS-v1.2.0-win64.zip", "browser_download_url": "https://example.com/app.zip"},
                {"name": "EncodeFFS-v1.2.0-SHA256SUMS.txt", "browser_download_url": "https://example.com/sums.txt"}
            ]
        }"#;
        let a = parse_latest(json, "1.1.0").unwrap().expect("newer");
        assert_eq!(a.version, "1.2.0");
        assert_eq!(a.notes_url, "https://github.com/primecrew/EncodeFFS/releases/tag/v1.2.0");
        assert_eq!(a.setup_url, "https://example.com/setup.exe");
        assert!(parse_latest(json, "1.2.0").unwrap().is_none(), "same version");
        assert!(parse_latest(json, "1.3.0").unwrap().is_none(), "already newer");
        let draft = json.replace(r#""draft": false"#, r#""draft": true"#);
        assert!(parse_latest(&draft, "1.1.0").unwrap().is_none());
        let pre = json.replace(r#""prerelease": false"#, r#""prerelease": true"#);
        assert!(parse_latest(&pre, "1.1.0").unwrap().is_none());
    }

    #[test]
    fn extract_zip_writes_files_and_folders() {
        let d = tmp();
        let zip_path = d.join("app.zip");
        make_zip(
            &zip_path,
            &[
                ("Encode FFS.exe", b"new-exe"),
                ("docs/readme.txt", b"hello"),
            ],
            &[],
        );
        let dest = d.join("out");
        extract_zip(&zip_path, &dest).unwrap();
        assert_eq!(std::fs::read(dest.join("Encode FFS.exe")).unwrap(), b"new-exe");
        assert_eq!(std::fs::read(dest.join("docs/readme.txt")).unwrap(), b"hello");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn extract_zip_rejects_path_traversal() {
        let d = tmp();
        let zip_path = d.join("bad.zip");
        make_zip(&zip_path, &[("../../evil.txt", b"nope"), ("ok.txt", b"ok")], &[]);
        let dest = d.join("out");
        let err = extract_zip(&zip_path, &dest).unwrap_err();
        assert!(err.contains("unsafe path"), "{err}");
        assert!(!d.join("evil.txt").exists());
        assert!(!d.parent().unwrap().join("evil.txt").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn extract_zip_rejects_symlinks() {
        let d = tmp();
        let zip_path = d.join("link.zip");
        make_zip(&zip_path, &[("ok.txt", b"ok")], &[("Encode FFS.exe", "/tmp/evil")]);
        let dest = d.join("out");
        let err = extract_zip(&zip_path, &dest).unwrap_err();
        assert!(err.contains("shortcut or link"), "{err}");
        let exe = dest.join("Encode FFS.exe");
        assert!(!exe.exists() || !exe.is_symlink());
        std::fs::remove_dir_all(&d).unwrap();
    }
}

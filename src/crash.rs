//! Local crash log + a plain message box. Nothing is sent anywhere.

use std::io::Write;
use std::path::{Path, PathBuf};

/// Install the panic hook as early as possible in `main`. With `panic = "abort"`
/// the hook still runs, then the process exits.
pub fn install_hook() {
    std::panic::set_hook(Box::new(|info| {
        let path = write_log(info);
        show_message(path.as_deref());
    }));
}

/// Folder for crash logs: `logs` next to a portable exe, or
/// `%APPDATA%\PrimeCrew Software\Encode FFS\logs` when installed (the same
/// folder Help › Open logs folder opens).
pub fn crash_log_dir() -> PathBuf {
    crate::settings::logs_dir()
}

fn write_log(info: &std::panic::PanicHookInfo<'_>) -> Option<PathBuf> {
    let dir = crash_log_dir();
    let _ = std::fs::create_dir_all(&dir);
    let stamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S");
    let path = dir.join(format!("crash-{stamp}.log"));
    let loc = info.location().map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column())).unwrap_or_else(|| "(unknown location)".into());
    let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = info.payload().downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic".into()
    };
    let bt = std::backtrace::Backtrace::force_capture();
    let os = os_line();
    let body = format!(
        "Encode FFS crash log\n\
         App: {} {}\n\
         Time: {}\n\
         OS: {os}\n\
         Location: {loc}\n\
         Message: {msg}\n\n\
         Backtrace:\n{bt}\n\n\
         Nothing in this file was sent anywhere.\n",
        crate::APP_NAME,
        crate::APP_VERSION,
        chrono::Local::now().to_rfc3339()
    );
    match std::fs::File::create(&path) {
        Ok(mut f) => {
            if f.write_all(body.as_bytes()).is_ok() {
                Some(path)
            } else {
                None
            }
        }
        Err(_) => None,
    }
}

fn os_line() -> String {
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    #[cfg(windows)]
    {
        let family = std::env::var("OS").unwrap_or_default();
        let ver = std::env::var("PROCESSOR_ARCHITECTURE").unwrap_or_default();
        return format!("{os}/{arch} {family} {ver}").trim().to_string();
    }
    #[cfg(not(windows))]
    {
        format!("{os}/{arch}")
    }
}

fn show_message(log: Option<&Path>) {
    let title = crate::APP_NAME;
    let text = match log {
        Some(p) => format!(
            "{title} hit an error and has to close.\n\nA crash log was saved to:\n{}\n\nNothing was sent anywhere.\nYou can send that file if you want help finding the problem.",
            p.display()
        ),
        None => format!(
            "{title} hit an error and has to close.\n\nA crash log could not be written. Nothing was sent anywhere."
        ),
    };
    #[cfg(windows)]
    {
        message_box(&text, title);
    }
    #[cfg(not(windows))]
    {
        eprintln!("{text}");
    }
}

#[cfg(windows)]
fn message_box(text: &str, title: &str) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MB_TOPMOST};
    fn wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }
    let t = wide(text);
    let c = wide(title);
    unsafe {
        MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), MB_OK | MB_ICONERROR | MB_SETFOREGROUND | MB_TOPMOST);
    }
}

/// For the screenshot harness / a manual check: write a sample log and show the message box.
pub fn show_sample(reason: &str) -> PathBuf {
    let dir = crash_log_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("crash-sample.log");
    let body = format!(
        "Encode FFS crash log (sample)\nApp: {} {}\nMessage: {reason}\n\nNothing in this file was sent anywhere.\n",
        crate::APP_NAME,
        crate::APP_VERSION
    );
    let _ = std::fs::write(&path, body);
    show_message(Some(&path));
    path
}

#[cfg(test)]
mod tests {
    #[test]
    fn crash_log_dir_is_the_logs_folder() {
        assert_eq!(super::crash_log_dir(), crate::settings::logs_dir());
    }
}

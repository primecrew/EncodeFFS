//! Short `idet` sample scan used when ffprobe does not already report interlaced video.

use std::path::{Path, PathBuf};

/// Frames to feed `idet` (a few hundred is enough and stays cheap).
pub const IDET_FRAMES: u32 = 400;

/// Parsed Single / Multi frame detection counts from `idet`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct IdetCounts {
    pub tff: u32,
    pub bff: u32,
    pub progressive: u32,
    pub undetermined: u32,
}

impl IdetCounts {
    /// Interlaced when field counts beat progressive and are not just a handful of frames.
    pub fn is_interlaced(self) -> bool {
        let inter = self.tff.saturating_add(self.bff);
        inter >= 10 && inter > self.progressive
    }
}

/// ffmpeg next to ffprobe (`ffmpeg.exe` when ffprobe is an .exe, else `ffmpeg`).
pub fn ffmpeg_sibling(ffprobe: &Path) -> Option<PathBuf> {
    let dir = ffprobe.parent()?;
    let name = ffprobe.file_name()?.to_string_lossy();
    let exe = if name.ends_with(".exe") || name.ends_with(".EXE") {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    let p = dir.join(exe);
    p.is_file().then_some(p)
}

pub fn idet_args(file: &Path, frames: u32) -> Vec<String> {
    vec![
        "-hide_banner".into(),
        "-an".into(),
        "-sn".into(),
        "-dn".into(),
        "-i".into(),
        file.to_string_lossy().into_owned(),
        "-filter:v".into(),
        "idet".into(),
        "-frames:v".into(),
        frames.to_string(),
        "-f".into(),
        "null".into(),
        "-".into(),
    ]
}

/// Prefer the Multi frame detection line; fall back to Single frame detection.
pub fn parse_idet(stderr: &str) -> Option<IdetCounts> {
    let mut single = None;
    let mut multi = None;
    for line in stderr.lines() {
        let lower = line.to_ascii_lowercase();
        if !lower.contains("tff:") || !lower.contains("bff:") {
            continue;
        }
        if let Some(c) = parse_idet_line(line) {
            if lower.contains("multi frame") {
                multi = Some(c);
            } else if lower.contains("single frame") {
                single = Some(c);
            }
        }
    }
    multi.or(single)
}

fn parse_idet_line(line: &str) -> Option<IdetCounts> {
    Some(IdetCounts {
        tff: field_after(line, "TFF:")?,
        bff: field_after(line, "BFF:")?,
        progressive: field_after(line, "Progressive:")?,
        undetermined: field_after(line, "Undetermined:")?,
    })
}

fn field_after(line: &str, label: &str) -> Option<u32> {
    let i = line.find(label).or_else(|| {
        let l = line.to_ascii_lowercase();
        let lab = label.to_ascii_lowercase();
        l.find(&lab).map(|j| j)
    })?;
    let rest = &line[i + label.len()..];
    rest.split_whitespace().next()?.parse().ok()
}

/// Run a short `idet` scan. Returns None if ffmpeg is missing or the scan fails.
pub fn scan_interlace(ffmpeg: &Path, file: &Path) -> Option<IdetCounts> {
    let out = super::hidden_command(ffmpeg)
        .args(idet_args(file, IDET_FRAMES))
        .stdin(std::process::Stdio::null())
        .output()
        .ok()?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    parse_idet(&stderr)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
[Parsed_idet_0 @ 0x7] Repeated Fields: Neither:   199 Top:     0 Bottom:     0
[Parsed_idet_0 @ 0x7] Single frame detection: TFF:   100 BFF:    80 Progressive:    10 Undetermined:    10
[Parsed_idet_0 @ 0x7] Multi frame detection: TFF:   180 BFF:     0 Progressive:    20 Undetermined:     0
"#;

    #[test]
    fn prefers_multi_frame() {
        let c = parse_idet(SAMPLE).unwrap();
        assert_eq!(c, IdetCounts { tff: 180, bff: 0, progressive: 20, undetermined: 0 });
        assert!(c.is_interlaced());
    }

    #[test]
    fn progressive_not_flagged() {
        let s = "Multi frame detection: TFF:     2 BFF:     1 Progressive:   390 Undetermined:     7";
        let c = parse_idet(s).unwrap();
        assert!(!c.is_interlaced());
    }

    #[test]
    fn undetermined_not_flagged() {
        let s = "Multi frame detection: TFF:     4 BFF:     3 Progressive:     5 Undetermined:   388";
        let c = parse_idet(s).unwrap();
        assert!(!c.is_interlaced(), "{c:?}");
    }

    #[test]
    fn single_frame_fallback() {
        let s = "Single frame detection: TFF:   200 BFF:    50 Progressive:    10 Undetermined:     0";
        let c = parse_idet(s).unwrap();
        assert!(c.is_interlaced());
        assert_eq!(c.tff, 200);
    }
}

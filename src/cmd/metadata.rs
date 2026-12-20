//! "Edit metadata (no re-encode)": strip, edit or add container metadata with a stream copy.
//!
//! What real FFmpeg does (checked on MKV and MP4):
//! * "-map_metadata -1" removes the container tags AND every track's tags, languages included.
//!   "-map_metadata:g -1" removes only the container tags and keeps track languages and titles.
//! * "-metadata:s title=" clears every track's title and keeps the languages.
//! * "-metadata key=" removes that one container tag; other tags stay as they are.
//! * MP4 / MOV only keep their own known tags (title, artist, date, comment, genre, description,
//!   synopsis …). Any other tag is written, and kept on a copy, only with
//!   "-movflags use_metadata_tags".
//! * MOV and M4V cannot copy the chapter text track that MP4-family files with chapters carry
//!   ("Tag text incompatible"), so for those outputs the data streams are left out of the copy;
//!   the chapters themselves are still copied with -map_chapters.

use std::collections::BTreeMap;
use std::path::PathBuf;

use super::common::faststart_args;
use super::{p, ArgVec, BuiltCommand};

/// The six common fields, in the order the form shows them: (ffprobe / ffmpeg key, label).
pub const COMMON: [(&str, &str); 6] = [
    ("title", "Title"),
    ("description", "Description"),
    ("comment", "Comment"),
    ("date", "Year / Date"),
    ("artist", "Artist / Author"),
    ("genre", "Genre"),
];

/// Container tags written by the muxer itself (file type labels, "Lavf…"). They come back on
/// every copy, so they are not counted as the file's own metadata and are not offered for editing.
pub const TECHNICAL: &[&str] = &["major_brand", "minor_version", "compatible_brands", "encoder"];

/// Tags the MP4 / MOV muxer writes without "use_metadata_tags".
const MP4_KNOWN: &[&str] = &[
    "title", "author", "artist", "album_artist", "album", "grouping", "composer", "lyricist", "comment", "genre", "copyright", "description",
    "synopsis", "show", "episode_id", "network", "lyrics", "date", "creation_time", "location", "sort_name", "sort_artist", "sort_album",
    "sort_album_artist", "sort_composer", "media_type", "hd_video", "gapless_playback", "compilation", "account_id", "account_type",
    "episode_sort", "season_number",
];

pub fn is_technical(key: &str) -> bool {
    TECHNICAL.iter().any(|t| t.eq_ignore_ascii_case(key))
}

/// The file's own container tags (technical muxer tags left out), in key order.
pub fn user_tags(tags: &BTreeMap<String, String>) -> Vec<(String, String)> {
    tags.iter().filter(|(k, v)| !is_technical(k) && !v.is_empty()).map(|(k, v)| (k.clone(), v.clone())).collect()
}

/// True for MP4-family outputs (mp4, m4v, mov …).
pub fn is_mp4_family(ext: &str) -> bool {
    matches!(ext.to_ascii_lowercase().as_str(), "mp4" | "m4v" | "mov" | "m4a" | "m4b" | "3gp" | "3g2" | "f4v")
}

fn is_quicktime_like(ext: &str) -> bool {
    matches!(ext.to_ascii_lowercase().as_str(), "mov" | "m4v")
}

/// The key "Year / Date" uses for this file: "year" when the file has a YEAR tag and no DATE tag
/// (Matroska can hold either), otherwise "date".
pub fn date_key(tags: &BTreeMap<String, String>) -> &'static str {
    let has = |k: &str| tags.iter().any(|(t, v)| t.eq_ignore_ascii_case(k) && !v.is_empty());
    if has("year") && !has("date") {
        "year"
    } else {
        "date"
    }
}

/// The common field a tag belongs to, if any ("TITLE" -> "title", "YEAR" -> "date").
pub fn common_field(key: &str) -> Option<&'static str> {
    let k = key.to_ascii_lowercase();
    if k == "year" {
        return Some("date");
    }
    COMMON.iter().map(|(c, _)| *c).find(|c| *c == k)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MetadataMode {
    /// Remove every container tag.
    #[default]
    Strip,
    /// Change the tags listed in `set` / `remove`.
    Edit,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MetadataParams {
    pub input: PathBuf,
    pub output: PathBuf,
    pub mode: MetadataMode,
    /// Strip: also clear every track's title (languages stay).
    pub clear_track_titles: bool,
    /// Leave the chapters out of the new file.
    pub remove_chapters: bool,
    /// Edit: start from no container tags, so only the tags in `set` are written.
    pub clear_others: bool,
    /// Edit: tags to write (key, value). Keys keep the file's own spelling when it had the tag.
    pub set: Vec<(String, String)>,
    /// Edit: tags to remove.
    pub remove: Vec<String>,
    /// Edit: the file's current container tags, to know which custom MP4 tags must be kept.
    pub source_tags: BTreeMap<String, String>,
}

fn ext_of(path: &std::path::Path) -> String {
    crate::util::ext_lower(path)
}

/// Whether an MP4-family output needs "use_metadata_tags" to keep or write a custom tag.
fn needs_use_metadata_tags(pr: &MetadataParams, ext: &str) -> bool {
    if !is_mp4_family(ext) || pr.mode == MetadataMode::Strip {
        return false;
    }
    let custom = |k: &str| !MP4_KNOWN.iter().any(|m| m.eq_ignore_ascii_case(k)) && !is_technical(k);
    if pr.set.iter().any(|(k, v)| custom(k) && !v.is_empty()) {
        return true;
    }
    if !pr.clear_others {
        // keep custom tags the file already has, unless they are removed
        return pr.source_tags.iter().any(|(k, v)| {
            custom(k)
                && !v.is_empty()
                && !pr.remove.iter().any(|r| r.eq_ignore_ascii_case(k))
                && !pr.set.iter().any(|(s, val)| s.eq_ignore_ascii_case(k) && val.is_empty())
        });
    }
    false
}

pub fn build(pr: &MetadataParams) -> Result<BuiltCommand, String> {
    let ext = ext_of(&pr.output);
    let mut a: Vec<String> = vec!["-y".into(), "-i".into(), p(&pr.input), "-map".into(), "0".into()];
    if is_quicktime_like(&ext) {
        a.push_all(["-map", "-0:d"]);
    }
    a.push_all(["-map_chapters", if pr.remove_chapters { "-1" } else { "0" }, "-c", "copy"]);
    match pr.mode {
        MetadataMode::Strip => {
            a.push_all(["-map_metadata:g", "-1"]);
            if pr.clear_track_titles {
                a.push_all(["-metadata:s", "title="]);
            }
        }
        MetadataMode::Edit => {
            if pr.clear_others {
                a.push_all(["-map_metadata:g", "-1"]);
            }
            for k in &pr.remove {
                let k = k.trim();
                if k.is_empty() || pr.set.iter().any(|(s, _)| s.eq_ignore_ascii_case(k)) {
                    continue;
                }
                a.push_all(["-metadata".to_string(), format!("{k}=")]);
            }
            for (k, v) in &pr.set {
                let k = k.trim();
                if k.is_empty() {
                    return Err("A tag needs a name.".into());
                }
                if k.contains('=') {
                    return Err(format!("A tag name can't contain “=”: {k}"));
                }
                a.push_all(["-metadata".to_string(), format!("{k}={v}")]);
            }
        }
    }
    if is_mp4_family(&ext) {
        let mut flags = faststart_args();
        if needs_use_metadata_tags(pr, &ext) {
            flags[1].push_str("+use_metadata_tags");
        }
        a.extend(flags);
    }
    a.push(p(&pr.output));
    Ok(BuiltCommand { args: a, ..Default::default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_removes_container_tags_only_and_keeps_chapters() {
        let b = build(&MetadataParams { input: "/v/a.mkv".into(), output: "/v/a_meta.mkv".into(), ..Default::default() }).unwrap();
        assert_eq!(b.args.join(" "), "-y -i /v/a.mkv -map 0 -map_chapters 0 -c copy -map_metadata:g -1 /v/a_meta.mkv");
        let b = build(&MetadataParams {
            input: "/v/a.mp4".into(),
            output: "/v/a_meta.mp4".into(),
            clear_track_titles: true,
            remove_chapters: true,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            b.args.join(" "),
            "-y -i /v/a.mp4 -map 0 -map_chapters -1 -c copy -map_metadata:g -1 -metadata:s title= -movflags +faststart /v/a_meta.mp4"
        );
        assert!(!b.args.iter().any(|x| x == "-map_metadata"), "plain -map_metadata -1 would drop track languages");
    }

    #[test]
    fn mov_and_m4v_leave_out_the_chapter_text_track() {
        let b = build(&MetadataParams { input: "/v/a.mov".into(), output: "/v/a_meta.mov".into(), ..Default::default() }).unwrap();
        assert_eq!(b.args.join(" "), "-y -i /v/a.mov -map 0 -map -0:d -map_chapters 0 -c copy -map_metadata:g -1 -movflags +faststart /v/a_meta.mov");
        let b = build(&MetadataParams { input: "/v/a.m4v".into(), output: "/v/a_meta.m4v".into(), ..Default::default() }).unwrap();
        assert!(b.args.windows(2).any(|w| w == ["-map", "-0:d"]));
    }

    #[test]
    fn edit_sets_clears_and_keeps_other_tags() {
        let pr = MetadataParams {
            input: "/v/a.mkv".into(),
            output: "/v/a_meta.mkv".into(),
            mode: MetadataMode::Edit,
            set: vec![("title".into(), "New".into()), ("MY".into(), "x".into())],
            remove: vec!["DESCRIPTION".into(), "title".into()],
            ..Default::default()
        };
        let b = build(&pr).unwrap();
        assert_eq!(
            b.args.join(" "),
            "-y -i /v/a.mkv -map 0 -map_chapters 0 -c copy -metadata DESCRIPTION= -metadata title=New -metadata MY=x /v/a_meta.mkv"
        );
        let b = build(&MetadataParams { clear_others: true, ..pr }).unwrap();
        assert!(b.args.join(" ").contains("-c copy -map_metadata:g -1 -metadata DESCRIPTION="), "{:?}", b.args);
    }

    #[test]
    fn mp4_custom_tags_use_metadata_tags() {
        let base = MetadataParams { input: "/v/a.mp4".into(), output: "/v/a_meta.mp4".into(), mode: MetadataMode::Edit, ..Default::default() };
        // a standard tag: plain faststart
        let b = build(&MetadataParams { set: vec![("title".into(), "T".into())], ..base.clone() }).unwrap();
        assert!(b.args.join(" ").ends_with("-movflags +faststart /v/a_meta.mp4"), "{:?}", b.args);
        // a new custom tag
        let b = build(&MetadataParams { set: vec![("mycustom".into(), "x".into())], ..base.clone() }).unwrap();
        assert!(b.args.join(" ").contains("-movflags +faststart+use_metadata_tags"), "{:?}", b.args);
        // an existing custom tag is kept
        let mut src = BTreeMap::new();
        src.insert("mycustom".into(), "x".into());
        let b = build(&MetadataParams { source_tags: src.clone(), set: vec![("title".into(), "T".into())], ..base.clone() }).unwrap();
        assert!(b.args.join(" ").contains("use_metadata_tags"));
        // …unless it is removed, or everything is cleared first
        let b = build(&MetadataParams { source_tags: src.clone(), remove: vec!["mycustom".into()], ..base.clone() }).unwrap();
        assert!(!b.args.join(" ").contains("use_metadata_tags"));
        let b = build(&MetadataParams { source_tags: src, clear_others: true, ..base.clone() }).unwrap();
        assert!(!b.args.join(" ").contains("use_metadata_tags"));
        // strip never needs it
        let b = build(&MetadataParams { mode: MetadataMode::Strip, ..base }).unwrap();
        assert!(!b.args.join(" ").contains("use_metadata_tags"));
    }

    #[test]
    fn bad_tag_names_are_refused() {
        let pr = MetadataParams {
            input: "/v/a.mkv".into(),
            output: "/o.mkv".into(),
            mode: MetadataMode::Edit,
            set: vec![("a=b".into(), "x".into())],
            ..Default::default()
        };
        assert!(build(&pr).is_err());
    }

    #[test]
    fn tag_helpers() {
        let mut t = BTreeMap::new();
        t.insert("TITLE".into(), "T".into());
        t.insert("YEAR".into(), "1999".into());
        t.insert("ENCODER".into(), "Lavf".into());
        t.insert("major_brand".into(), "isom".into());
        t.insert("SYNOPSIS".into(), "S".into());
        assert_eq!(user_tags(&t), [("SYNOPSIS".to_string(), "S".to_string()), ("TITLE".into(), "T".into()), ("YEAR".into(), "1999".into())]);
        assert_eq!(date_key(&t), "year");
        t.insert("DATE".into(), "2000".into());
        assert_eq!(date_key(&t), "date");
        assert_eq!(common_field("YEAR"), Some("date"));
        assert_eq!(common_field("Genre"), Some("genre"));
        assert_eq!(common_field("SYNOPSIS"), None);
    }
}

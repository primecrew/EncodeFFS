//! Presets: named, saved configurations of an operation type ("kind").
//!
//! A preset stores the option values of its kind as opaque JSON (owned by the
//! kind's form). Built-in presets ship with `values = null`, meaning "the kind's
//! defaults derived from Settings", so resetting a built-in just clears its values.
//! Presets live in their own JSON file next to the settings file.
//!
//! Built-in presets are read-only (0.5): their name, type, description and values
//! always come from the app code ([`BUILTINS`] / [`factory_values`]), so an app
//! update refreshes them. The presets file only remembers their order, favorite
//! pin, folder and whether they are hidden. Edits must be saved as a new preset;
//! built-ins edited by older versions are moved into a user preset on load
//! ([`enforce_builtins`]) so nothing is lost.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::settings::{settings_path, PORTABLE_FILE};

pub const PORTABLE_PRESETS_FILE: &str = "Encode FFS.presets.json";
/// Pre-1.1 portable presets file, renamed on first run.
pub const LEGACY_PORTABLE_PRESETS_FILE: &str = "FFmpegEncoder.presets.json";
pub const FORMAT_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub id: String,
    pub name: String,
    /// Operation type, e.g. "reencode", "custom".
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub description: String,
    /// Id of the factory preset this one can be reset to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub builtin: Option<String>,
    /// Option values (null = kind defaults).
    #[serde(default)]
    pub values: Value,
    /// Shown in the "Favorites" group at the top of the sidebar.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    /// Optional folder in the sidebar ("" = none).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub category: String,
    /// Hidden from the sidebar (built-ins can only be hidden, not deleted).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}

impl Preset {
    /// A shipped, read-only preset.
    pub fn is_builtin(&self) -> bool {
        self.builtin.as_deref().map(|b| factory(b).is_some()).unwrap_or(false)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PresetFile {
    pub ffmpeg_encoder_presets: u32,
    pub presets: Vec<Preset>,
    /// Factory ids this file has already seen; newer built-ins are appended on
    /// load, deleted ones stay deleted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub known_builtins: Vec<String>,
    /// Which version of the default sidebar folders this file has been through (0 = none yet).
    /// A file below [`CATEGORY_DEFAULTS_VERSION`] gets the default folders once on load
    /// ([`apply_default_categories`]); after that a folder the user clears stays cleared.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub category_defaults: u32,
    /// 1 once "Add Additional Audio Track" and "Replace primary audio with WAV" have been merged into
    /// "Add or Replace Audio Track" ([`merge_audio_presets`]). Older files get that once on load.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub audio_track_merge: u32,
}

/// The one-time upgrades a presets file has been through (0 = not yet).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FileVersions {
    pub category_defaults: u32,
    pub audio_track_merge: u32,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// Built-ins that existed in 0.2.x (files without `known_builtins`).
const BUILTINS_V02: &[&str] = &[
    "builtin-reencode", "builtin-still", "builtin-commentary", "builtin-extract", "builtin-replace",
    "builtin-mix", "builtin-batch", "builtin-subs", "builtin-remux", "builtin-custom",
];

/// (factory id, kind, name, description)
pub const BUILTINS: &[(&str, &str, &str, &str)] = &[
    ("builtin-reencode", "reencode", "Re-encode video", "libx264 + AAC with trim, resize, chapters, passthrough, gain/compressor and deinterlacing."),
    ("builtin-tracks", "tracks", "Audio & subtitles", "See a video's audio and subtitle tracks; keep, remove, rename, reorder; add commentary, another language or subtitle files; replace or extract audio – video is never re-encoded."),
    ("builtin-still", "still", "MP4 from still image", "One image + one audio file -> MP4 video."),
    ("builtin-slideshow", "slideshow", "Create Slideshow", "Images → MP4 slideshow with optional audio and crossfades (fade, wipe, slide). CRF 18, medium, 30 fps, 1920×1080 by default."),
    ("builtin-audio-track", "audio_track", "Add or Replace Audio Track", "Copy the video and add an audio file as a new AAC track after the original audio, or replace the original audio with it."),
    ("builtin-extract", "extract", "Extract audio to WAV", "One or more videos -> 16-bit PCM WAV, one audio track or each track."),
    ("builtin-mix", "mix", "Mix audio tracks to one (MKV)", "Mix every audio track into one AAC track; video copied."),
    ("builtin-batch", "batch", "Batch re-encode folder", "Re-encode every video in a folder with shared settings."),
    ("builtin-subs", "subs", "Copy subtitle tracks", "Copy subtitle tracks from one file into another."),
    ("builtin-remux", "remux", "Remux", "Stream-copy into MKV, MP4, MOV, WebM or TS (never overwrites)."),
    ("builtin-join", "join", "Join / stitch files", "Concatenate several videos into one – lossless when they match, or re-encoded – with a chapter per file."),
    ("builtin-join-audio", "join_audio", "Join audio files", "Join several audio files (WAV, MP3, FLAC, M4A, Opus, phone voice notes such as AMR) into one – lossless when they match, otherwise re-encoded – with gain, loudness and a limiter."),
    ("builtin-audio-convert", "audio_convert", "Convert audio", "Convert audio files to MP3, FLAC, WAV, AAC (M4A), Opus or Ogg Vorbis, one file after another. Tags and cover art are kept (MP3, FLAC, M4A); optional mono, gain, loudness and a limiter."),
    ("builtin-watermark", "watermark", "Add Watermark", "Put an image (logo, name) on one or more videos: drag it into place, resize it, set the opacity. Full video and audio choices; audio is copied as-is by default."),
    ("builtin-frameserve", "frameserve", "Frameserver (AviSynth script)", "Encode straight from your editor through DebugMode FrameServer: pick the signpost .avi, the app writes the AviSynth script (ConvertToYUV420 by default) and encodes it with H.264 + AAC by default (or HEVC / AV1 and AC3 / copy)."),
    ("builtin-custom", "custom", "Custom pipeline", "Build your own: video / audio / subtitle actions, trim, chapters, container, extra ffmpeg args."),
    ("builtin-addchapters", "custom", "Add chapters (no re-encode)", "Copy every stream and add chapters (every 5 min, your own list, or imported) – no quality loss."),
    ("builtin-metadata", "metadata", "Edit metadata (no re-encode)", "Strip, edit, or add file metadata (Title, Description, Year, custom tags) without re-encoding."),
    ("builtin-video-report", "video_report", "Analyze Video", "Detailed, easy-to-read report on a video: codecs, tracks, colour range, interlacing and field order."),
    ("builtin-hevc-game", "reencode", "Archive – HEVC 10-bit (game footage)", "libx265 CRF 20, preset slow, 10-bit, AAC. Smaller files than H.264; not every device/browser plays HEVC."),
    ("builtin-hevc-camera", "reencode", "Archive – HEVC 10-bit (camera footage)", "libx265 CRF 18, preset slow, 10-bit, AAC. Smaller files than H.264; not every device/browser plays HEVC."),
    ("builtin-av1-game", "reencode", "Archive – AV1 10-bit (game footage)", "SVT-AV1 CRF 28, preset 5, 10-bit, AAC. Very small files; needs a recent player/GPU to decode."),
    ("builtin-av1-camera", "reencode", "Archive – AV1 10-bit (camera footage)", "SVT-AV1 CRF 26, preset 5, 10-bit, film grain off, AAC. Very small files; needs a recent player/GPU to decode."),
];

/// Sidebar folder the archive-codec built-ins start in (below the others).
pub const EXPERIMENTAL_GROUP: &str = "Archive codecs";
/// Default sidebar folders of the built-ins, in the order Default Presets shows them.
pub const FOLDER_VIDEO: &str = "Video";
pub const FOLDER_AUDIO: &str = "Audio";
pub const FOLDER_CREATE: &str = "Create";
pub const FOLDER_UTILITY: &str = "Utility";
/// Default folders of the built-ins, first to last. Folders the user made come after these.
pub const DEFAULT_FOLDER_ORDER: [&str; 5] = [FOLDER_VIDEO, EXPERIMENTAL_GROUP, FOLDER_AUDIO, FOLDER_CREATE, FOLDER_UTILITY];
/// Bumped when the default folders change, so [`apply_default_categories`] runs once per file.
pub const CATEGORY_DEFAULTS_VERSION: u32 = 1;

/// The folder a built-in starts in ("" for an unknown id).
pub fn default_category(id: &str) -> &'static str {
    match id {
        "builtin-reencode" | "builtin-batch" | "builtin-frameserve" => FOLDER_VIDEO,
        "builtin-hevc-game" | "builtin-hevc-camera" | "builtin-av1-game" | "builtin-av1-camera" => EXPERIMENTAL_GROUP,
        "builtin-join-audio" | "builtin-audio-convert" | "builtin-extract" | "builtin-audio-track" | "builtin-mix" => FOLDER_AUDIO,
        "builtin-slideshow" | "builtin-still" | "builtin-watermark" => FOLDER_CREATE,
        "builtin-remux" | "builtin-join" | "builtin-addchapters" | "builtin-tracks" | "builtin-subs" | "builtin-custom" | "builtin-video-report" | "builtin-metadata" => FOLDER_UTILITY,
        _ => "",
    }
}

/// Position of a folder name among [`DEFAULT_FOLDER_ORDER`] (case-insensitive); other names sort after.
pub fn folder_rank(name: &str) -> usize {
    DEFAULT_FOLDER_ORDER.iter().position(|f| f.eq_ignore_ascii_case(name.trim())).unwrap_or(DEFAULT_FOLDER_ORDER.len())
}

/// Case-insensitive "natural" order for preset names: "Take 2" sorts before "Take 10".
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let lower = |s: &str| -> Vec<char> { s.chars().flat_map(|c| c.to_lowercase()).collect() };
    let (a, b) = (lower(a), lower(b));
    let digits = |v: &[char], mut i: usize| -> (String, usize) {
        let start = i;
        while i < v.len() && v[i].is_ascii_digit() {
            i += 1;
        }
        (v[start..i].iter().collect::<String>().trim_start_matches('0').to_string(), i)
    };
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let ((da, ni), (db, nj)) = (digits(&a, i), digits(&b, j));
            let o = da.len().cmp(&db.len()).then_with(|| da.cmp(&db));
            if o != Ordering::Equal {
                return o;
            }
            i = ni;
            j = nj;
        } else {
            if a[i] != b[j] {
                return a[i].cmp(&b[j]);
            }
            i += 1;
            j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}

/// Folder name used up to 0.6.0-rc.3; rewritten to [`EXPERIMENTAL_GROUP`] on load.
pub const EXPERIMENTAL_GROUP_OLD: &str = "Experimental codecs";

/// Factory option values (null = the kind's defaults).
pub fn factory_values(id: &str) -> Value {
    match id {
        "builtin-addchapters" => serde_json::json!({
            "video": "Copy", "audio": "Copy", "subs": "Copy",
            "chapter_mode": "Auto", "chapter_interval_min": 5.0,
            "container": "same", "suffix": "_chapters", "faststart": true
        }),
        "builtin-hevc-game" | "builtin-hevc-camera" => serde_json::json!({
            "video": { "codec": "Hevc", "crf": if id.ends_with("game") { 20 } else { 18 }, "preset": "slow", "tune": null, "ten_bit": true },
            "suffix": "_hevc"
        }),
        "builtin-av1-game" | "builtin-av1-camera" => serde_json::json!({
            "video": { "codec": "Av1", "crf": if id.ends_with("game") { 28 } else { 26 }, "svt_preset": 5, "ten_bit": true, "film_grain": 0 },
            "suffix": "_av1"
        }),
        _ => Value::Null,
    }
}

pub fn factory(id: &str) -> Option<Preset> {
    BUILTINS.iter().find(|b| b.0 == id).map(|&(id, kind, name, desc)| Preset {
        id: id.into(),
        name: name.into(),
        kind: kind.into(),
        description: desc.into(),
        builtin: Some(id.into()),
        values: factory_values(id),
        pinned: false,
        category: default_category(id).into(),
        hidden: false,
    })
}

pub fn factory_all() -> Vec<Preset> {
    BUILTINS.iter().filter_map(|b| factory(b.0)).collect()
}

/// Where presets are stored: next to the settings file.
pub fn presets_path() -> PathBuf {
    presets_path_for(&settings_path())
}

pub fn presets_path_for(settings: &Path) -> PathBuf {
    let dir = settings.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    if settings.file_name().map(|n| n == PORTABLE_FILE || n == crate::settings::LEGACY_PORTABLE_FILE).unwrap_or(false) {
        dir.join(PORTABLE_PRESETS_FILE)
    } else {
        dir.join("presets.json")
    }
}

pub fn new_id() -> String {
    format!("p{}", crate::util::unique_id())
}

/// "Name", "Name (2)", "Name (3)" … not used by any preset.
pub fn unique_name(list: &[Preset], base: &str) -> String {
    let base = base.trim();
    let base = if base.is_empty() { "Preset" } else { base };
    let taken = |n: &str| list.iter().any(|p| p.name.eq_ignore_ascii_case(n));
    if !taken(base) {
        return base.to_string();
    }
    (2..).map(|i| format!("{base} ({i})")).find(|n| !taken(n)).unwrap()
}

/// Parse a presets file: the full file format, a bare array, or one preset object.
pub fn parse(text: &str) -> Result<Vec<Preset>, String> {
    parse_file(text).map(|f| f.0)
}

/// Like [`parse`], plus the file's `known_builtins` (None for arrays / single presets).
pub fn parse_file(text: &str) -> Result<(Vec<Preset>, Option<Vec<String>>), String> {
    parse_file_versioned(text).map(|(l, k, _)| (l, k))
}

/// The presets, the file's `known_builtins` (None for arrays / single presets) and its upgrade versions.
pub type ParsedFile = (Vec<Preset>, Option<Vec<String>>, FileVersions);

/// [`parse_file`] plus the file's upgrade versions (0 for arrays / single presets / old files).
pub fn parse_file_versioned(text: &str) -> Result<ParsedFile, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("Not valid JSON: {e}"))?;
    let mut known = None;
    let mut versions = FileVersions::default();
    let list: Vec<Preset> = if v.get("presets").is_some() {
        let f = serde_json::from_value::<PresetFile>(v).map_err(|e| format!("Not a presets file: {e}"))?;
        known = Some(f.known_builtins);
        versions = FileVersions { category_defaults: f.category_defaults, audio_track_merge: f.audio_track_merge };
        f.presets
    } else if v.is_array() {
        serde_json::from_value(v).map_err(|e| format!("Not a list of presets: {e}"))?
    } else {
        vec![serde_json::from_value(v).map_err(|e| format!("Not a preset: {e}"))?]
    };
    for p in &list {
        if p.kind.trim().is_empty() {
            return Err(format!("Preset \"{}\" has no type", p.name));
        }
    }
    Ok((list, known, versions))
}

pub fn to_json(list: &[Preset]) -> String {
    // built-ins: values come from the app code, only order / pin / folder / hidden are stored
    let presets = list.iter().map(|p| if p.is_builtin() { Preset { values: Value::Null, ..p.clone() } } else { p.clone() }).collect();
    serde_json::to_string_pretty(&PresetFile {
        ffmpeg_encoder_presets: FORMAT_VERSION,
        presets,
        known_builtins: BUILTINS.iter().map(|b| b.0.to_string()).collect(),
        category_defaults: CATEGORY_DEFAULTS_VERSION,
        audio_track_merge: AUDIO_MERGE_VERSION,
    })
    .unwrap_or_default()
}

/// Default test for "the stored built-in differs from the factory one" (raw JSON).
/// The app passes a smarter test that compares the resolved form values.
pub fn differs_raw(p: &Preset) -> bool {
    let Some(f) = p.builtin.as_deref().and_then(factory) else { return false };
    p.name != f.name || p.kind != f.kind || (!p.values.is_null() && p.values != f.values)
}

/// Make the built-ins read-only copies of the factory definitions:
/// - a stored built-in that differs (`differs`) keeps the user's version as a new
///   user preset right after it ("<name> (your edits)", or the name they gave it);
/// - every factory preset is present exactly once (missing ones are added: new
///   ones visible, ones deleted in older versions hidden);
/// - duplicate or unknown built-in links become user presets; user presets never
///   use a factory id or a built-in's name.
/// Returns plain-language notes for the log.
pub fn enforce_builtins(list: &mut Vec<Preset>, known: &[String], differs: &dyn Fn(&Preset) -> bool) -> Vec<String> {
    let mut notes = vec![];
    let mut seen: Vec<String> = vec![];
    let mut out: Vec<Preset> = Vec::with_capacity(list.len() + BUILTINS.len());
    for mut p in std::mem::take(list) {
        let link = p.builtin.clone();
        match link.as_deref().and_then(factory) {
            Some(f) if !seen.contains(&f.id) => {
                seen.push(f.id.clone());
                let copy = differs(&p).then(|| p.clone());
                let (pinned, category, hidden, id) = (p.pinned, p.category.clone(), p.hidden, p.id.clone());
                out.push(Preset { id, pinned, category, hidden, ..f.clone() });
                if let Some(mut c) = copy {
                    let base = if c.name.trim().eq_ignore_ascii_case(&f.name) || c.name.trim().is_empty() { format!("{} (your edits)", f.name) } else { c.name.trim().to_string() };
                    if c.values.is_null() {
                        c.values = f.values.clone();
                    }
                    if c.kind.trim().is_empty() {
                        c.kind = f.kind.clone();
                    }
                    c.id = new_id();
                    c.builtin = None;
                    c.hidden = false;
                    c.name = unique_name(&out, &base);
                    notes.push(format!("The built-in preset “{}” had your own changes. Built-ins are read-only now, so your version was kept as the preset “{}”.", f.name, c.name));
                    out.push(c);
                }
            }
            _ => {
                if link.is_some() {
                    p.builtin = None;
                }
                out.push(p);
            }
        }
    }
    // factory presets not in the file
    let known: Vec<&str> = if known.is_empty() { BUILTINS_V02.to_vec() } else { known.iter().map(|s| s.as_str()).collect() };
    for f in factory_all() {
        if !seen.contains(&f.id) {
            let deleted = known.contains(&f.id.as_str());
            out.push(Preset { hidden: deleted, ..f });
        }
    }
    // user presets: no factory ids, no duplicate ids, no built-in names
    let builtin_names: Vec<String> = out.iter().filter(|p| p.is_builtin()).map(|p| p.name.to_lowercase()).collect();
    let mut ids: Vec<String> = out.iter().filter(|p| p.is_builtin()).map(|p| p.id.clone()).collect();
    for i in 0..out.len() {
        if out[i].is_builtin() {
            continue;
        }
        if factory(&out[i].id).is_some() || ids.contains(&out[i].id) || out[i].id.trim().is_empty() {
            out[i].id = new_id();
        }
        ids.push(out[i].id.clone());
        if builtin_names.contains(&out[i].name.trim().to_lowercase()) {
            let old = out[i].name.clone();
            let others: Vec<Preset> = out.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, p)| p.clone()).collect();
            out[i].name = unique_name(&others, &old);
            notes.push(format!("Your preset “{old}” has the same name as a built-in and was renamed to “{}”.", out[i].name));
        }
    }
    *list = out;
    notes
}

/// Rename the old “Experimental codecs” folder on load (built-ins and user presets).
pub fn migrate_experimental_group(list: &mut [Preset]) -> Vec<String> {
    let mut n = 0usize;
    for p in list.iter_mut() {
        if p.category == EXPERIMENTAL_GROUP_OLD {
            p.category = EXPERIMENTAL_GROUP.to_string();
            n += 1;
        }
    }
    if n == 0 {
        vec![]
    } else {
        vec![format!(
            "Renamed the “{EXPERIMENTAL_GROUP_OLD}” folder to “{EXPERIMENTAL_GROUP}” ({n} preset(s))."
        )]
    }
}

/// Give built-ins that have no folder their default one, once per file: only when the file is
/// older than [`CATEGORY_DEFAULTS_VERSION`]. A built-in the user already put in a folder (any
/// folder, including "Archive codecs") keeps it. Once the file has been saved by this version,
/// a built-in the user moved back to "no folder" stays there.
pub fn apply_default_categories(list: &mut [Preset], file_version: u32) -> Vec<String> {
    if file_version >= CATEGORY_DEFAULTS_VERSION {
        return vec![];
    }
    let mut n = 0usize;
    for p in list.iter_mut().filter(|p| p.is_builtin() && p.category.trim().is_empty()) {
        let c = default_category(&p.id);
        if !c.is_empty() {
            p.category = c.to_string();
            n += 1;
        }
    }
    if n == 0 {
        vec![]
    } else {
        vec![format!("Put the built-in presets into folders (Video, Audio, Create, Utility, Archive codecs): {n} preset(s).")]
    }
}

/// Bumped when a one-time merge of built-in presets changes, like [`CATEGORY_DEFAULTS_VERSION`].
pub const AUDIO_MERGE_VERSION: u32 = 1;
pub const ID_AUDIO_TRACK: &str = "builtin-audio-track";
const OLD_ID_COMMENTARY: &str = "builtin-commentary";
const OLD_ID_REPLACE: &str = "builtin-replace";
const OLD_KIND_COMMENTARY: &str = "commentary";
const OLD_KIND_REPLACE: &str = "replace_audio";
pub const KIND_AUDIO_TRACK: &str = "audio_track";

/// One preset the audio merge changed: its form state (drafts) and "last used" mark follow it.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioMove {
    pub old_id: String,
    pub new_id: String,
    /// "commentary" (now Keep) or "replace_audio" (now Replace): the shape of the old form state.
    pub old_kind: &'static str,
}

fn old_audio_kind(kind: &str) -> Option<&'static str> {
    match kind {
        OLD_KIND_COMMENTARY => Some(OLD_KIND_COMMENTARY),
        OLD_KIND_REPLACE => Some(OLD_KIND_REPLACE),
        _ => None,
    }
}

/// Form values of an old "commentary" or "replace_audio" preset, in the shape of the merged
/// "audio_track" form: Add = Keep the original tracks, Replace = Replace them.
pub fn upgrade_audio_values(old_kind: &str, v: &Value) -> Value {
    let replace = old_kind == OLD_KIND_REPLACE;
    let mut out = serde_json::Map::new();
    if replace {
        out.insert("mode".into(), Value::from("Replace"));
    }
    if let Some(o) = v.as_object() {
        for k in ["video", "out_dir", "out_name", "last_auto", "suffix", "faststart"] {
            if let Some(x) = o.get(k) {
                out.insert(k.into(), x.clone());
            }
        }
        if replace {
            if let Some(x) = o.get("wav") {
                out.insert("audio_file".into(), x.clone());
            }
            if let Some(x) = o.get("audio") {
                out.insert("audio".into(), x.clone());
            }
        } else {
            if let Some(x) = o.get("commentary") {
                out.insert("audio_file".into(), x.clone());
            }
            if let Some(x) = o.get("title") {
                out.insert("title".into(), x.clone());
            }
            if let Some(x) = o.get("bitrate_k") {
                out.insert("audio".into(), serde_json::json!({ "bitrate_k": x }));
            }
        }
    }
    if out.is_empty() {
        Value::Null
    } else {
        Value::Object(out)
    }
}

/// Turn a preset of an old audio type into the merged type. True when it was one.
pub fn upgrade_audio_preset(p: &mut Preset) -> bool {
    let Some(old) = old_audio_kind(&p.kind) else { return false };
    p.values = upgrade_audio_values(old, &p.values);
    p.kind = KIND_AUDIO_TRACK.into();
    true
}

/// Merge "Add Additional Audio Track" and "Replace primary audio with WAV" into "Add or Replace
/// Audio Track", once: only for a file below [`AUDIO_MERGE_VERSION`]. Runs before
/// [`enforce_builtins`], which would otherwise turn the two removed built-ins into user presets.
/// - The merged built-in takes the place of the first old one; it is a favorite if "Add" was, is
///   hidden only if every old one was, and keeps the folder the user had chosen.
/// - A favorite "Replace primary audio with WAV" becomes a favorite user preset
///   "Replace audio track" (Replace setting), so the favorite keeps doing what it did.
/// - User presets of the two old types become "Add or Replace Audio Track" presets (Keep or Replace).
pub fn merge_audio_presets(list: &mut Vec<Preset>, known: &[String], file_version: u32) -> (Vec<String>, Vec<AudioMove>) {
    if file_version >= AUDIO_MERGE_VERSION {
        return (vec![], vec![]);
    }
    let mut moves = vec![];
    let mut out: Vec<Preset> = Vec::with_capacity(list.len() + 1);
    let mut merged: Option<usize> = None;
    let mut all_hidden = true;
    let (mut old_builtins, mut user_presets) = (0usize, 0usize);
    for mut p in std::mem::take(list) {
        let old_builtin = match p.builtin.as_deref() {
            Some(OLD_ID_COMMENTARY) => Some(OLD_KIND_COMMENTARY),
            Some(OLD_ID_REPLACE) => Some(OLD_KIND_REPLACE),
            _ => None,
        };
        let Some(old_kind) = old_builtin else {
            if let Some(old) = old_audio_kind(&p.kind) {
                upgrade_audio_preset(&mut p);
                user_presets += 1;
                moves.push(AudioMove { old_id: p.id.clone(), new_id: p.id.clone(), old_kind: old });
            }
            out.push(p);
            continue;
        };
        old_builtins += 1;
        let is_replace = old_kind == OLD_KIND_REPLACE;
        // values stored on a built-in (very old files) are the user's own version
        if !p.values.is_null() && p.values.as_object().map(|o| !o.is_empty()).unwrap_or(true) {
            let mut c = p.clone();
            c.id = new_id();
            c.builtin = None;
            c.pinned = false;
            c.hidden = false;
            c.values = upgrade_audio_values(old_kind, &p.values);
            c.kind = KIND_AUDIO_TRACK.into();
            out.push(c);
        }
        all_hidden &= p.hidden;
        let fav = is_replace && p.pinned;
        let mut target_id = ID_AUDIO_TRACK.to_string();
        // the merged built-in: created at the first old one, the second adds what it has
        let i = *merged.get_or_insert_with(|| {
            out.push(Preset { id: ID_AUDIO_TRACK.into(), pinned: false, category: String::new(), hidden: false, ..factory(ID_AUDIO_TRACK).unwrap() });
            out.len() - 1
        });
        if fav {
            let mine = Preset {
                id: new_id(),
                name: "Replace audio track".into(),
                kind: KIND_AUDIO_TRACK.into(),
                description: String::new(),
                builtin: None,
                values: upgrade_audio_values(OLD_KIND_REPLACE, &Value::Null),
                pinned: true,
                category: p.category.clone(),
                hidden: p.hidden,
            };
            target_id = mine.id.clone();
            out.push(mine);
        } else {
            out[i].pinned |= p.pinned;
            if out[i].category.trim().is_empty() {
                out[i].category = p.category.clone();
            }
        }
        moves.push(AudioMove { old_id: p.id.clone(), new_id: target_id, old_kind });
    }
    if let Some(i) = merged {
        out[i].hidden = all_hidden;
    } else {
        // neither was in the file: if this file had seen them (the user deleted both), the new one starts hidden
        let seen: Vec<&str> = if known.is_empty() { BUILTINS_V02.to_vec() } else { known.iter().map(|s| s.as_str()).collect() };
        if seen.contains(&OLD_ID_COMMENTARY) || seen.contains(&OLD_ID_REPLACE) {
            out.push(Preset { hidden: true, ..factory(ID_AUDIO_TRACK).unwrap() });
        }
    }
    let mut notes = vec![];
    if old_builtins > 0 || user_presets > 0 {
        let mine = if user_presets > 0 { format!(" {user_presets} of your own preset(s) were updated to match.") } else { String::new() };
        notes.push(format!("“Add Additional Audio Track” and “Replace primary audio with WAV” are now one preset, “Add or Replace Audio Track”.{mine}"));
    }
    *list = out;
    (notes, moves)
}

/// Carry the remembered form state (drafts) and the last-used preset over to the merged presets.
pub fn apply_audio_moves(moves: &[AudioMove], last_preset: &mut String, drafts: &mut std::collections::BTreeMap<String, Value>) {
    for m in moves {
        if let Some(d) = drafts.remove(&m.old_id) {
            // two old built-ins can land on one new preset: the first one's state is kept
            if m.new_id == m.old_id || !drafts.contains_key(&m.new_id) {
                drafts.insert(m.new_id.clone(), upgrade_audio_values(m.old_kind, &d));
            }
        }
        if *last_preset == m.old_id {
            *last_preset = m.new_id.clone();
        }
    }
}

pub fn load_from(path: &Path) -> (Vec<Preset>, Option<String>) {
    let (l, notes) = load_from_with(path, &differs_raw);
    (l, notes.into_iter().find(|n| n.contains("unreadable")))
}

/// [`load_from`] with the app's "differs from factory" test; returns all notes.
pub fn load_from_with(path: &Path, differs: &dyn Fn(&Preset) -> bool) -> (Vec<Preset>, Vec<String>) {
    let (l, notes, _) = load_detailed(path, differs);
    (l, notes)
}

/// [`load_from_with`] plus which presets the one-time audio merge moved, so the app can carry the
/// remembered form state and the last-used preset over ([`apply_audio_moves`]).
pub fn load_detailed(path: &Path, differs: &dyn Fn(&Preset) -> bool) -> (Vec<Preset>, Vec<String>, Vec<AudioMove>) {
    match std::fs::read_to_string(path) {
        Err(_) => (factory_all(), vec![], vec![]),
        Ok(t) => match parse_file_versioned(&t) {
            Ok((mut l, known, versions)) => {
                let known = known.unwrap_or_default();
                let mut notes = migrate_experimental_group(&mut l);
                let (n, moves) = merge_audio_presets(&mut l, &known, versions.audio_track_merge);
                notes.extend(n);
                notes.extend(enforce_builtins(&mut l, &known, differs));
                notes.extend(apply_default_categories(&mut l, versions.category_defaults));
                (l, notes, moves)
            }
            Err(e) => {
                let bad = path.with_extension(format!("bad-{}", crate::util::now_unix()));
                let _ = std::fs::rename(path, &bad);
                (factory_all(), vec![format!("Presets file was unreadable ({e}); moved to {} and started from the built-ins.", bad.display())], vec![])
            }
        },
    }
}

pub fn save_to(path: &Path, list: &[Preset]) -> Result<(), String> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, to_json(list)).map_err(|e| format!("Could not save presets to {}: {e}", path.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("Could not save presets to {}: {e}", path.display()))
}

/// Prepare imported presets for insertion: fresh ids, unique names, unknown kinds rejected.
/// A built-in link is kept only when that built-in is missing from `existing`.
pub fn prepare_import(existing: &[Preset], imported: Vec<Preset>, known_kinds: &[&str]) -> (Vec<Preset>, Vec<String>) {
    let mut out: Vec<Preset> = vec![];
    let mut skipped = vec![];
    for mut p in imported {
        upgrade_audio_preset(&mut p); // presets exported before the two audio presets were merged
        if !known_kinds.contains(&p.kind.as_str()) {
            skipped.push(format!("{} (unknown type \"{}\")", p.name, p.kind));
            continue;
        }
        let all: Vec<Preset> = existing.iter().chain(out.iter()).cloned().collect();
        if let Some(b) = &p.builtin {
            if all.iter().any(|x| x.builtin.as_deref() == Some(b.as_str())) || factory(b).is_none() {
                p.builtin = None;
            }
        }
        p.id = new_id();
        p.name = unique_name(&all, &p.name);
        out.push(p);
    }
    (out, skipped)
}


/// Form keys that hold the app-level input/output folders (not part of a preset).
pub const APP_FOLDER_FIELDS: &[&str] = &["out_dir", "in_dir", "src_dir"];

/// Drop input/output folder keys so presets describe only how to encode.
pub fn strip_folder_fields(v: Value) -> Value {
    strip_run_fields(v, APP_FOLDER_FIELDS)
}

/// Remove per-run keys (input files, typed output names) from a form's JSON.
pub fn strip_run_fields(mut v: Value, fields: &[&str]) -> Value {
    if let Value::Object(m) = &mut v {
        for f in fields {
            m.remove(*f);
        }
    }
    v
}

/// `base` with every key of `overlay` replaced (shallow).
pub fn overlay(mut base: Value, overlay: &Value) -> Value {
    if let (Value::Object(b), Value::Object(o)) = (&mut base, overlay) {
        for (k, v) in o {
            b.insert(k.clone(), v.clone());
        }
        return base;
    }
    overlay.clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn experimental_codec_presets() {
        use crate::cmd::codecs::VideoCodec;
        use crate::cmd::common::{AudioEncode, VideoEncode};
        let v = |id: &str| -> VideoEncode { serde_json::from_value(factory(id).unwrap().values["video"].clone()).unwrap() };
        let h = v("builtin-hevc-game");
        assert_eq!((h.codec, h.crf, h.preset.as_str(), h.ten_bit), (VideoCodec::Hevc, 20, "slow", true));
        assert_eq!(v("builtin-hevc-camera").crf, 18);
        let a = v("builtin-av1-game");
        assert_eq!((a.codec, a.crf, a.svt_preset, a.ten_bit, a.film_grain), (VideoCodec::Av1, 28, 5, true, 0));
        assert_eq!(v("builtin-av1-camera").crf, 26);
        // audio stays AAC default
        assert!(factory("builtin-av1-camera").unwrap().values.get("audio").is_none());
        assert_eq!(AudioEncode::default().codec, crate::cmd::codecs::AudioCodec::Aac);
        // plain re-encode stays H.264
        assert!(factory("builtin-reencode").unwrap().values.is_null());
        assert_eq!(VideoEncode::default().codec, VideoCodec::H264);
    }

    #[test]
    fn upgrade_adds_codec_presets_only() {
        // a 0.5.3 presets file: all old built-ins known, plus a user preset
        let old_ids: Vec<String> = BUILTINS.iter().filter(|b| !b.0.contains("hevc") && !b.0.contains("av1")).map(|b| b.0.to_string()).collect();
        let mut list: Vec<Preset> = old_ids.iter().map(|id| Preset { values: Value::Null, ..factory(id).unwrap() }).collect();
        let user = Preset { id: "p1".into(), name: "Mine".into(), builtin: None, values: json!({"video": {"crf": 17, "preset": "medium"}}), ..factory("builtin-reencode").unwrap() };
        list.push(user.clone());
        let mut out = list;
        enforce_builtins(&mut out, &old_ids, &|_| false);
        for id in ["builtin-hevc-game", "builtin-hevc-camera", "builtin-av1-game", "builtin-av1-camera"] {
            let p = out.iter().find(|p| p.id == id).expect(id);
            assert!(!p.hidden && p.category == EXPERIMENTAL_GROUP);
        }
        let u = out.iter().find(|p| p.id == "p1").unwrap();
        assert_eq!((u.name.as_str(), &u.values, u.builtin.is_none()), ("Mine", &user.values, true));
        assert_eq!(out.len(), BUILTINS.len() + 1);
    }

    #[test]
    fn factory_list() {
        let f = factory_all();
        assert_eq!(f.len(), BUILTINS.len());
        assert!(f.iter().all(|p| p.builtin.as_deref() == Some(p.id.as_str())));
        assert!(f.iter().filter(|p| p.id != "builtin-addchapters" && p.category != EXPERIMENTAL_GROUP).all(|p| p.values.is_null()));
        assert_eq!(f.iter().filter(|p| p.category == EXPERIMENTAL_GROUP).count(), 4);
        assert_eq!(factory("builtin-addchapters").unwrap().values["container"], "same");
        let ids: std::collections::HashSet<_> = f.iter().map(|p| p.id.clone()).collect();
        assert_eq!(ids.len(), f.len());
    }

    #[test]
    fn migrates_the_old_experimental_folder_name() {
        let mut list = factory_all();
        list.push(Preset {
            id: "puser".into(),
            name: "My HEVC".into(),
            kind: "reencode".into(),
            category: EXPERIMENTAL_GROUP_OLD.into(),
            ..list[0].clone()
        });
        // pretend the built-ins still have the old folder
        for p in &mut list {
            if p.category == EXPERIMENTAL_GROUP {
                p.category = EXPERIMENTAL_GROUP_OLD.into();
            }
        }
        let notes = migrate_experimental_group(&mut list);
        assert!(notes.iter().any(|n| n.contains(EXPERIMENTAL_GROUP)));
        assert!(list.iter().all(|p| p.category != EXPERIMENTAL_GROUP_OLD));
        assert_eq!(list.iter().filter(|p| p.category == EXPERIMENTAL_GROUP).count(), 5);
    }

    #[test]
    fn names() {
        let mut l = factory_all();
        assert_eq!(unique_name(&l, "Fresh"), "Fresh");
        assert_eq!(unique_name(&l, "re-encode video"), "re-encode video (2)");
        l.push(Preset { name: "Re-encode video (2)".into(), ..factory("builtin-reencode").unwrap() });
        assert_eq!(unique_name(&l, "Re-encode video"), "Re-encode video (3)");
        assert_eq!(unique_name(&[], "  "), "Preset");
    }

    #[test]
    fn roundtrip_file_and_parse_variants() {
        let dir = std::env::temp_dir().join(format!("pre_{}", crate::util::unique_id()));
        let path = dir.join("p.json");
        let mut l = factory_all();
        l.push(Preset { id: "p1".into(), name: "Mine".into(), builtin: None, values: json!({"video": {"crf": 18}}), ..factory("builtin-reencode").unwrap() });
        l[2].pinned = true;
        l[3].hidden = true;
        save_to(&path, &l).unwrap();
        assert_eq!(load_from(&path), (l.clone(), None));
        // built-ins are stored without values (they come from the app code)
        let raw: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(raw["presets"].as_array().unwrap().iter().filter(|p| p.get("builtin").is_some()).all(|p| p["values"].is_null()));
        // bare array and single object
        let one = serde_json::to_string(&l[1]).unwrap();
        assert_eq!(parse(&one).unwrap(), vec![l[1].clone()]);
        let arr = serde_json::to_string(&l[..2]).unwrap();
        assert_eq!(parse(&arr).unwrap().len(), 2);
        assert!(parse("{\"name\":\"x\"}").is_err());
        assert!(parse("nope").is_err());
        // corrupt file is moved aside, not overwritten
        std::fs::write(&path, "{broken").unwrap();
        let (l2, msg) = load_from(&path);
        assert_eq!(l2, factory_all());
        assert!(msg.unwrap().contains("unreadable"));
        assert!(!path.exists());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        // missing file -> factory
        assert_eq!(load_from(&dir.join("none.json")).0, factory_all());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn import_rules() {
        let existing = factory_all();
        let mut a = factory("builtin-reencode").unwrap();
        a.values = json!({"x": 1});
        let b = Preset { id: "zzz".into(), name: "Mine".into(), kind: "custom".into(), description: String::new(), builtin: None, values: Value::Null, pinned: false, category: String::new(), hidden: false };
        let c = Preset { kind: "teleport".into(), ..b.clone() };
        let (out, skipped) = prepare_import(&existing, vec![a, b.clone(), c, b], &["reencode", "custom"]);
        assert_eq!(skipped.len(), 1);
        assert_eq!(out.len(), 3);
        assert!(out[0].builtin.is_none(), "built-in already present -> plain copy");
        assert_eq!(out[0].name, "Re-encode video (2)");
        assert_eq!(out[1].name, "Mine");
        assert_eq!(out[2].name, "Mine (2)");
        assert!(out.iter().all(|p| p.id.starts_with('p') && p.id != "zzz"));
        // re-importing a deleted built-in restores the link
        let mut ex2 = factory_all();
        ex2.retain(|p| p.kind != "reencode");
        let (out, _) = prepare_import(&ex2, vec![factory("builtin-reencode").unwrap()], &["reencode"]);
        assert_eq!(out[0].builtin.as_deref(), Some("builtin-reencode"));
    }

    #[test]
    fn strip_and_overlay() {
        let full = json!({"input": "a.mkv", "out_name": "x", "crf": 18});
        let s = strip_run_fields(full.clone(), &["input", "out_name"]);
        assert_eq!(s, json!({"crf": 18}));
        let reverted = overlay(json!({"input": "a.mkv", "out_name": "x", "crf": 30}), &s);
        assert_eq!(reverted, full);
        assert_eq!(overlay(Value::Null, &s), s);
    }

    #[test]
    fn new_builtins_appended_deleted_ones_come_back_hidden() {
        let dir = std::env::temp_dir().join(format!("pre_{}", crate::util::unique_id()));
        let path = dir.join("p.json");
        std::fs::create_dir_all(&dir).unwrap();
        // a 0.2.x file (no known_builtins) where the user deleted "mix"
        let mut old: Vec<Preset> = factory_all().into_iter().filter(|p| p.id != "builtin-addchapters" && p.id != "builtin-mix").collect();
        old[0].pinned = true;
        old[0].category = "Daily".into();
        let v02 = serde_json::json!({"ffmpeg_encoder_presets": 1, "presets": old});
        std::fs::write(&path, v02.to_string()).unwrap();
        let (l, _) = load_from(&path);
        let get = |id: &str| l.iter().find(|p| p.id == id).unwrap().clone();
        assert!(!get("builtin-addchapters").hidden, "new built-in appended, visible");
        assert!(get("builtin-mix").hidden, "deleted built-in is back, but hidden");
        assert!(!get("builtin-frameserve").hidden);
        assert!(l[0].pinned && l[0].category == "Daily");
        assert_eq!(l.iter().filter(|p| p.is_builtin()).count(), BUILTINS.len());
        // after saving, a hidden built-in stays hidden
        save_to(&path, &l).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("known_builtins"));
        assert!(!text.contains("\"pinned\": false") && !text.contains("\"hidden\": false"), "defaults not written");
        assert_eq!(load_from(&path).0, l);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn edited_builtins_migrate_to_user_presets() {
        let mut re = factory("builtin-reencode").unwrap();
        re.values = json!({"video": {"crf": 18}});
        re.pinned = true;
        let mut mix = factory("builtin-mix").unwrap();
        mix.name = "My mix".into();
        mix.category = "Audio".into();
        let mut dup = factory("builtin-still").unwrap();
        dup.id = "p-dup".into();
        dup.name = "Still copy".into();
        // user preset that uses a factory id and a built-in's name
        let squat = Preset { id: "builtin-join".into(), name: "join / STITCH files".into(), builtin: None, ..factory("builtin-custom").unwrap() };
        let gone = Preset { id: "builtin-old".into(), builtin: Some("builtin-old".into()), name: "Old".into(), ..factory("builtin-custom").unwrap() };
        let mut l = vec![re, mix, factory("builtin-still").unwrap(), dup, squat, gone];
        let known: Vec<String> = BUILTINS.iter().map(|b| b.0.to_string()).collect();
        let notes = enforce_builtins(&mut l, &known, &differs_raw);
        let by_name = |n: &str| l.iter().find(|p| p.name == n).unwrap_or_else(|| panic!("no {n}: {:?}", l.iter().map(|p| &p.name).collect::<Vec<_>>())).clone();
        // the built-in itself is factory again, keeping pin / folder
        let b = l.iter().find(|p| p.id == "builtin-reencode").unwrap();
        assert!(b.values.is_null() && b.name == "Re-encode video" && b.pinned);
        // the user's version is right after it
        let pos = l.iter().position(|p| p.id == "builtin-reencode").unwrap();
        assert_eq!(l[pos + 1].name, "Re-encode video (your edits)");
        assert_eq!(l[pos + 1].values["video"]["crf"], 18);
        assert!(l[pos + 1].builtin.is_none() && l[pos + 1].id.starts_with('p'));
        // renamed built-in: copy keeps the user's name, built-in gets its own back
        assert_eq!(by_name("Mix audio tracks to one (MKV)").category, "Audio");
        let m = by_name("My mix");
        assert!(m.builtin.is_none() && m.kind == "mix" && m.category == "Audio");
        // duplicate link -> plain user preset with its own id
        let d = by_name("Still copy");
        assert!(d.builtin.is_none() && d.id == "p-dup");
        // squatter: new id, renamed away from the built-in name
        let s = l.iter().find(|p| p.name.starts_with("join / STITCH files")).unwrap();
        assert!(s.id != "builtin-join" && s.name == "join / STITCH files (2)", "{}", s.name);
        // unknown built-in link -> user preset
        assert!(by_name("Old").builtin.is_none());
        // every factory preset exactly once, ids unique
        assert_eq!(l.iter().filter(|p| p.is_builtin()).count(), BUILTINS.len());
        let ids: std::collections::HashSet<_> = l.iter().map(|p| p.id.clone()).collect();
        assert_eq!(ids.len(), l.len());
        assert!(notes.iter().any(|n| n.contains("Re-encode video (your edits)")));
        assert!(notes.iter().any(|n| n.contains("renamed")));
        // running it again changes nothing
        let again = l.clone();
        assert!(enforce_builtins(&mut l, &known, &differs_raw).is_empty());
        assert_eq!(l, again);
    }

    #[test]
    fn paths() {
        assert_eq!(presets_path_for(&Path::new("/x").join(crate::settings::PORTABLE_FILE)), PathBuf::from("/x").join(PORTABLE_PRESETS_FILE));
        assert_eq!(presets_path_for(Path::new("/r/FFmpegEncoder/settings.json")), PathBuf::from("/r/FFmpegEncoder/presets.json"));
    }

    #[test]
    fn built_ins_have_the_agreed_default_folders() {
        let folder = |name: &str| -> Vec<&str> {
            let mut v: Vec<&str> = BUILTINS.iter().filter(|b| factory(b.0).unwrap().category == name).map(|b| b.2).collect();
            v.sort();
            v
        };
        assert_eq!(folder("Video"), ["Batch re-encode folder", "Frameserver (AviSynth script)", "Re-encode video"]);
        assert_eq!(folder(EXPERIMENTAL_GROUP).len(), 4);
        assert_eq!(folder("Audio"), ["Add or Replace Audio Track", "Convert audio", "Extract audio to WAV", "Join audio files", "Mix audio tracks to one (MKV)"]);
        assert_eq!(folder("Create"), ["Add Watermark", "Create Slideshow", "MP4 from still image"]);
        assert_eq!(folder("Utility"), ["Add chapters (no re-encode)", "Analyze Video", "Audio & subtitles", "Copy subtitle tracks", "Custom pipeline", "Edit metadata (no re-encode)", "Join / stitch files", "Remux"]);
        assert!(factory_all().iter().all(|p| !p.category.is_empty()), "every built-in starts in a folder");
        assert_eq!(DEFAULT_FOLDER_ORDER, ["Video", "Archive codecs", "Audio", "Create", "Utility"]);
        assert!(folder_rank("video") < folder_rank("Archive codecs") && folder_rank("Create") < folder_rank("Utility") && folder_rank("Utility") < folder_rank("Mine"));
    }

    #[test]
    fn names_sort_a_to_z_with_natural_numbers() {
        let mut v = vec!["zebra", "Apple", "take 10", "Take 2", "apple pie", "Banana", "take 02b"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, ["Apple", "apple pie", "Banana", "Take 2", "take 02b", "take 10", "zebra"]);
        assert_eq!(natural_cmp("abc", "ABC"), std::cmp::Ordering::Equal);
    }

    /// A presets file as 1.4.0 wrote it: no `category_defaults`, built-ins without folders (except Archive).
    fn old_file(dir: &Path, edit: &dyn Fn(&mut Vec<Preset>)) -> PathBuf {
        let mut list = factory_all();
        for p in list.iter_mut() {
            if p.category != EXPERIMENTAL_GROUP {
                p.category.clear();
            }
        }
        edit(&mut list);
        let mut v: Value = serde_json::from_str(&to_json(&list)).unwrap();
        v.as_object_mut().unwrap().remove("category_defaults");
        std::fs::create_dir_all(dir).unwrap();
        let path = dir.join("presets.json");
        std::fs::write(&path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
        path
    }

    #[test]
    fn default_folders_are_given_once_to_untouched_built_ins() {
        let dir = std::env::temp_dir().join(format!("pre_{}", crate::util::unique_id()));
        let path = old_file(&dir, &|l| {
            let i = |l: &Vec<Preset>, id: &str| l.iter().position(|p| p.id == id).unwrap();
            let (a, b, c, d) = (i(l, "builtin-mix"), i(l, "builtin-remux"), i(l, "builtin-slideshow"), i(l, "builtin-custom"));
            l[a].category = "My audio".into(); // the user's own folder: kept
            l[b].pinned = true; // favorite: stays a favorite, still gets its folder
            l[c].hidden = true; // hidden stays hidden
            l[d].category = "Utility stuff".into();
        });
        let (l, notes) = load_from_with(&path, &differs_raw);
        let get = |id: &str| l.iter().find(|p| p.id == id).unwrap();
        assert_eq!(get("builtin-reencode").category, "Video");
        assert_eq!(get("builtin-join-audio").category, "Audio");
        assert_eq!(get("builtin-hevc-game").category, EXPERIMENTAL_GROUP);
        assert_eq!(get("builtin-mix").category, "My audio", "a folder the user chose is kept");
        assert_eq!(get("builtin-custom").category, "Utility stuff");
        assert!(get("builtin-remux").pinned && get("builtin-remux").category == "Utility");
        assert!(get("builtin-slideshow").hidden && get("builtin-slideshow").category == "Create");
        assert!(notes.iter().any(|n| n.contains("folders")), "a note makes the app save the file");
        // saved by this version: the marker is there, so a later "no folder" is respected
        let mut l2 = l.clone();
        l2.iter_mut().find(|p| p.id == "builtin-reencode").unwrap().category.clear();
        save_to(&path, &l2).unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().contains("category_defaults"));
        let (l3, notes) = load_from_with(&path, &differs_raw);
        assert_eq!(l3.iter().find(|p| p.id == "builtin-reencode").unwrap().category, "", "cleared on purpose, stays cleared");
        assert!(!notes.iter().any(|n| n.contains("folders")));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_new_built_in_in_an_old_file_and_a_fresh_install_start_in_their_folder() {
        // fresh install
        assert!(factory_all().iter().all(|p| p.category == default_category(&p.id)));
        // an older file that has not heard of Join audio files: it is added visible, in Audio
        let dir = std::env::temp_dir().join(format!("pre_{}", crate::util::unique_id()));
        let path = old_file(&dir, &|l| l.retain(|p| p.id != "builtin-join-audio"));
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["known_builtins"].as_array_mut().unwrap().retain(|k| k != "builtin-join-audio");
        std::fs::write(&path, v.to_string()).unwrap();
        let (l, _) = load_from_with(&path, &differs_raw);
        let j = l.iter().find(|p| p.id == "builtin-join-audio").unwrap();
        assert!(!j.hidden && j.category == "Audio");
        // no matching version = zero migration work for an already-current file
        let mut again = l.clone();
        assert!(apply_default_categories(&mut again, CATEGORY_DEFAULTS_VERSION).is_empty());
        assert!(apply_default_categories(&mut again, 0).is_empty(), "nothing left to change");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn convert_audio_appears_in_the_audio_folder_of_an_existing_1_5_1_file() {
        // the preset is a built-in of every fresh install
        let f = factory("builtin-audio-convert").unwrap();
        assert_eq!((f.kind.as_str(), f.name.as_str(), f.category.as_str()), ("audio_convert", "Convert audio", "Audio"));
        assert_eq!(BUILTINS.len(), 23);
        // a presets file saved by 1.5.0 / 1.5.1: current folders marker, no Convert audio, a favorite and a folder of the user's own
        let dir = tmp();
        let mut list: Vec<Preset> = factory_all().into_iter().filter(|p| p.id != "builtin-audio-convert").collect();
        list.iter_mut().find(|p| p.id == "builtin-remux").unwrap().pinned = true;
        list.iter_mut().find(|p| p.id == "builtin-mix").unwrap().category = "My audio".into();
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("presets.json");
        // saved the way 1.5.1 did: it had never heard of Convert audio
        let write_old = |list: &[Preset]| {
            let mut v: Value = serde_json::from_str(&to_json(list)).unwrap();
            v["known_builtins"].as_array_mut().unwrap().retain(|k| k != "builtin-audio-convert");
            std::fs::write(&path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
        };
        write_old(&list);
        let before = std::fs::read_to_string(&path).unwrap();
        assert!(before.contains("category_defaults") && !before.contains("builtin-audio-convert"));
        let (l, _) = load_from_with(&path, &differs_raw);
        let c = l.iter().find(|p| p.id == "builtin-audio-convert").expect("added by enforce_builtins");
        assert!(!c.hidden, "a new built-in is visible, not hidden like a deleted one");
        assert_eq!((c.category.as_str(), c.kind.as_str(), c.name.as_str()), ("Audio", "audio_convert", "Convert audio"));
        assert!(c.is_builtin() && !c.pinned);
        assert_eq!(l.len(), 23);
        // nothing else moved
        assert!(l.iter().find(|p| p.id == "builtin-remux").unwrap().pinned);
        assert_eq!(l.iter().find(|p| p.id == "builtin-mix").unwrap().category, "My audio");
        assert_eq!(l.iter().find(|p| p.id == "builtin-join-audio").unwrap().category, "Audio");
        // and it stays once saved (deleting it later is respected as for every built-in)
        save_to(&path, &l).unwrap();
        let (l2, _) = load_from_with(&path, &differs_raw);
        assert!(l2.iter().any(|p| p.id == "builtin-audio-convert" && !p.hidden));
        // a user preset called "Convert audio" is renamed, never replaces the built-in
        let mut with_mine = list.clone();
        with_mine.push(mine("u1", "Convert audio", "audio_convert", Value::Null));
        write_old(&with_mine);
        let (l3, notes) = load_from_with(&path, &differs_raw);
        assert!(notes.iter().any(|n| n.contains("Convert audio")), "{notes:?}");
        assert_eq!(l3.iter().filter(|p| p.name == "Convert audio").count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // ---- the one-time merge of "Add Additional Audio Track" and "Replace primary audio with WAV"

    fn old_audio_builtin(id: &str, kind: &str, name: &str) -> Preset {
        Preset { id: id.into(), name: name.into(), kind: kind.into(), description: String::new(), builtin: Some(id.into()), values: Value::Null, pinned: false, category: "Audio".into(), hidden: false }
    }
    fn mine(id: &str, name: &str, kind: &str, values: Value) -> Preset {
        Preset { id: id.into(), name: name.into(), kind: kind.into(), description: String::new(), builtin: None, values, pinned: false, category: String::new(), hidden: false }
    }
    /// A presets file as 1.5.0-test1 wrote it: both old audio built-ins, no `audio_track_merge`.
    fn audio_file(dir: &Path, edit: &dyn Fn(&mut Vec<Preset>)) -> PathBuf {
        let mut list: Vec<Preset> = factory_all().into_iter().filter(|p| p.id != ID_AUDIO_TRACK).collect();
        list.insert(4, old_audio_builtin("builtin-commentary", "commentary", "Add Additional Audio Track"));
        list.insert(6, old_audio_builtin("builtin-replace", "replace_audio", "Replace primary audio with WAV"));
        let known: Vec<String> = list.iter().filter(|p| p.builtin.is_some()).map(|p| p.id.clone()).collect();
        edit(&mut list);
        let mut v: Value = serde_json::from_str(&to_json(&list)).unwrap();
        let o = v.as_object_mut().unwrap();
        o.remove("audio_track_merge");
        o.insert("known_builtins".into(), serde_json::json!(known));
        std::fs::create_dir_all(dir).unwrap();
        let path = dir.join("presets.json");
        std::fs::write(&path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
        path
    }
    fn tmp() -> PathBuf {
        std::env::temp_dir().join(format!("pre_{}", crate::util::unique_id()))
    }

    #[test]
    fn the_two_audio_built_ins_become_one() {
        let dir = tmp();
        let path = audio_file(&dir, &|l| {
            for p in l.iter_mut() {
                match p.id.as_str() {
                    "builtin-commentary" => p.pinned = true,
                    "builtin-replace" => {
                        p.pinned = true;
                        p.category = "Voice stuff".into();
                    }
                    _ => {}
                }
            }
            l.push(mine("pk", "My commentary", "commentary", json!({"suffix": "_vo", "title": "Director", "bitrate_k": 160, "faststart": true})));
            l.push(mine("pr", "My dub", "replace_audio", json!({"suffix": "_dub", "audio": {"gain_db": 6.0, "bitrate_k": 128}})));
        });
        let (l, notes, moves) = load_detailed(&path, &differs_raw);
        assert!(notes.iter().any(|n| n.contains("now one preset") && n.contains("Add or Replace Audio Track") && n.contains("2 of your own")), "{notes:?}");
        assert!(l.iter().all(|p| p.kind != "commentary" && p.kind != "replace_audio" && p.builtin.as_deref() != Some("builtin-commentary") && p.builtin.as_deref() != Some("builtin-replace")));
        assert_eq!(l.iter().filter(|p| p.id == ID_AUDIO_TRACK).count(), 1);
        let b = l.iter().find(|p| p.id == ID_AUDIO_TRACK).unwrap();
        assert!(b.is_builtin() && b.pinned && !b.hidden && b.category == "Audio" && b.name == "Add or Replace Audio Track", "{b:?}");
        assert_eq!(l.iter().position(|p| p.id == ID_AUDIO_TRACK), Some(4), "in the place of the first old one");
        // a favorite "Replace primary audio" keeps doing what it did, as a favorite of your own
        let fav = l.iter().find(|p| p.name == "Replace audio track").unwrap();
        assert!(fav.pinned && !fav.is_builtin() && fav.kind == "audio_track" && fav.category == "Voice stuff");
        assert_eq!(fav.values, json!({"mode": "Replace"}));
        // your own presets of the old types
        let k = l.iter().find(|p| p.id == "pk").unwrap();
        assert_eq!((k.kind.as_str(), &k.values), ("audio_track", &json!({"suffix": "_vo", "title": "Director", "faststart": true, "audio": {"bitrate_k": 160}})));
        let r = l.iter().find(|p| p.id == "pr").unwrap();
        assert_eq!(r.values, json!({"mode": "Replace", "suffix": "_dub", "audio": {"gain_db": 6.0, "bitrate_k": 128}}));
        // what moved, so drafts and the last-used preset follow
        assert!(moves.contains(&AudioMove { old_id: "builtin-commentary".into(), new_id: ID_AUDIO_TRACK.into(), old_kind: "commentary" }));
        assert!(moves.contains(&AudioMove { old_id: "builtin-replace".into(), new_id: fav.id.clone(), old_kind: "replace_audio" }));
        assert!(moves.contains(&AudioMove { old_id: "pk".into(), new_id: "pk".into(), old_kind: "commentary" }));
        // saved by this version: the merge does not run again
        save_to(&path, &l).unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().contains("audio_track_merge"));
        let (l2, notes2, moves2) = load_detailed(&path, &differs_raw);
        assert!(moves2.is_empty() && !notes2.iter().any(|n| n.contains("now one preset")), "{notes2:?}");
        assert_eq!(l2.len(), l.len());
        assert_eq!(l2.iter().filter(|p| p.name == "Replace audio track").count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn audio_merge_keeps_hidden_and_does_not_invent_favorites() {
        // nothing pinned: no extra preset; one old built-in still visible: the new one is visible
        let dir = tmp();
        let path = audio_file(&dir, &|l| l.iter_mut().filter(|p| p.id == "builtin-commentary").for_each(|p| p.hidden = true));
        let (l, _) = load_from_with(&path, &differs_raw);
        let b = l.iter().find(|p| p.id == ID_AUDIO_TRACK).unwrap();
        assert!(!b.hidden && !b.pinned);
        assert!(l.iter().all(|p| p.builtin.is_some()), "no user presets were made: {:?}", l.iter().filter(|p| p.builtin.is_none()).map(|p| &p.name).collect::<Vec<_>>());
        std::fs::remove_dir_all(&dir).unwrap();
        // both hidden: stays hidden
        let path = audio_file(&dir, &|l| l.iter_mut().filter(|p| p.id.starts_with("builtin-comm") || p.id == "builtin-replace").for_each(|p| p.hidden = true));
        let (l, _) = load_from_with(&path, &differs_raw);
        assert!(l.iter().find(|p| p.id == ID_AUDIO_TRACK).unwrap().hidden);
        std::fs::remove_dir_all(&dir).unwrap();
        // both deleted in an older version (known, but missing from the file): the new one starts hidden
        let path = audio_file(&dir, &|l| l.retain(|p| p.builtin.as_deref() != Some("builtin-commentary") && p.builtin.as_deref() != Some("builtin-replace")));
        let (l, _) = load_from_with(&path, &differs_raw);
        assert!(l.iter().find(|p| p.id == ID_AUDIO_TRACK).unwrap().hidden);
        assert_eq!(l.iter().filter(|p| p.id == ID_AUDIO_TRACK).count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
        // only "Replace" is a favorite, in the folder the user picked: the favorite becomes your own preset
        let path = audio_file(&dir, &|l| l.iter_mut().filter(|p| p.id == "builtin-replace").for_each(|p| p.pinned = true));
        let (l, _) = load_from_with(&path, &differs_raw);
        assert!(!l.iter().find(|p| p.id == ID_AUDIO_TRACK).unwrap().pinned);
        assert_eq!(l.iter().filter(|p| p.pinned).count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn audio_merge_leaves_a_current_file_alone() {
        let mut l = factory_all();
        l.push(mine("pk", "Mine", "audio_track", json!({"mode": "Replace"})));
        let before = l.clone();
        let (notes, moves) = merge_audio_presets(&mut l, &[], AUDIO_MERGE_VERSION);
        assert!(notes.is_empty() && moves.is_empty() && l == before);
        // a fresh install has the merged built-in only
        assert!(BUILTINS.iter().all(|b| b.0 != "builtin-commentary" && b.0 != "builtin-replace") && BUILTINS.iter().any(|b| b.0 == ID_AUDIO_TRACK));
    }

    #[test]
    fn drafts_and_last_preset_follow_the_merge() {
        let moves = vec![
            AudioMove { old_id: "builtin-commentary".into(), new_id: ID_AUDIO_TRACK.into(), old_kind: "commentary" },
            AudioMove { old_id: "builtin-replace".into(), new_id: ID_AUDIO_TRACK.into(), old_kind: "replace_audio" },
            AudioMove { old_id: "pr".into(), new_id: "pr".into(), old_kind: "replace_audio" },
        ];
        let mut drafts: std::collections::BTreeMap<String, Value> = [
            ("builtin-commentary".to_string(), json!({"video": "/v.mp4", "commentary": "/c.wav", "title": "T", "bitrate_k": 128, "out_name": "o.mp4", "last_auto": "o.mp4", "suffix": "_x"})),
            ("builtin-replace".to_string(), json!({"video": "/other.mp4", "wav": "/w.wav"})),
            ("pr".to_string(), json!({"video": "/r.mp4", "wav": "/r.wav", "audio": {"gain_db": 3.0}})),
            ("builtin-reencode".to_string(), json!({"input": "/i.mkv"})),
        ]
        .into();
        let mut last = "builtin-replace".to_string();
        apply_audio_moves(&moves, &mut last, &mut drafts);
        assert_eq!(last, ID_AUDIO_TRACK);
        assert!(!drafts.contains_key("builtin-commentary") && !drafts.contains_key("builtin-replace"));
        assert_eq!(drafts[ID_AUDIO_TRACK], json!({"video": "/v.mp4", "audio_file": "/c.wav", "title": "T", "audio": {"bitrate_k": 128}, "out_name": "o.mp4", "last_auto": "o.mp4", "suffix": "_x"}), "the first one's state is kept");
        assert_eq!(drafts["pr"], json!({"mode": "Replace", "video": "/r.mp4", "audio_file": "/r.wav", "audio": {"gain_db": 3.0}}));
        assert_eq!(drafts["builtin-reencode"], json!({"input": "/i.mkv"}));
    }

    #[test]
    fn exported_presets_of_the_old_types_import_as_the_merged_type() {
        let a = mine("x", "Old keep", "commentary", json!({"title": "VO"}));
        let b = mine("y", "Old replace", "replace_audio", json!({"suffix": "_n"}));
        let (out, skipped) = prepare_import(&[], vec![a, b], &["audio_track"]);
        assert!(skipped.is_empty(), "{skipped:?}");
        assert_eq!((out[0].kind.as_str(), &out[0].values), ("audio_track", &json!({"title": "VO"})));
        assert_eq!(out[1].values, json!({"mode": "Replace", "suffix": "_n"}));
    }
}

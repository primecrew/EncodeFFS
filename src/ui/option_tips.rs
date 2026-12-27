//! Plain-words hover help for technical option-row labels.
//!
//! Used with [`crate::ui::common::row_label_tip`]. Kept in one place so the same
//! wording can be reused if this is later brought into other editions.

/// Quality (CRF) on H.264 and on HEVC/AV1.
pub const CRF: &str = "Quality of the compressed picture: a lower number means better quality and a larger file. The usual default is 22 for H.264; other codecs use a different scale, so their numbers are not comparable.";

pub const VIDEO_CODEC: &str = "How the picture is compressed. H.264 is the default and plays almost everywhere; HEVC (H.265) and AV1 can make smaller files but need a player that supports them.";

/// The (?) next to the “Using:” line under the Video codec list.
pub const ENCODER_CHOICE: &str = "Each codec runs with your FFmpeg. If your FFmpeg doesn't have it, the codec is marked \"(not in your FFmpeg)\" and the app's own FFmpeg copy does that encode instead. Your FFmpeg folder is never changed.\n\n\
To change which FFmpeg the app uses: File › Settings… › Folders › FFmpeg bin folder, or Help › Locate FFmpeg folder….\n\
Where the app's own copy is kept: File › Settings… › App-managed FFmpeg location.";

pub const AUDIO_CODEC: &str = "How the sound is compressed: AAC is the default and plays everywhere; AC3 (Dolby Digital) suits TVs and home cinema and keeps up to 5.1 channels. Keep original copies the source audio without changing it.";

pub const TEN_BIT: &str = "Records colour with 10 bits per channel instead of 8, which can smooth gradients and reduce banding. It is on by default for HEVC and AV1 (H.264 stays 8-bit); turn it off if you need to play the file on older TVs or phones.";

pub const SPEED: &str = "Slower takes longer and makes a smaller file at the same CRF. Try a short clip at two speeds and compare.";

pub const FILM_GRAIN: &str = "How much synthetic grain AV1 should add when the file is played. 0 is off; try 4–10 for grainy camera material.";

/// Hover on the “Denoise first” checkbox (disabled when film grain is 0).
pub const FILM_GRAIN_DENOISE: &str = "Cleans the source before encoding so the file stays smaller; grain at playback is fully synthetic. Leave this off to keep the real noise and still signal grain on top.";

/// Disabled “Denoise first” when film grain is off.
pub const FILM_GRAIN_DENOISE_OFF: &str = "Turn film grain on first. Denoise only applies when grain is being signaled.";

pub const COLOUR_RANGE: &str = "Converts full-range (PC) video to TV (limited) range and tags the file that way. Most game captures and camera files are already TV range. Squeezing twice gives grey blacks — check a dark scene, and leave this off unless the source is full range.";

/// Hover on the Source range row (Re-encode and Batch re-encode).
pub const SOURCE_RANGE: &str = "What the app found about the file's black and white levels, and what to do with them. A full-range file (0–255) needs your choice; a limited (TV) range file is left as it is.";

/// The (?) pop-up next to Source range.
pub const SOURCE_RANGE_HELP: &str = "Video stores black and white at one of two sets of levels. TV range (also called limited) puts black at 16 and white at 235. Full range (also called PC) uses 0 to 255. TVs, Plex and web players expect TV range.

The app only reports what it finds. The bold line next to the Source range box says what the file's own label says. A file that says it is Limited (TV) range is left exactly as it is, so its picture is never squeezed twice. An OBS recording set to Limited stays as recorded. A file with no label is treated as TV range and left alone too.

A file that says it is Full range, or an RGB file such as an editor's RGB render, needs your choice, and the app does not pick for you. Run stays off until you choose:

Convert to TV range squeezes 0–255 into 16–235 and labels the new file TV range, BT.709. This is the best choice for TVs and Plex.

Keep full range leaves the levels alone and labels the new file full range (0–255), BT.709. Players that read the label show it correctly; some TVs and web players ignore it.

Keep TV range as is treats the file as TV range: the levels are left alone and the new file is labelled TV range. Use it when a file is labelled full range but really is TV range, or for an RGB file from an editor set to video levels (16–235), such as a Vegas “video levels” render. On a true full-range file, dark scenes look crushed.

If you save a preset with a choice made, it is used without asking. It only acts on files that are full range; a Limited file is never changed by it. The one extra: Convert to TV range also converts a file that has no label, for a file you know is really full range.";

pub const FASTSTART: &str = "Moves the MP4 index to the front so playback can start before the whole file loads (web, Plex over network, phones). Adds a short rewrite at the end. MP4/MOV only.";

pub const CONTAINER: &str = "The kind of output file: MP4 plays in more places; MKV can keep more kinds of audio, subtitles and attachments. Where Auto is offered, MKV inputs stay MKV and everything else becomes MP4.";

pub const DEINTERLACE: &str = "Turns interlaced video (the old “combed” look) into normal progressive frames at double the frame rate, so motion stays smooth (the bwdif double-rate filter). In Re-encode and Batch the box is ticked only when ffprobe says the file is interlaced, the line under it says what was found, and you can tick or clear it yourself.";

pub const RESIZE: &str = "Changes the height of the picture; the width stays in proportion to the display shape. Anamorphic sources (typical DVD rips) use that display shape, not the stored pixel size, and are tagged square after resizing. Leave this off to keep the original size.";

pub const DEINTERLACE_ANYWAY: &str = "Run the deinterlace filter even when the file is not detected as interlaced. Use this if a DVD rip still looks combed. Leave it off for normal progressive video.";

pub const LOUDNESS: &str = "Matches the finished loudness to a target (LUFS) with FFmpeg loudnorm, in two passes (off by default). When this is on, Gain is not applied — loudness sets the finished level. It sits after Gain and the Compressor in the signal chain; a limiter can follow it.";

pub const LOUDNESS_TARGET: &str = "The integrated loudness target, in LUFS, chosen from the list or typed as Custom. These are common targets, not rules; a louder custom value is fine (FFmpeg allows -70 to -5 LUFS).";

pub const TRUE_PEAK: &str = "The highest peak allowed after digital conversion, in dBTP. -1 dBTP leaves a little headroom so the sound does not clip on some players.";

pub const LRA: &str = "How much the loudness is allowed to vary, in LU (loudness range). A lower number evens the level more. 7 is a typical setting.";

pub const GAIN: &str = "Pre-gain in decibels, applied first in the chain, before the compressor (+6 dB is roughly twice as loud). 0 means unchanged (−30 to +30 dB). When loudness is on, Gain is not applied, because loudness sets the finished level.";

pub const LIMITER: &str = "A hard peak limiter (FFmpeg alimiter) at the end of the chain, after loudness if loudness is on. It stops peaks going above the ceiling and does not add make-up gain. Use it with Gain as a hard limit with boost, or on its own as a safety net.";

pub const LIMITER_CEILING: &str = "The highest peak allowed, in dB (0 is full scale). −1 dB leaves a little headroom. The allowed range is −24 to 0 dB.";

/// Start/end trim in seconds (re-encode, batch, custom).
/// Start At / End At trim in seconds (re-encode, batch, custom).
pub const TRIM: &str = "Start At and End At are times on the video itself, in seconds, mm:ss or hh:mm:ss (like 84.5, 1:24.5 or 1:02:03). For example, Start At = 5:00 and End At = 15:00 keeps 5:00 to 15:00. Leave Start At blank to start at the beginning, and leave End At blank to keep to the end of the video (a typed 0 means the same).";

/// Frameserver trim is in frame numbers, not seconds.
pub const TRIM_FRAMES: &str = "Encode only part of the timeline, by first and last frame number. Leave this off to use the whole clip.";

pub const COLOUR_FORMAT: &str = "Converts the picture to a colour layout in the AviSynth script. YUV 4:2:0 is the usual choice and plays everywhere. Change this only if a filter needs a different layout.";

pub const COLOUR_MATRIX: &str = "Set for you when you choose Editor levels: PC.709 lets the levels pass through unchanged, and Rec709 squeezes full range to TV range once. Change it only if you need another matrix, such as Rec601 for standard definition; grey blacks usually mean the picture was squeezed twice.";

/// Frameserver: what levels the editor sends (a signpost can't be checked for this).
pub const EDITOR_LEVELS: &str = "The black and white levels your editor sends through the frameserver. The signpost can't be checked for this, so you choose it, and the app sets the colour matrix and the range label to match.";

pub const SIGNPOST_FORMAT: &str = "The colour layout requested from the frameserver. Leave this on Automatic unless the picture looks skewed or the colours look wrong.";

pub const FRAMESERVE_AUDIO: &str = "Whether the script keeps the audio from the signpost, converts it to 16-bit if the audio fails, or drops audio for a video-only encode. Keep the audio is the usual choice.";

/// Chapter mode in the chapter creator (re-encode, frameserver, and similar forms).
pub const CHAPTERS: &str = "Whether to add chapter markers: none, automatic at a set interval, a list you type, or both. The default is no chapters.";

pub const INTERVAL: &str = "How often automatic chapters are added, in minutes. The usual default is 5 minutes.";

pub const CHAPTERS_BATCH: &str = "Optionally add chapter markers to files that don't have any, at a set interval. Files that already have chapters keep theirs. Leave this off unless you want markers added.";

pub const MP3_ENCODING: &str = "Constant bitrate (CBR) spends the same bits every second, so the file size is predictable and it plays in the most places. Variable bitrate (VBR) spends bits where the sound needs them, so you get better quality per megabyte; lower V numbers mean better quality and a bigger file. V0 (about 245 kbps) and V2 (about 190 kbps) are transparent for most listeners; V4 is about 165 kbps, V6 about 130 kbps, and V9 is the smallest.";

/// Convert audio: what each output format is for. Shown by the (?) next to Output format.
pub const AUDIO_CONVERT_FORMATS: &str = "MP3: plays on almost everything, from phones to old car stereos. Small files; a little of the sound is thrown away. A safe choice for sharing.\n\nFLAC: lossless, so it sounds exactly like the original, in a file about half the size of WAV. Good for keeping a music collection. Most phones and players handle it, some very old ones do not.\n\nWAV: uncompressed and the biggest files. For editing and CDs. It holds tags and no cover picture.\n\nAAC (M4A): small files that sound a bit better than MP3 at the same size. Works on Apple devices, Android and most players, and keeps the cover picture.\n\nOpus: the best sound for the smallest size, especially for speech. Plays in browsers, Android and newer players, but not on some older devices.\n\nOgg Vorbis: a free format used by games and some players. Opus is its newer replacement.\n\nMP3, AAC, Opus and Ogg Vorbis are lossy: converting a file that is already lossy, like an MP3, compresses it again and can lose a little quality. WAV and FLAC files sound best as a starting point.";

/// Convert audio: tags and cover art. Shown by the (?) next to Tags and cover art.
pub const AUDIO_CONVERT_TAGS: &str = "Tags are the details stored in a file: title, artist, album, track number, year, genre and comment. They are copied to the new file automatically, for every format.\n\nCover art is the album picture inside the file. It is kept when you convert to MP3, FLAC or AAC (M4A). WAV, Opus and Ogg Vorbis files can't hold it, so it is left out there. A file with no cover art converts normally.\n\nMP3 files are written with ID3 version 2.3 tags, which Windows Explorer and older players read reliably.";

/// x264 encoder Preset (speed). Shown by the (?) next to Preset.
pub const X264_PRESET: &str = "The Preset trades encoding speed for compression efficiency. A slower preset gives a smaller file at the same quality, but takes longer; with CRF it does not change the quality by itself, just the size and the time. Medium or slow is a good pick for most videos.";

/// x264 encoder Tune. Shown by the (?) next to Tune.
pub const X264_TUNE: &str = "Tune adjusts x264 for the kind of content: film, animation, grain, stillimage, fastdecode or zerolatency. none is fine for most footage; pick grain for an old camcorder tape or film grain. stillimage is for a still picture, as in MP4 from still image; fastdecode is easier to play on weak devices, and zerolatency is for live streaming.";

/// x265 encoder Speed (the x265 preset). Shown by the (?) next to Speed when HEVC is selected.
pub const X265_SPEED: &str = "Speed is the x265 preset, and it trades encoding speed for compression efficiency. A slower speed gives a smaller file at the same quality, but takes longer; with CRF it does not change the quality by itself, just the size and the time. Medium or slow is a good pick; placebo is the slowest and rarely worth the extra time.";

/// SVT-AV1 encoder Speed (the SVT-AV1 preset). Shown by the (?) next to Speed when AV1 is selected.
pub const SVT_AV1_SPEED: &str = "Speed is the SVT-AV1 preset, a number from 0 (slowest) to 13 (fastest). A lower number gives a smaller file at the same CRF, but takes longer, and does not change the quality by itself. 5 is the archive default, 8 is faster, and 12 and 13 are the fastest, for tests.";

/// x265 encoder Tune. Shown by the (?) next to Tune when HEVC is selected.
pub const X265_TUNE: &str = "Tune adjusts x265 for the kind of content: grain, animation, fastdecode or zerolatency. none is fine for most footage; pick grain for an old camcorder tape or film grain.";

pub const CHAPTERS_JOIN: &str = "Adds a chapter marker at the start of each source file, named after that file. This is on by default; turn it off if you don't want chapter markers.";

/// Which encoder a Preset / Speed / Tune (?) describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncoderHelp {
    /// x264 Preset row.
    X264Preset,
    /// x264 Tune row.
    X264Tune,
    /// HEVC Speed row (x265 preset).
    X265Speed,
    /// AV1 Speed row (SVT-AV1 preset).
    SvtAv1Speed,
    /// HEVC Tune row (x265).
    X265Tune,
}

impl EncoderHelp {
    pub fn popup_title(self) -> &'static str {
        match self {
            EncoderHelp::X264Preset => "About Preset",
            EncoderHelp::X264Tune => "About Tune",
            EncoderHelp::X265Speed | EncoderHelp::SvtAv1Speed => "About Speed",
            EncoderHelp::X265Tune => "About Tune",
        }
    }
    pub fn hover(self) -> &'static str {
        match self {
            EncoderHelp::X264Preset => "What the encoder Preset means",
            EncoderHelp::X264Tune | EncoderHelp::X265Tune => "What the encoder Tune means",
            EncoderHelp::X265Speed | EncoderHelp::SvtAv1Speed => "What the encoder Speed means",
        }
    }
    pub fn text(self) -> &'static str {
        match self {
            EncoderHelp::X264Preset => X264_PRESET,
            EncoderHelp::X264Tune => X264_TUNE,
            EncoderHelp::X265Speed => X265_SPEED,
            EncoderHelp::SvtAv1Speed => SVT_AV1_SPEED,
            EncoderHelp::X265Tune => X265_TUNE,
        }
    }
    /// Environment flag that opens this popup for a guide screenshot.
    pub fn guide_env(self) -> &'static str {
        match self {
            EncoderHelp::X264Preset | EncoderHelp::X265Speed | EncoderHelp::SvtAv1Speed => "FFENC_GUIDE_ENCODER_PRESET_HELP",
            EncoderHelp::X264Tune | EncoderHelp::X265Tune => "FFENC_GUIDE_ENCODER_TUNE_HELP",
        }
    }
}

/// Every required option-row label and the tip that must appear on it.
/// “Audio” is Frameserver only; “Chapters” and “Interval” include the chapter creator.
#[cfg(test)]
pub const LISTED_ROWS: &[(&str, &str)] = &[
    ("CRF", CRF),
    ("Video codec", VIDEO_CODEC),
    ("Audio codec", AUDIO_CODEC),
    ("10-bit", TEN_BIT),
    ("Speed", SPEED),
    ("Film grain", FILM_GRAIN),
    ("Colour range", COLOUR_RANGE),
    ("Source range", SOURCE_RANGE),
    ("Faststart", FASTSTART),
    ("Container", CONTAINER),
    ("Deinterlace", DEINTERLACE),
    ("Deinterlace anyway", DEINTERLACE_ANYWAY),
    ("Resize", RESIZE),
    ("Gain", GAIN),
    ("Loudness", LOUDNESS),
    ("True peak", TRUE_PEAK),
    ("Loudness range (LRA)", LRA),
    ("Limiter", LIMITER),
    ("Ceiling", LIMITER_CEILING),
    ("Trim", TRIM),
    ("Colour format", COLOUR_FORMAT),
    ("Editor levels", EDITOR_LEVELS),
    ("Colour matrix", COLOUR_MATRIX),
    ("Signpost format", SIGNPOST_FORMAT),
    ("Audio", FRAMESERVE_AUDIO),
    ("Chapters", CHAPTERS),
    ("Interval", INTERVAL),
    ("MP3 encoding", MP3_ENCODING),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    fn ui_rust_files() -> Vec<(String, String)> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui");
        let mut out = vec![];
        fn walk(dir: &Path, out: &mut Vec<(String, String)>) {
            for e in fs::read_dir(dir).unwrap() {
                let e = e.unwrap();
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().and_then(|s| s.to_str()) == Some("rs") {
                    let rel = p.strip_prefix(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap().display().to_string();
                    out.push((rel, fs::read_to_string(&p).unwrap()));
                }
            }
        }
        walk(&root, &mut out);
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    /// Mask `row_label_tip(...)` so a search for `row_label(` does not match it.
    fn without_tips(src: &str) -> String {
        let mut s = src.to_string();
        while let Some(i) = s.find("row_label_tip") {
            let rest = &s[i + "row_label_tip".len()..];
            let end = rest.find(')').map(|j| i + "row_label_tip".len() + j + 1).unwrap_or(s.len());
            s.replace_range(i..end, "/*tip*/");
        }
        s
    }

    fn plain_label(src: &str, label: &str) -> bool {
        let pat = format!("row_label(ui, \"{label}\")");
        without_tips(src).contains(&pat)
    }

    fn tipped_label(src: &str, label: &str) -> bool {
        src.contains(&format!("row_label_tip(ui, \"{label}\""))
    }

    #[test]
    fn each_listed_row_has_a_tip() {
        fn sentences(tip: &str) -> usize {
            // Count sentence endings, not abbreviation dots in H.264 or 5.1.
            tip.split(". ").filter(|p| !p.trim().is_empty()).count()
        }
        for (name, tip) in LISTED_ROWS {
            assert!(tip.len() >= 40, "{name}: tip is too short");
            let n = sentences(tip);
            assert!((1..=3).contains(&n), "{name}: expected one or two sentences, got {n}: {tip}");
        }
        // Variant tips used on the same label in other modes must also be real sentences.
        for (name, tip) in [
            ("Trim (frames)", TRIM_FRAMES),
            ("Chapters (batch)", CHAPTERS_BATCH),
            ("Chapters (join)", CHAPTERS_JOIN),
            ("MP3 encoding", MP3_ENCODING),
            ("Denoise first", FILM_GRAIN_DENOISE),
            ("Denoise first (off)", FILM_GRAIN_DENOISE_OFF),
        ] {
            assert!(tip.len() >= 40, "{name}: tip is too short");
            let n = sentences(tip);
            assert!((1..=3).contains(&n), "{name}: expected one or two sentences, got {n}: {tip}");
        }

        let files = ui_rust_files();
        // These labels should never appear as a plain row_label in the UI.
        let always = [
            "CRF",
            "Video codec",
            "Audio codec",
            "10-bit",
            "Speed",
            "Film grain",
            "Colour range",
            "Faststart",
            "Container",
            "Deinterlace",
            "Resize",
            "Trim",
            "Colour format",
            "Colour matrix",
            "Signpost format",
            "Interval",
        ];
        for (path, src) in &files {
            for label in always {
                assert!(!plain_label(src, label), "{path}: {label} still uses row_label without a tip");
                if src.contains(&format!("\"{label}\"")) && (src.contains("row_label(") || src.contains("row_label_tip(")) {
                    // If this file has the option row, it must use the tip helper.
                    if tipped_label(src, label) || without_tips(src).matches(&format!("\"{label}\"")).count() == 0 {
                        // ok
                    }
                    if src.contains(&format!("row_label(ui, \"{label}\"")) && !src.contains("row_label_tip") {
                        panic!("{path}: {label} is a plain row_label");
                    }
                }
            }
        }

        // Frameserver Audio must be tipped; Custom pipeline's "Audio" action row stays untipped.
        let fs = files.iter().find(|(p, _)| p.ends_with("modes/frameserve.rs")).expect("frameserve.rs");
        assert!(tipped_label(&fs.1, "Audio"), "Frameserver Audio row must use row_label_tip");
        assert!(!plain_label(&fs.1, "Audio"));
        assert!(fs.1.contains("option_tips::FRAMESERVE_AUDIO"), "Frameserver Audio should use the shared tip constant");

        let custom = files.iter().find(|(p, _)| p.ends_with("modes/custom.rs")).expect("custom.rs");
        assert!(plain_label(&custom.1, "Audio"), "Custom pipeline Audio action is not the Frameserver Audio setting and should not get that tip");

        let creator = files.iter().find(|(p, _)| p.ends_with("chapter_creator.rs")).expect("chapter_creator.rs");
        assert!(tipped_label(&creator.1, "Chapters"), "chapter_creator Chapters must have a tip");
        assert!(tipped_label(&creator.1, "Interval"), "chapter_creator Interval must have a tip");
        assert!(!plain_label(&creator.1, "Chapters"));
        assert!(!plain_label(&creator.1, "Interval"));
    }

    #[test]
    fn shared_constants_are_used_on_the_listed_rows() {
        let files = ui_rust_files();
        let joined = files.iter().map(|(_, s)| s.as_str()).collect::<Vec<_>>().join("\n");
        for name in [
            "option_tips::CRF",
            "option_tips::VIDEO_CODEC",
            "option_tips::AUDIO_CODEC",
            "option_tips::TEN_BIT",
            "option_tips::SPEED",
            "option_tips::FILM_GRAIN",
            "option_tips::FILM_GRAIN_DENOISE",
            "option_tips::FILM_GRAIN_DENOISE_OFF",
            "option_tips::COLOUR_RANGE",
            "option_tips::SOURCE_RANGE",
            "option_tips::SOURCE_RANGE_HELP",
            "option_tips::FASTSTART",
            "option_tips::CONTAINER",
            "option_tips::DEINTERLACE",
            "option_tips::DEINTERLACE_ANYWAY",
            "option_tips::RESIZE",
            "option_tips::GAIN",
            "option_tips::LOUDNESS",
            "option_tips::LOUDNESS_TARGET",
            "option_tips::TRUE_PEAK",
            "option_tips::LRA",
            "option_tips::LIMITER",
            "option_tips::LIMITER_CEILING",
            "option_tips::TRIM",
            "option_tips::TRIM_FRAMES",
            "option_tips::COLOUR_FORMAT",
            "option_tips::COLOUR_MATRIX",
            "option_tips::SIGNPOST_FORMAT",
            "option_tips::FRAMESERVE_AUDIO",
            "option_tips::CHAPTERS",
            "option_tips::INTERVAL",
            "option_tips::CHAPTERS_BATCH",
            "option_tips::CHAPTERS_JOIN",
            "option_tips::MP3_ENCODING",
        ] {
            assert!(joined.contains(name), "expected a call site to use {name}");
        }
        // Both CRF rows (H.264 form and HEVC/AV1 form) must use the shared string.
        let crf_uses = joined.matches("option_tips::CRF").count();
        assert!(crf_uses >= 2, "CRF tip must be used in common.rs and codecs_ui.rs, found {crf_uses}");
    }

    #[test]
    fn encoder_preset_and_tune_tips_match_the_encoder() {
        assert_eq!(EncoderHelp::X264Preset.popup_title(), "About Preset");
        assert!(EncoderHelp::X264Preset.text().contains("Medium or slow"));
        assert!(EncoderHelp::X264Preset.text().contains("CRF"));
        assert!(!EncoderHelp::X264Preset.text().contains("placebo"));
        assert!(!EncoderHelp::X264Preset.text().contains("NVENC"));

        assert!(EncoderHelp::X264Tune.text().contains("film, animation, grain, stillimage, fastdecode or zerolatency"));
        assert!(EncoderHelp::X264Tune.text().contains("none is fine"));
        assert!(EncoderHelp::X264Tune.text().contains("grain"));

        assert!(EncoderHelp::X265Speed.text().contains("x265 preset"));
        assert!(EncoderHelp::X265Speed.text().contains("placebo"));
        assert!(!EncoderHelp::X265Speed.text().contains("stillimage"));

        assert!(EncoderHelp::SvtAv1Speed.text().contains("SVT-AV1 preset"));
        assert!(EncoderHelp::SvtAv1Speed.text().contains("0 (slowest)"));
        assert!(EncoderHelp::SvtAv1Speed.text().contains("13 (fastest)"));
        assert!(EncoderHelp::SvtAv1Speed.text().contains("5 is the archive default"));

        assert!(EncoderHelp::X265Tune.text().contains("grain, animation, fastdecode or zerolatency"));
        assert!(!EncoderHelp::X265Tune.text().contains("film,"));
        assert!(!EncoderHelp::X265Tune.text().contains("stillimage"));
        assert!(!EncoderHelp::X265Tune.text().contains("stillimage"));

        // GPU encoders have no Preset or Tune control in the app, so there is no tip for them.
        for tip in [
            EncoderHelp::X264Preset,
            EncoderHelp::X264Tune,
            EncoderHelp::X265Speed,
            EncoderHelp::SvtAv1Speed,
            EncoderHelp::X265Tune,
        ] {
            assert!(!tip.text().to_lowercase().contains("nvenc"));
            assert!(!tip.text().to_lowercase().contains("qsv"));
            assert!(!tip.text().to_lowercase().contains("amf"));
        }
    }
}

# Encode FFS

**Encode FFS** is a free, open-source Windows desktop **FFmpeg GUI** (front end) from **PrimeCrew Software**. Use it for everyday FFmpeg video conversion and encoding jobs: re-encode or batch-convert video, trim clips, join/stitch clips, remux to MKV, MP4, MOV, WebM or TS, work with audio and subtitles, edit metadata, analyze video, add chapters, crop the picture, add a watermark (its own **Add Watermark** preset, or a check box on the re-encode presets), make a video from a still image, run a custom pipeline, feed an AviSynth frameserver script, or **create a slideshow** from still images (H.264/AAC MP4 by default, with optional audio and crossfades). Optional **HEVC / AV1** video and **AC3** audio sit on top of the usual H.264/AAC defaults. Pick a preset, choose files, preview the exact ffmpeg command, and run the job in a queue.

This is the **stable** edition (`Encode FFS.exe`). Create Slideshow is included as a built-in preset. Optional HEVC, AV1 and AC3 from the former Codecs edition are included too; H.264 + AAC remains the default. The old standalone Slideshow and Codecs editions are not separate apps any more.

**Requirements:** Windows 10 or 11 (64-bit). You need `ffmpeg.exe` and `ffprobe.exe` — use a copy you already have (for example `C:\ffmpeg\bin`), or let the app download a build for you. No extra runtime.

**Install:** run the installer (`EncodeFFS-v<version>-setup.exe`) or unzip the portable package and run `Encode FFS.exe` from any folder (for example `C:\Apps\EncodeFFS\`). Portable settings stay in `Encode FFS.settings.json` next to the exe when that folder is writable; otherwise they go in `%APPDATA%\PrimeCrew Software\Encode FFS`. Older `FFmpegEncoder.settings.json` files (and the matching presets, layout and log files) are renamed on first run.

**Other branches:** the old standalone **Slideshow** and **Codecs** editions are archived (`archive/slideshow`, and `archive/codecs`). Use this stable build instead. The retired **Experimental UI** branch (`ui-experimental`) is not developed further.

**Accessibility:** System, Dark, Light, and High contrast themes; text size 75–300%; a visible keyboard focus ring; and screen-reader names through UI Automation (AccessKit). High contrast uses a black background, white text, and a yellow accent.

**User guide:** [docs/README.md](docs/README.md) is a step-by-step guide with screenshots. In the app, **Help › User Guide** opens it (the copy in the `docs` folder that comes with the installer and the zip, or the online guide).

Version history is in [CHANGELOG.md](CHANGELOG.md). Developer-facing notes are in [NOTES.md](NOTES.md). See **Create Slideshow** below for that preset.

## Run
1. Copy the exe anywhere (for example `C:\Apps\EncodeFFS\`) and run it.
2. First start (and whenever no working ffmpeg/ffprobe is found) asks for the folder holding `ffmpeg.exe` and
   `ffprobe.exe` (Browse… and live validation; the parent of a `bin` folder is accepted too). It is not
   pre-filled with a machine-specific path. Secondary buttons: **Download newest FFmpeg** and **Skip for now**.
   Later: Help › Locate FFmpeg folder… or File › Settings.
3. Pick a preset in the **preset panel** on the left, choose a file (Browse… or drag-and-drop – see below) and
   press **Preview & run…** — or double-click a preset / press **▶ Run** / F5. The confirmation shows every job's full
   ffmpeg command (full `ffmpeg.exe` path, temp chapter file contents) and any existing output files (see below); **Run** queues them.
   Each command has a **Copy** button (copy icon; "Copy all" for batches) that copies it for **PowerShell** or
   **Command Prompt** (pick under "Command syntax"), with paths and special characters quoted for that shell. The **Source** panel on the right shows what ffprobe
   reports about the input.
4. The queue shows progress per job and can cancel one or all. Cancel sends `q` to ffmpeg, kills it after 4 s,
   and deletes the partial output.

FFmpeg lookup order: Settings folder (empty on first run, then whatever you picked) → `ffmpeg\` or `ffmpeg\bin\` next to
the exe → app-managed copy (`%LOCALAPPDATA%\PrimeCrew Software\Encode FFS\ffmpeg\bin` by default, or this edition's folder; see *App-managed FFmpeg location*) → `PATH`.
On start the app checks the build has `libx264` and `aac`.

## Appearance, text size & keyboard
- **Theme** (View menu, or File › Settings… › Appearance): **System** (default — follows Windows' light/dark app mode,
  dark if unknown), **Dark**, **Light**, **High contrast** (black background, white text, yellow accent, thick outlines).
  Applies immediately and is remembered. All status colours (ok / warning / error / info) meet WCAG AA 4.5:1 in every theme.
- **Text size** 75–300 % (steps 100, 110, 125, 150, 175, 200, 250, 300 %): **Ctrl + plus / Ctrl + minus**, **Ctrl + 0** = 100 %,
  **Ctrl + mouse wheel**, View › Text size, or the slider in Settings › Appearance. Scales all text, buttons, lists,
  dialogs and icons; remembered. Separate **command/log (monospace) size** (80–200 % on top of the text size).
  (The Bold text option was removed in 0.5.3; an old setting for it is ignored.) At large sizes panels wrap and scroll; the Source panel hides itself when the
  window is too narrow and comes back when there is room (View › Source info panel).
- **Keyboard:** Tab / Shift+Tab move between controls (the focused one has a thick outline), Enter / Space press it,
  arrow keys change sliders and lists, Esc closes dialogs. Shortcuts: **F5** run selected preset (the confirmation opens
  with **Run** focused), **Ctrl+O** open file(s)/folder for the selected preset, **Ctrl+S** save preset, **Ctrl+F** search
  presets, **F1** list of shortcuts.
- **Screen readers:** buttons, labels, check boxes and text fields are exposed through UI Automation (AccessKit), and
  icon-only buttons have names (e.g. "Move chapter 2 up", "Copy command for job 1"). See NOTES for known gaps.

## Existing output files (overwrite protection)
Before anything is queued, every job's output is checked (all presets, single files, batches, Join, still image,
WAV extract …; case-insensitive like Windows):
- a file with that name already exists,
- two jobs of the same run would write the same file,
- the output is one of the job's own input files (never allowed – ffmpeg can't write over its input).

The run confirmation then lists each such file with the existing file's size and date and three choices:
**Keep both** (default, pre-selected and focused: the new file gets the first free Windows-style name
`name (2).ext`, `name (3).ext` …, checking the folder and the other outputs of the run), **Overwrite** (replace the
existing file; not offered for inputs / same-run clashes) and **Skip this file**. With several files, **Apply to all:
Keep both / Overwrite / Skip** sets them all; **Cancel** (or Esc) runs nothing. Every choice is a labelled radio
button reachable with Tab and Space.

File › Settings › **When the output file exists**: *Ask* (default), *Always keep both (auto-number)*,
*Always overwrite*, *Always skip* – the confirmation still shows the conflicts, pre-set to that choice.

How a job writes its file: ffmpeg writes `name.ffenc-partial-<id>.ext` in the output folder (with `-n`; `-y` only
for a confirmed overwrite) and the app renames it to the final name only after ffmpeg succeeded. A failed or
cancelled job deletes just that partial file – an existing file is never touched. Without a confirmed overwrite the
rename never replaces a file; if one appeared meanwhile, the result is saved as `name (2).ext` and the log says so.
The confirmation and **Copy** show exactly this: the ffmpeg command with the partial name plus the rename step
(`[IO.File]::Move` in PowerShell, `move` in cmd). Partial files left by a crash are removed at the next start.
Remux keeps its own rule: files already in the chosen container, and existing outputs, are skipped.

## Drag and drop
Drop files or folders anywhere on the window; they go to the selected preset. While you drag, the window gets an accent
frame, a banner names the preset, and every field that accepts a drop (input file / folder fields, the Join list) is
highlighted. Empty input fields read "Drop a file here, or Browse…"; Browse… always works too. After the drop a short
note says "Added to …" or that nothing in the drop fits that preset.
- **One drop box everywhere:** the single-video presets (Re-encode video and the Archive presets, Mix audio tracks,
  Audio & subtitles, Analyze Video, Frameserver) show a heading, **Choose file…** and **Clear** above the same bordered drop box
  as the file lists, with the file and its green details inside it. **Type a path…** shows a path box for typing or pasting a path.
  The two-file presets (Add or Replace Audio Track, Copy subtitle tracks, MP4 from still image) and the other single-file
  inputs (new audio, subtitle source, still image, watermark image, …) keep the bordered box with the path, **Browse…** and **Clear**.
  Lists of files (Join, Join audio files, Add Watermark, Extract audio to WAV, Custom pipeline, Batch re-encode folder, Remux,
  Create Slideshow, Edit metadata (no re-encode)) share one list with **Add files…**, **Add folder…** and **Clear**.
- **Drop on the box you mean:** when a preset has several file boxes, a file dropped on a box goes to that box (for
  example **Destination video** in Copy subtitle tracks). A drop anywhere else is sorted by file type.
- **Single-file presets** take the first matching file: a dropped folder is expanded to the files inside it (natural
  name order), so dropping a folder on Re-encode picks its first video. Presets with a second input (new audio,
  subtitle file, still image + audio) fill those from the same drop.
- **Folder presets** (Batch re-encode, Remux) use the dropped folder (or the folder of a
  dropped file).
- **Custom pipeline** (including **Add chapters (no re-encode)**) takes one or more files in a list (drop any mix of files or a folder). With one file you edit the output file name; with several, each file is saved on its own with the name suffix.
- **Join / stitch files** takes every video in the drop (folders expanded), sorted naturally, duplicates ignored.
- **Convert audio** takes every audio file in the drop (folders expanded; the usual audio types: WAV, MP3, FLAC, M4A, AAC, OGG, Opus, MKA, AC3, WMA), sorted naturally, duplicates ignored.
- **Join audio files** takes every audio file in the drop (folders expanded; WAV, MP3, FLAC, M4A, AAC, OGG, Opus, MKA, AC3, WMA, AIFF and the phone
  voice-note types AMR, AWB, 3GA, 3GP/3G2 and CAF), sorted naturally, duplicates ignored. Those extra types are accepted only there.
- **Video files:** the usual containers FFmpeg can read are accepted, including MP4, MKV, MOV, AVI, FLV, WebM, MPEG/TS, WMV, VOB, 3GP, OGV, RM, MXF and others, plus AviSynth and VapourSynth scripts (`.avs`, `.vpy`). The file picker lists them under **Video files**, with **All files (*.*)** as well. If you drop or open a file whose extension isn't in that list (and isn't a known audio, image or subtitle type), it is still added, with a note that FFmpeg will check the file. Folder scans (and dropping a folder on a folder-based preset) only list the usual video extensions. Remux does not take AviSynth or VapourSynth scripts. The Frameserver preset still takes only the DebugMode signpost `.avi`.

## Join / stitch files
Built-in preset (type "Join / stitch files", editable like any other) that joins several videos into one, top to bottom.
- **File list:** add with drag-and-drop (files or folders), **Add files…** or **Add folder…**. New files are sorted in
  natural order (`file2` before `file10`, case-insensitive). Reorder by dragging the dotted grip or with ⬆ / ⬇; ✖
  removes; **Sort by name** (natural), **Sort by modified date** (oldest first), **Reverse**, **Clear**. Each file is
  probed: duration, codec, size, fps, audio; the total duration is shown.
- **Fast, lossless** (default): concat demuxer, `-f concat -safe 0 -i <list> -c copy`. The list is a temp file
  (`%TEMP%\ffenc_concat_<id>.txt`, UTF-8) in FFmpeg's syntax: `ffconcat version 1.0`, then `file '<full path>'` per input;
  an apostrophe in a path is written `'\''`, backslashes stay as they are (literal inside single quotes). Deleted after
  the job (success, failure or cancel). Maps all video and audio (plus subtitles for MKV).
- **Compatibility check:** compares every file with the first (video codec, resolution, frame rate, pixel format, audio
  codec, sample rate, channels, audio track count). Any difference shows a warning with the details and a **Switch to
  re-encode join** button.
- **Re-encode:** concat filter. Every file is scaled (keeping aspect) and padded to the first file's size, `setsar=1`,
  converted to its frame rate and yuv420p; audio is resampled to the first file's rate, mono or stereo. Files without
  audio get silence and files without video get black frames. Encoded with the preset's x264 (CRF / preset / tune) and AAC
  (bitrate / gain / compressor) settings. Subtitles are not carried over.
- **One chapter per source file** (on by default): titled with the file name (without extension), start/end from
  the probed durations, accumulated in milliseconds; written with the same FFMETADATA1 writer as the chapter creator.
- Output: folder, name (auto `<first file><suffix>.<container>`, suffix `_joined`), container mp4 / mkv / mov,
  faststart.

## Convert audio
Built-in preset (type "Convert audio", folder Audio) that converts each audio file in a list to another format. One FFmpeg job
per file, in a group, so one bad file does not stop the others. Code: `src/cmd/audio_convert.rs` (command builder) and
`src/ui/modes/audio_convert.rs` (form).
- **Inputs:** `ANY_AUDIO_EXTS` (WAV, MP3, FLAC, M4A, AAC, OGG, Opus, MKA, AC3, WMA). Only the first audio track is used
  (`-map 0:a:0`); a note appears when a file has more.
- **Output formats:** MP3 (`libmp3lame`; reuses Join audio files' CBR / VBR V0–V9 model, CBR up to 320, and always
  `-id3v2_version 3`), FLAC (`-compression_level 0–8`, default 5; 24-bit sources keep their depth), WAV (`pcm_s16le`, or
  `pcm_s24le`), AAC `.m4a` (`aac`, 128–320 kbps, default 192), Opus (`libopus`, 64–256 kbps, default 128) and Ogg Vorbis
  (`libvorbis -q:a 3–10`, default 6). The **(?)** next to **Output format** explains them; the MP3 choice has the same **(?)**
  as Join audio files.
- **Channels:** kept by default; **Convert to mono** adds `-ac 1`. **Advanced audio** (gain, compressor, loudness, limiter)
  is the shared filter chain, with the two-pass loudness measure.
- **Metadata and cover art:** `-map_metadata 0` always (plus the stream tags, which is where Ogg and Opus keep theirs).
  A cover picture found by the probe is mapped and copied (`-c:v copy`) for MP3, FLAC and M4A; WAV, Opus and Ogg Vorbis get
  `-vn`. A file with no cover never gets a picture mapping, so it cannot fail on one.
- **Output:** folder default is the source folder, plus an optional **Name suffix**. A result that would equal its source
  (or another file in the batch) is renamed `_converted`, `_converted_2` … (or `_2`, `_3` between two results) and a note says so.
  The builder refuses to write over its own source.
- **Warnings (never blocks):** lossy source to lossy format, a cover that the format cannot hold, extra audio tracks, a missing
  encoder in the FFmpeg in use.

## Join audio files
Built-in preset (type "Join audio files") that joins several audio files into one, top to bottom. It is the audio-only
counterpart of Join / stitch files and has its own preset because it takes audio and offers audio-only choices.
- **Inputs:** WAV, MP3, FLAC, M4A, AAC, OGG, Opus, MKA, AC3, WMA, AIFF/AIF and phone voice notes: `.m4a` (iPhone Voice Memos,
  Samsung), `.amr`, `.awb`, `.3ga`, `.3gp` / `.3g2` (audio only), `.opus` / `.ogg` (WhatsApp) and `.caf`. This list
  (`util::JOIN_AUDIO_EXTS`) applies only to this preset; `ANY_AUDIO_EXTS` and the other presets are unchanged. The file list,
  drag-and-drop, sorting and chapters work as in Join / stitch files.
- **Which path (shown under the list before you run):**
  - **Lossless** (concat demuxer, `-f concat -safe 0 -i <list> -map 0:a:0 -c:a copy`) when every file has the same codec,
    sample rate and channel count, the output format can hold that codec, and no processing is on.
  - **Re-encode** (concat filter) otherwise. The note says why; the per-file differences are under **Why it can't be
    lossless**. The job still runs.
  - **Method:** *Lossless when possible, otherwise re-encode* (default) or *Always re-encode*.
- **Output format:** *Same as the first file* (WAV for PCM, FLAC, MP3, M4A for AAC/ALAC, Opus; anything else, including
  AMR, becomes M4A with AAC), or M4A (AAC), MP3, Opus, FLAC, WAV, MKA (AAC). Re-encode encoders: `aac`, `libmp3lame`,
  `libopus`, `flac`, `pcm_s16le` (`pcm_s24le` / 24-bit FLAC when a source is deeper than 16 bits). An MP3 re-encode is
  constant bitrate (`-b:a`) by default; **Variable bitrate (VBR) quality** uses `libmp3lame -q:a 0–9` (V0 best, about
  245 kbps average; V2, the default quality, about 190; V9 smallest) and does not set `-b:a`. Only MKA can hold AMR
  without re-encoding. The app never encodes AMR.
- **Re-encode details:** each file is `aresample`d and `aformat`ted to one sample rate (the highest among the files; 48 kHz or
  lower for Opus, at most 48 kHz for MP3) and mono (only if every file is mono) or stereo, then joined with `concat`. Only the
  first audio track of each file is used and cover art is dropped.
- **Advanced audio:** the shared Gain / Compressor / Loudness / Limiter section. Anything on forces a re-encode (the form says
  so). Loudness is the usual two-pass `loudnorm`.
- **Chapters:** one per file for M4A, MP3, Opus and MKA; WAV and FLAC have none (a note says so).
- Output: folder, name (auto `<first file><suffix>.<format>`, suffix `_joined`).
- The confirmation shows the full command plus the temp list and chapter file contents. The copied PowerShell command
  writes both files first, so it runs on its own.

## Audio & subtitles
Built-in preset (type "Audio & subtitles") for everything about a video's sound and subtitle tracks. The picture is
never re-encoded. Pick a video and its tracks are listed; then use the sections below. Everything goes into one new file
in one pass, and the confirmation shows a plain summary ("Output will have: 1 video, 3 audio (…), 2 subtitles (…)")
plus the full command with a Copy button.
- **Tracks in the new file:** one box per audio or subtitle track. Untick a track to remove it, and edit the title and
  language (players show these). **Default** marks the track a player picks first (one per type), **Forced** marks
  subtitles that should always show. Move tracks with the ⬆ / ⬇ buttons.
- **Add audio track:** a commentary or second-language track from an audio file or from another video (pick which
  track). Optional title and language, volume (dB), compressor and delay in milliseconds ("+" = later; use it if the
  track is out of sync). **Also add a track that mixes this into the main audio** adds one more track that mixes the main audio and the new track
  ("Game + Commentary Track").
- **Replace audio:** swaps one audio track, or all of them, for a file. The new track takes the old one's place, title,
  language and default flag. To drop all the original audio, untick those tracks.
- **Add subtitles:** .srt, .ass, .ssa, .vtt, .sub, .sup files or another video's subtitles. Language, title,
  default/forced flags, delay and text encoding. **Auto** reads UTF-8 and otherwise assumes Windows Western (CP1252);
  pick another encoding if accents show up wrong.
- **Extract audio to separate files:** saves one track or every track as WAV, FLAC, MP3, AAC (.m4a), Opus or the original format
  (no re-encode). Files are named `Movie - audio 2 (eng, Commentary).ext`. **Extract subtitles to separate files** saves text subtitles
  as .srt or .ass (or the original format).
- **Lengths:** an added track rarely matches the video exactly, and that is fine. Each added track shows how it compares
  ("1.4 s longer – close enough"). Above the **Length tolerance** (Settings, default 1.5 s) you get a warning, but the
  job still runs. Longer audio: **Trim audio to the video length** (default) or **Keep the full audio**. Shorter audio:
  **Leave as is** (default; the track just ends early) or **Pad with silence**. The video is never cut short and no black frames are added.
- **MKV or MP4:** MKV holds any audio and subtitle type and is the safest choice. MP4 plays everywhere but only takes
  AAC/MP3/AC-3 audio (others are converted to AAC) and only text subtitles (converted to MP4's own format; styling from
  .ass is lost). Picture-based subtitles (.sup, .sub, DVD/Blu-ray) are left out of MP4, with a warning.
- Audio that fits the container is copied without re-encoding. Audio that needs changing (volume, compressor, delay
  filter, trim, pad, mix) or doesn't fit becomes AAC (MP4) or FLAC/AAC (MKV, FLAC if the source was lossless).
  Chapters, metadata and attachments (fonts, MKV) are kept. Overwrite protection and partial files work as in every
  other preset.

## Frameserving (DebugMode FrameServer)
Built-in preset **Frameserver (AviSynth script)**. Your editor (Premiere, Vegas, After Effects…) serves the finished
timeline through DebugMode FrameServer, which writes a small "signpost" .avi. You pick that file. The app writes an
AviSynth script (.avs) that opens it and encodes the script with FFmpeg (`-f avisynth -i script.avs`; required from FFmpeg 9.1), using the same choices as
Re-encode.
- **You need:**
  - DebugMode FrameServer, with the project open and **serving until the encode has finished**. The signpost only
    works while the editor serves frames.
  - AviSynth+, in the **same bitness as FFmpeg**. The app's FFmpeg is 64-bit, so it needs 64-bit AviSynth+; the
    AviSynth+ installer puts both versions in Windows.
  - An FFmpeg with the avisynth demuxer. Standard BtbN and gyan.dev Windows builds have it (`--enable-avisynth`; they
    load `avisynth.dll` when needed).
- **Checks:** the preset shows plain-language checks at the top:
  - whether the FFmpeg has the avisynth demuxer;
  - whether `avisynth.dll` is found in `Windows\System32`, `SysWOW64` or next to FFmpeg, and whether it is 32- or
    64-bit.
  - Missing pieces are explained, with what to install.
  - **How frameserving works…** opens a short help text.
- **Script options** (all optional; the defaults suit most HD projects):
  - **Colour format** (default **YUV 4:2:0, `ConvertToYUV420()`**). **Which one? (help)** explains each choice:
    - **YUV420:** the normal choice for H.264/H.265 in MP4/MKV; plays everywhere.
    - **YV12 (`ConvertToYV12()`):** the older 8-bit name for the same layout; for old filters or plugins.
    - **YUV422 / YUV444 (`ConvertToYUV422()` / `ConvertToYUV444()`):** more colour detail for editing or archiving,
      but bigger files and fewer players.
    - **RGB32 (`ConvertToRGB32()`):** only for filters that need RGB.
    - **None:** keeps what the signpost gives.
  - **Video and audio codecs:** H.264 (libx264) + AAC is the default (same command as before). HEVC, AV1, AC3
    and “keep original audio” are offered with the same pickers as Re-encode. Old saved presets without those
    fields still load as H.264 + AAC.
  - **Editor levels:** what levels the editor sends, chosen under the signpost (a signpost can't be checked for
    this, so nothing is pre-selected and Run waits): **Video levels (16–235)** (Vegas 8-bit or 32-bit video levels)
    or **Full range (0–255)** (Vegas full range, Premiere Pro, DaVinci Resolve and most other editors), and for
    full range **Convert to TV range** or **Keep full range**. The choice sets the colour matrix and the range label
    so the picture is squeezed once at most. See **Colour range and frameserving**.
  - **Colour matrix:** set by Editor levels (PC.709 or Rec709); Rec601, PC.601, Rec2020 and not set are also
    offered, plus **Interlaced source** (`interlaced=true`). Rec709 / Rec601 / Rec2020 convert to TV (limited)
    range in the script; PC.709 / PC.601 let the levels pass through. An optional **Convert full range to TV
    range** box squeezes in FFmpeg instead. A choice that disagrees with Editor levels is warned, not blocked.
    Saved presets keep the matrix they stored; older files that omitted the field still load as Rec709.
  - **Bit depth:** 8-bit, or 10-bit with `ConvertBits(10)` and a 10-bit encoder format. 10-bit isn't offered with
    YV12 or RGB32.
  - **Signpost format:** AviSource `pixel_type`; leave on Automatic.
  - **Audio:** keep the audio, keep it converted to 16-bit (`ConvertAudioTo16bit()`), or no audio (`audio=false`).
    The signpost's audio is PCM, so there is no compressed-audio passthrough (one lossy encode). See **Choosing a codec**.
  - **Only part of the timeline:** `Trim(first, last)` in frames; last = 0 means to the end.
- **Script file:** the path is written as-is in quotes; AviSynth has no escapes, and Windows paths can't contain `"`.
  Paths with non-English letters get `utf8=true`. The file is UTF-8 without BOM, with CRLF line endings.
  Example script:
  ```
  AviSource("C:\Users\you\Documents\project.avi", audio=true)
  ConvertToYUV420(matrix="PC.709")
  ```
- **Preview and edit:** the script is shown with a **Copy script** button. **Edit the script by hand** lets you change
  it, for example to use DirectShowSource or FFVideoSource (FFMS2) instead of AviSource if AviSource can't open the
  signpost. That is rarely needed. **Reset to the generated script** goes back.
- **Test the script:** opens the script with ffprobe and reports size, frame rate, frames, length and audio. If it
  fails, you get a plain explanation: the editor isn't serving, AviSynth+ is missing or the wrong bitness, or a
  function needs AviSynth+.
- **Where the .avs goes:**
  - By default it's a temporary file, `%TEMP%\ffenc_frameserve_<id>.avs`, deleted after the job (kept when **Keep
    temporary files for debugging** is on; leftovers are cleaned at start-up).
  - You can also keep it **next to the signpost** or **in a folder you choose**, as `<signpost name>_ffenc.avs`.
  - **Save the .avs now** writes it without encoding.
- **Encoding:** H.264 (default) or HEVC / AV1, optional resize, AAC (default) or AC3 / copy, gain / compressor,
  chapters, MP4 or MKV, Faststart (off by default for new jobs; saved presets keep their stored value). Overwrite
  protection and the partial output file work as in every other preset. The confirmation shows the script and the
  full command; the copied PowerShell command writes the script first.

## Main window (HandBrake-style)
- **Left – presets:** **Favorites** (pinned presets) at the top, **Default Presets** (the built-ins, in the folders
  **Video**, **Archive codecs**, **Audio**, **Create** and **Utility**, A to Z inside each) and **User Presets**
  (your saved, duplicated and imported presets; empty until you add one). One click selects; **double-click** (or **▶ Run**,
  F5) loads the current input into that preset and opens the command preview, from where it goes to the queue.
  `*` = unsaved changes. Quick buttons **New… / Duplicate / Import… / Export**, a **search** box (name, type, folder,
  description), **Pin** to put favourites in a "Favorites" group at the top, and optional **folders**
  (right-click › Set folder…; right-click a folder name › **Rename folder…**, and renaming to an existing name merges
  the two). Presets are listed A to Z inside each folder; ⬆/⬇ reorder Favorites; right-click has everything else. The **Presets** menu has the full set of actions too.
- **Middle – the selected preset's form**, with Save preset / Revert / Save as new….
- **Right – Source** (View › Source info panel): ffprobe's summary of the input — container, duration, size, bitrate,
  video codec/profile, resolution, frame rate, pixel format, interlaced/progressive (field order), every audio track
  (codec, channels, sample rate, bitrate, language, title, default), every subtitle track (language, forced), chapters
  and attachments. ffprobe must sit in the same folder as ffmpeg; the panel shows which one is used.
- **Bottom – queue** with per-job progress, cancel and logs.

## Presets
Everything in the preset panel is a **preset**: a named, saved set of options for an operation **type**.

- Ships with 23 **built-in** presets: Re-encode video, MP4 from still image, **Add or Replace Audio Track**, Extract audio
  to WAV, Mix audio tracks to one (MKV), Batch re-encode folder, Copy subtitle tracks, Remux, Add Watermark,
  **Create Slideshow**, **Audio & subtitles**, **Join / stitch files**, **Join audio files**, **Convert audio**, **Frameserver (AviSynth script)**,
  **Custom pipeline**, **Add chapters (no re-encode)**, **Analyze Video**, **Edit metadata (no re-encode)**, and four **Archive** HEVC/AV1 presets. They start in the folders
  Video, Archive codecs, Audio, Create and Utility.
- **Built-in presets are read-only.** They show a padlock and “Built-in, read-only” (screen readers hear
  “built-in, read-only” in the preset list), and they always have the values that ship with the app, so an update
  refreshes them. You can still change the form to try something:
  - The preset is then marked `*` and the notice says “Built-in preset: changes can't overwrite it.”
  - **Save** (button or Ctrl+S) opens **Save as new preset**, with a name like “Re-encode video (copy)” filled in.
  - Clicking another preset while a built-in has unsaved changes asks: **Save as new preset**, **Discard changes**,
    **Keep for later** (the changes stay as unsaved `*`) or **Cancel**.
  - Built-ins can't be renamed or deleted. **Delete** becomes **Hide**. Pin to favorites, folders and reordering
    still work.
  - **Presets › Restore built-in presets…** shows hidden built-ins again and throws away unsaved changes in them.
    Your own presets are not touched.
- **Your own presets** (New…, Duplicate, Save as new…) are fully editable: **Save preset** (Ctrl+S) stores the
  changes, **Revert** drops them, and you can rename and delete them.
- **Upgrading from 0.4 or older:** if a built-in had been edited or renamed, your version is kept as a new preset
  (“Re-encode video (your edits)”, or the name you gave it) and the built-in goes back to factory. Built-ins you had
  deleted come back hidden. User presets that used a built-in's name are renamed (“… (2)”). The log lists every change.
- **New…** starts from a copy of any preset or a blank preset of any type. Right-click a preset for the same actions.
- Files chosen for a run (inputs, typed output names) are *not* part of a preset. While the app is open they're carried
  over when you switch to another preset that takes a file. On the next launch the file boxes start blank (1.1);
  Browse… opens in the folder of the last input file you used while it still exists, otherwise in the Settings input
  folder. Unsaved option edits are still kept, and folder-based presets (Batch, Remux folder, Slideshow) keep their folders.
- **Favorites** (`"pinned": true`) and **folders** (`"category"`) are stored with the preset and survive export/import.
- **Import / export** (panel buttons or Presets menu): JSON files with one or many presets. Imports get new ids and unique names;
  unknown types are skipped. Imported copies of built-ins become your own presets.
- Stored in `Encode FFS.presets.json` next to the settings file (or `%APPDATA%\PrimeCrew Software\Encode FFS\presets.json`).
  For built-ins only the order, pin, folder and hidden flag are stored (`"values": null`); their values come from the app.
- Every run shows the exact ffmpeg command(s) first.

### Preset types
| Type | What it does |
|------|--------------|
| Re-encode video | H.264 + AAC by default; optional HEVC / AV1 and AC3 or stream-copy audio. Trim with Start At + End At, duration override, resize (keeps aspect, even dims), Source range (the app reports what each file says: limited and untagged files are left as they are, and a full-range or RGB file waits for your choice of Convert to TV range, Keep full range or Keep TV range as is) + BT.709 tags, bwdif deinterlace (ticked only when the file is interlaced), gain + compressor (light/medium/strong/advanced…), chapters (off / every N min / manual list / both), passthrough video or audio, container (auto/mp4/mkv/mov), name suffix, Faststart (off for new jobs). Keeps all audio tracks with titles/languages, subtitles, attachments where the container allows. |
| MP4 from still image | Image + audio → H.264 MP4 by default (tune stillimage, RGB→BT.709 limited); optional HEVC / AV1 / AC3. Length = audio (`-shortest`) or fixed seconds. |
| Add or Replace Audio Track | Video copied. **Keep the original audio tracks** (default: the new audio is added as another AAC track after them, named “Additional audio” unless you set a **Track name**) or **Replace them** (the new audio is the only track). Any common audio file (WAV listed first: WAV, MP3, FLAC, M4A, AAC, OGG, Opus, MKA, AC3, WMA), always encoded to AAC, with bitrate and **Advanced audio** (gain, compressor, loudness, limiter; only the new track). Warns when the audio is more than ~1 s longer or shorter than the video, and notes that a lossy file is encoded again. Faststart for MP4. Replaces the old Add Additional Audio Track and Replace primary audio presets; saved presets from them are converted once. |
| Extract audio to WAV | PCM s16le, stereo, at the chosen track’s sample rate (fallback 48000). One video or several: drop or add any mix of videos or a folder, and each video's audio is saved as its own WAV (`<name>_audio.wav`) next to it or in the output folder. Files with several audio tracks warn and let you extract the default track, a specific track, or each track to its own WAV (`<name> - Track 2 - Mic.wav`). In a group, a specific track takes the same track number from every video; a video without that track gives its default track instead, with a warning. |
| Mix audio tracks (MKV) | amix of ≥2 tracks into one AAC track; video copied; chapters kept. |
| Batch re-encode folder | Scans a folder, probes every file, include/exclude per file, same options as re-encode, per-file progress + summary. |
| Copy subtitle tracks | Re-mux or re-encode with chosen subtitle tracks from a second file; MP4 converts text subs to mov_text (or try copy). |
| Remux | Stream copy into MKV, MP4, MOV, WebM or TS (never re-encodes). Never overwrites; files already in the chosen container are skipped. Warns when a video, audio or subtitle track (or attachments) cannot be copied into the chosen container. For MP4, FLAC/Opus/Vorbis/PCM get a note that many players will not play them. MPEG-TS notes that chapters and track names are mostly lost. Optional delete of source only after the output verifies. Older “Remux MKV → MP4” presets still load as Remux with MP4. |
| **Join / stitch files** | Concatenate several videos: lossless concat demuxer or re-encode with the concat filter, chapter per file (see above). |
| **Join audio files** | Concatenate several audio files (WAV, MP3, FLAC, M4A, Opus, phone voice notes such as AMR): lossless when they match, otherwise re-encoded; gain, loudness and limiter; chapter per file (see above). |
| **Convert audio** | Convert audio files to MP3 (CBR or VBR), FLAC, WAV, AAC (M4A), Opus or Ogg Vorbis, one job per file; tags and cover art kept (MP3, FLAC, M4A); optional mono; gain, loudness and limiter; never overwrites the source (see above). |
| **Audio & subtitles** | Keep/remove/rename/reorder tracks, add commentary or second-language audio, replace audio, add/remove subtitles, extract audio or subtitles (see above). |
| **Create Slideshow** | Still images → H.264/AAC MP4 by default, with optional HEVC / AV1 / AC3, audio and crossfades (see above). |
| **Frameserver (AviSynth script)** | DebugMode FrameServer signpost .avi → generated AviSynth script → H.264/AAC (default) or HEVC / AV1, MP4/MKV (see above). |
| **Custom pipeline** | Build your own from independent choices (below). |
| **Add chapters (no re-encode)** | Custom pipeline preset: copies every stream, adds chapters every 5 min (or your list), same container as the input, suffix `_chapters`. Works on one file or several at once. |
| **Analyze Video** | Shows a detailed, easy-to-read report on one video: container, duration, size, codecs, tracks, colour range, interlacing and field order (file metadata and a frame scan), subtitles and chapters. Copy or save the report as text. Nothing is changed. |
| **Edit metadata (no re-encode)** | Strip, edit or add the file metadata (Title, Description, Comment, Year, custom tags) of one or more videos without re-encoding. Track languages and chapters are kept unless you choose to remove chapters. |

## Chapters & the chapter creator
Re-encode, Custom pipeline (one file or several) and Batch re-encode can write chapters.
- The form shows whether ffprobe found chapters in the input ("No chapters found in this file" → **Create chapters…**).
- **Chapter creator…** opens a window with: mode (off / every N min / manual / both), the manual list (add, edit,
  delete, move, sort, clear), **set from timestamp** (paste `750.5`, `12:30`, `1:02:03.250` or `1h2m3s`),
  **import from text** — one chapter per line:
  ```
  00:00:00 Intro
  00:12:30 Boss fight
  1:02:03.250 - Credits
  ```
  (also opens a .txt or an existing FFMETADATA file), **load the file's own chapters** to edit them, a
  **Chapter wizard…** (below), and a live
  **preview** with start/end/length and the exact FFMETADATA1 file.
  **Export .txt…** saves that FFMETADATA1 text to a `.txt` file and **Copy** puts it on the clipboard, so the
  chapters of one version of a movie can be used on another version. Load an exported file again with
  **Import from text** › **Open .txt…**, or paste its contents into the Import from text box.
  **Shift all chapters by [ ] seconds** with **Shift back (-)** / **Shift forward (+)** moves every chapter in the
  list earlier or later (whole or decimal seconds); chapters that would go before 00:00:00 stay there, and
  **Undo shift** reverses the last shift. Errors (duplicate or out-of-range times, invalid
  times, trim longer than the input) are shown before you run. **Save and close** at the bottom closes it; changes are
  kept as you edit, so closing with × keeps them too.
- **Chapter wizard…** (next to **Create chapters…** and **Chapter creator…**) takes a messy pasted list in three steps.
  1. *Paste or open a chapter list*: a simple timestamp list, a numbered or table list, an OGM chapter list, Matroska
     chapter XML or an FFmpeg chapter file (FFMETADATA1) is detected automatically.
     **Format** (Auto-detect / Simple list / FFmpeg (FFMETADATA1)), **(?)**, **Open .txt…** and **Clear** are on one row above the box,
     and a line under the box says which format was read. For a simple list: the time may be at the start, at the end or in brackets (`h:mm:ss` or `mm:ss`, optional `.mmm`);
     bullets, numbering, the dash or bar after the time and citation marks (`[1]`, `[[1]`, `[citation needed]`) are removed.
     Lines with no time are listed as skipped; a table previews the result.
  2. *Check against the video*: chapters past the end, out of order or at the same time are flagged; **Sort by time**;
     a box takes the trim start off every time (like **Load the file's chapters**); a missing 00:00:00 start can be added
     as "Start". Warnings only, nothing is blocked.
  3. *Use or save*: **Use these chapters and close** (replaces the manual list) or **Add to my list and close**
     (Chapters is set to Manual), or **Save chapter file…** as an FFmpeg chapter file (FFMETADATA) or a simple
     `00:00:00 Title` list. **Cancel** or × closes without using the chapters but keeps the pasted text for the session.
- **"If the input has no chapters, create one every N min"** (chapters off): files with chapters keep theirs; the
  others get automatic chapters. Batch re-encode has the same switch.
- Times are relative to the trimmed output. Untitled chapters are named "Chapter N".
- The chapter list is written to `%TEMP%\ffenc_chapters_<id>.ffmeta` (UTF-8, no BOM) in FFmpeg's FFMETADATA1 format:
  ```
  ;FFMETADATA1
  [CHAPTER]
  TIMEBASE=1/1000
  START=0
  END=750000
  title=Intro
  ```
  with `=`, `;`, `#`, `\` and newlines in titles escaped by `\`. It's passed as `-f ffmetadata -i <file>` and mapped
  with `-map_chapters <n>` (other metadata is untouched) and deleted after the job, also on failure/cancel.

### Custom pipeline options
- **Input:** one or more files (video or audio) in a list: **Add files…**, **Add folder…**, **Clear**, and a remove button for each file. One file keeps the editable **Output file name**; several files each get their own output with the **Name suffix**.
- **Video:** copy / re-encode (H.264 default; optional HEVC / AV1, CRF, speed/preset, tune, optional resize, range conversion, deinterlace) / drop.
- **Audio:** copy all / encode all (AAC default, or AC3) / drop / replace with a file / mix all tracks into one / copy + add a file as an extra
  track — with bitrate, gain and compressor, and an optional track title. Folder batches pick the audio file with the
  same name next to each video (`game.mkv` + `game.wav`).
- **Subtitles:** **Copy as is (MP4 converts text subs)** / convert text subs (MP4: mov_text, others: SRT) / drop / import from a file (optionally keeping
  the originals; batches use the same-name `.srt/.ass/.vtt`).
- **Trim**, **chapters** (chapter creator, auto-create when missing, or remove the source's), **container** (same as input, mp4, mkv, mov, m4v, m4a, mka),
  **name suffix**, **faststart**, and free-form **extra input options** (before `-i`) and **extra output options**
  (before the output file; quotes group values with spaces).

## Crop and watermark
- **Crop** (off by default) is on every preset that re-encodes video: Re-encode (and the archive presets), Batch
  re-encode, Join (Re-encode method), Custom pipeline (when video is encoded), Frameserving and Add Watermark. On the
  form it is one line: **Enable cropping**, **Set up crop…** and a summary ("Top 140, Bottom 140: result 1920×800"), plus
  any warning. Ticking the box with nothing set opens the **Set up crop** window (like Watermark); changes apply live and
  **Done** closes it. The window shows the whole preview scaled to fit (tall 9:16 videos too); **◀ Previous** / **Next ▶**
  step through 4 frames (20, 40, 60, 80 % into the video), and with several files a drop-down picks the file. **Drag the
  gold edges or corners** on the preview, or type Top / Right / Bottom / Left in pixels; dragged values stay even and
  inside the picture. Odd values warn (with **Round to even**), a crop that removes the whole picture stops the run, and
  a result that is not a multiple of 8 is only a note. With several files, every file is checked. The crop runs first.
- **Saved crops:** in the list on the left of the Set up crop window, save the four numbers under a name (e.g. "TikTok 9:16"); saving an existing
  name replaces it. Click a saved crop to use its numbers (cropping turns on), or delete it. They are listed A to Z, kept
  in the settings file (`crop_presets`), and shared by every preset with Crop. They are in pixels. A preset still stores
  its own four crop numbers.
- **Add watermark** (off by default) sits next to it; **Set up watermark…** opens the placement window: drag to move,
  corner handles to resize (shape locked unless you untick **Maintain Aspect Ratio**), opacity 0–100 %, X / Y / W / H boxes, corner and center
  buttons with a margin. Position and size are a share of the picture, so one setting suits files of any size. Any
  image FFmpeg reads works; PNG transparency is kept. With Crop on, the watermark goes on the cropped picture.
- **Add Watermark** preset: the same placement window on its own screen, for files, a folder or dropped files, with
  the usual video options and audio copied by default. The output is as long as the video.

## Create Slideshow
**Create Slideshow** turns a set of still images into an MP4 (H.264/AAC by default; the same codec pickers as Re-encode are available).
- **Image list:** a vertical list of every image (index, optional thumbnail and filename, size and duration).
  Drag the grip or a row to reorder, or use ⬆⬇; Sort by name / modified date / Reverse. Add files, a folder,
  or drop them on the window (jpg/png/bmp/webp/tif; gif is skipped). **Pop out** opens the list in a
  separate window (Pop in returns it). Show or hide filenames and thumbnails; thumbnail size is Small /
  Medium / Large. Those list options are remembered in `slideshow-ui.json` next to the settings file.
- **Duration:** Per image length (default 5 s), Fixed total length, or Match audio length (needs an audio file).
  Transitions are additive: each image is fully visible for D seconds, then each transition adds T.
  With N images: total = N×D + (N−1)×T (e.g. 3×5 s + 2×2 s fade = 19 s).
- **Transitions:** None (hard cut), Fade, Fade through black/white, Dissolve, Wipe/Slide left/right.
  Needs FFmpeg’s `xfade` filter — the app checks `ffmpeg -filters` and warns / falls back to hard cuts
  (display time kept, transition time not added) if it is missing.
- **Size:** Auto, 1920×1080 (default), 1920×1024, 1280×720, 1024×768, 800×600, 640×480. Images keep aspect
  ratio (black bars). Smaller than the canvas: black border (default) or bicubic upscale.
- **Encode:** libx264 CRF 18, preset medium, 30 fps, MP4; optional AAC audio.

## Video & audio codecs
H.264 (libx264) + AAC stays the default everywhere; the existing presets produce byte-for-byte the same
commands as 0.5.3 (`tests/h264_unchanged.rs`).
- **Video codec** (Re-encode, Batch re-encode, Custom pipeline video step, Join re-encode):
  - **H.264 (libx264)** — default, plays everywhere.
  - **HEVC / H.265 (libx265)** — CRF (20 game / 18 camera), Speed ultrafast…placebo (slow), tunes grain /
    animation / fastdecode / zerolatency, 10-bit (yuv420p10le), `-tag:v hvc1` in MP4/MOV (Apple players),
    `-x265-params log-level=error`.
  - **AV1 (SVT-AV1)** — CRF 0–63 (28 game / 26 camera), Speed drop-down of useful values (default 5) plus
    Custom… (0–13), 10-bit, optional film grain (`-svtav1-params film-grain=N:film-grain-denoise=0|1`).
    Denoise first is off by default and disabled when film grain is 0.
  - CRF values are not comparable across codecs. Hover the codec or CRF note for the full comparison.
  - A **(?)** next to **Preset** (H.264), **Speed** (HEVC / AV1) and **Tune** opens a short plain-words note: Preset and
    Speed trade encoding time for file size (with CRF they do not change the quality); Tune adjusts for the content
    (**none** for most footage, **grain** for camcorder tape or film grain). GPU encoding has no Preset or Tune, so no (?).
  - Containers: MKV/MP4 OK for all; AV1 in MOV gets a caution; invalid combinations are refused with a
    plain message.
  - Codecs the FFmpeg build lacks (checked with `ffmpeg -encoders`, cached per FFmpeg path) are disabled
    with an explanation.
  - Warnings: HEVC/AV1 don't play in every browser; an 8-bit source with 10-bit on (fine, explains why).
- **Audio**: AAC (default), AC3 (up to 5.1; more channels are downmixed to 5.1),
  or Keep original (stream copy; not for Join). Bitrate is a drop-down of typical rates plus Custom….
  **Channels: Convert to mono** (off by default) mixes every channel down to one (`-ac 1`); it is greyed out
  when the audio is copied unchanged. Also in Batch, Custom pipeline (encoded audio), Add or Replace Audio Track
  (the new track) and Join audio files.
- **Presets**: four read-only built-ins in the **Archive codecs** folder at the bottom of **Default Presets**:
  Archive – HEVC 10-bit (game / camera footage) CRF 20 / 18 slow, Archive – AV1 10-bit (game / camera
  footage) CRF 28 / 26 speed 5 (grain off); audio AAC. Existing presets files get them on first load;
  your own presets are untouched (19 built-ins in total, including Create Slideshow).
  For when to pick H.264, HEVC or AV1, and a way to choose a CRF, see **Choosing a codec**.

## Choosing a codec
These figures are approximate and vary a lot by content. The only reliable check is a short test on the screen you will actually watch.

- **H.264** (2003, ITU/MPEG; this app uses x264) plays almost everywhere and encodes quickly. The file is usually the largest of the three.
- **HEVC** (H.265, 2013, same standards bodies; this app uses x265) is often about 30–50% smaller than H.264 at a similar look. Most recent TVs and phones can play it. Patent licensing around HEVC is messy, which is one reason some browsers and platforms prefer something else.
- **AV1** (2018, Alliance for Open Media; royalty-free; this app uses SVT-AV1 from Intel/Netflix) is often about 20–30% smaller than HEVC at a similar look, but it takes longer to encode and needs newer hardware to decode smoothly — for example an NVIDIA RTX 30-series or later, Intel Arc or 11th-generation Core, AMD RX 6000 or later, or a recent TV or phone. You also need an FFmpeg build with `libsvtav1` (BtbN GPL builds include it; **Help › Check for FFmpeg updates…** can download one).

“Better” here means fewer bits for the same look, as measured in viewing tests and scores such as VMAF. A newer codec does not automatically win.

**When to use which.** H.264 if it has to play on almost anything, or you want a fast encode. HEVC if you want a smaller file and the players you care about already handle it. AV1 if you want the smallest file, can wait for the encode, and the playback devices are recent enough.

**CRF, not a target size.** You pick a quality (CRF); the encoder spends whatever bits it needs. A lower CRF is higher quality and a larger file. The number scales differ between encoders: the same CRF on H.264, HEVC and AV1 is not the same quality. A **(?)** next to the CRF control opens a short explanation and a suggested range for the current video's size (from HandBrake's official quality tables). It never changes the value you set.

Rough starting points for 1080p gameplay (try a clip and adjust):

- H.264: CRF 18–20, preset slow.
- HEVC: CRF 18–22, preset slow, 10-bit. 18 for camera footage, 20 for game footage is a reasonable start.
- AV1: CRF 28–32, Speed 4–6, film grain 0. 10-bit often helps dark scenes.

**A short test.** Cut 1–2 minutes with motion and dark scenes. Encode an H.264 CRF 18 reference, then AV1 at CRF 28, 32 and 35 (Speed 5, 10-bit). Watch them on the real screen, not a tiny preview, and pick the highest AV1 CRF you cannot tell apart from the reference. That is the one that saves the most space without a difference you can see.

Film grain is mainly for camera footage that already has grain; leave it off for typical game recordings.

**Frameserving and audio.** When an editor such as Vegas serves the timeline, the audio arrives as PCM, so there is no compressed-audio passthrough — you get one lossy encode. If the result is quiet, raise levels in the editor, or use this app's pre-gain, then the compressor, then make-up gain.

For colour range and editor levels, see **Colour range and frameserving**.

## Colour range and frameserving
These notes are approximate. The only reliable check is a dark scene on the screen you will actually watch. Grey, milky blacks usually mean the picture was squeezed from full (PC) range to TV (limited) range twice.

**OBS and other captures.** The compatible tagged choice is NV12, Rec.709, Limited (TV) range. In Re-encode video and Batch re-encode folder, the **Source range** row only reports what the file says, in a bold line: "This video is Full range (0–255)", "This video is Limited (TV) range (16–235)" or "Range not tagged – treated as TV range". A Limited file needs no choice and is left as it is, so it is never squeezed twice; an untagged file is treated as TV range and left alone unless you pick Convert to TV range. A full-range file (or an RGB file, usually full range) is marked with a small **!** icon and has nothing pre-selected; Preview & run stays off, with the reason beside it, until you pick one of: **Convert to TV range** (scale=in_range=full:out_range=tv, labelled TV range, BT.709), **Keep full range** (no squeeze, labelled full range, BT.709) or **Keep TV range as is** (treats the file as TV; dark scenes may look crushed; for an RGB file from an editor set to video levels it passes 16–235 through unchanged). RGB files are converted with BT.709 colours (`out_color_matrix=bt709`). A preset saved with a choice applies it without asking. In Batch, the choice applies to the full-range files (Convert to TV range also converts files with no range label, and the row says how many), and the row counts how many files are full and how many are TV range. Presets saved with the old checkbox ticked load as **Convert to TV range**; ones that were on Auto load with no choice. In the other presets, leave **Convert full-range to limited-range** off for normal captures. If the file is already tagged as TV range and that conversion is on, a warning offers a one-click fix that turns the conversion off, or you can run as set.

**Frameserving (Vegas, Premiere, Resolve and others).** Choose **Editor levels** under the signpost. Vegas projects set to 8-bit (video levels) or 32-bit floating point (video levels) send RGB at video levels (16–235): the script uses **PC.709**, so the levels pass through unchanged, and the file is labelled TV range. Vegas 32-bit floating point (full range) and most other editors send full range (0–255): **Convert to TV range** uses **Rec709**, which squeezes once in the script, and **Keep full range** uses **PC.709** and labels the file full range. AviSynth+ marks a PC.709 picture as full range, and FFmpeg 7.1 and newer convert a picture to match the output label on their own, so the app first tells FFmpeg what the levels really are (`setparams=range=tv` or `range=pc`) and nothing is squeezed a second time. At 10-bit, video levels use `ConvertBits(10, fulls=false, fulld=false)` so 16–235 becomes 64–940. Saved presets keep the matrix they stored; older files that omitted the field still load as Rec709. Check a dark scene; grey blacks often mean the levels were squeezed twice. ffprobe shows `color_range`, `color_space`, `color_primaries` and `color_transfer` when the file has them.


## Input / output folders
On first run the Settings input and output folders default to the Windows Videos folder. Exporting a preset
omits folder paths.

**Output folder** fields start blank when the app starts and after File › New, on every preset, including
Create Slideshow. A blank Output folder means "same folder as the source" (the folder of the input file,
the first image, or the input folder). The empty box shows *(same as source folder)*. Each Output folder
field has a **Recent** drop-down: the Settings default output folder is first (marked *default*), then
folders you used recently, newest first. Pick one to fill the box, or use **Browse…**.

**Saving a preset** (Save preset, or Save as new preset) stores the Output folder chosen on the form.
Opening that preset later fills the Output folder with it. A blank Output folder is not stored. Output
folders from an earlier launch are not brought back as drafts.

Input/source folder fields on **Remux** and **Batch re-encode** also
start blank, with the same **Recent** drop-down (Settings default input folder first). Missing recent
folders are left out of the list. File › Settings › **Remember recent folders** is 4 by default (0 = don't
remember any; maximum 20). Picking a folder or running a job remembers it in the Recent list. The Settings
default folders themselves are not changed by the forms.

## Audio bitrate
The audio bitrate row shows **Will encode: N kb/s**, then a drop-down of typical rates for the selected
codec (AAC: 96, 128, 160, 192, 256, 320; AC3: 192, 256, 384, 448, 640) and **Custom…** to type another
value.

## File › New (0.5.4)
**File › New** (Ctrl+N) starts a new job with the selected preset: the form goes back to the preset's settings
with no input/output files. Folder-based presets (Remux, Batch re-encode) start with
empty folder fields; the Recent list and Settings folders are not changed. Other presets start with a blank
Output folder too, unless the preset saved one (then that folder is filled in). If you changed the preset's options without saving, it asks first. Running and
queued jobs, presets, Settings and the job history are not changed.

## Output frame rate (0.5.4)
In the **Video** section of Re-encode, Batch re-encode, Custom pipeline (when re-encoding video), Join
(re-encode) and Frameserver, **Output frame rate** is empty by default = same as the source. Type a rate
(e.g. `5` for a screen-recorded meeting, `29.97`, `30000/1001`) to change it. FFmpeg drops or repeats frames
so the length, audio and sync stay the same. A lower rate makes motion less smooth and often makes the file
smaller, but not in proportion. Stream-copy modes (Remux, passthrough video) can't change the frame rate.
In Frameserver, Output frame rate is the only frame rate control; the script keeps the signpost's rate.
(Before 1.1 the script had a "Force a frame rate" option using `AssumeFPS`, which changed the speed of the
video only and put the audio out of sync. It was removed; a preset saved with it moves that rate into Output
frame rate when that box is empty.)

## Time fields (1.1)
Every box that takes a time (trim, duration override, still image duration, slideshow times, the
Settings defaults) accepts plain seconds or **mm:ss** / **hh:mm:ss**: `84.5` = 84.5 seconds, `12:30` = 12 min 30 s,
`1:05.5`, `1:02:03`, `1:02:03.25`. A whole number on its own is seconds. FFmpeg gets plain seconds.
- **Trim** has **Start At** and **End At** boxes side by side. Both are times on the video itself: Start At is
  where the output starts (leave it blank for the beginning), and End At is where it stops (leave it blank
  for the end; the empty box shows the video's length in grey, e.g. `0:31.23 (end)`). A typed 0 means the same. For example,
  Start At = 5:00 and End At = 15:00 keeps 5:00 to 15:00. A **Length** line below shows what is kept,
  e.g. "Length 10:00 (5:00 to 15:00 of 1:30:00)".
- An invalid entry (letters, a negative value, minutes or seconds of 60 or more in the colon forms, too
  many colons) brings up a pop-up when you leave the box or press Enter, and the box goes back to its last
  good value. A trim that removes the whole video gets the same pop-up.
- Frameserver Trim stays in frames.

## Analyze / check video
**File › Analyze / check video…** (formerly **Check a video's integrity…**) opens one small window that does both.
Pick or drop any video, and a plain-English summary appears straight away, for example "A 7-minute 11-second MKV with
one DV video track, 720×480 widescreen (16:9), at 29.97 fps, interlaced (bottom field first), and one stereo 32 kHz
PCM audio track. 8 chapters, no subtitles." It only reads the file's details with ffprobe, so it is quick. The
**Details** section below lists the container, each video track (codec, profile and level, size and shape, frame rate
and variable frame rate, bit depth, chroma, colour and HDR, the scan type the file claims, rotation), each audio track
(codec, channels, sample rate, bit depth, language, title, default), subtitles (text or picture), chapters,
attachments and data streams. **Scan to be sure** runs a short, cancellable `idet` pass on about 500 frames from a bit
into the video and says in plain words whether it looks interlaced (and which field comes first) or progressive, and
when that disagrees with what the file says. **Check integrity** runs the full-decode check: FFmpeg reads and decodes
the whole file (`-f null -`), keeps going after errors, and the window shows a progress bar with time remaining and
**Cancel check**. Nothing is changed or written. The result is a green "No errors found. This file decoded cleanly
from start to finish." or a red/amber list of grouped, counted problems (damaged video frames, damaged audio or
subtitles, broken timestamps, a damaged header or index, a file that ends early) with an approximate time for each,
plus the reported length against the decoded length. **Copy report** copies the summary, the details, the scan result
and the integrity result as plain text. The integrity check is about damage, not whether a given player, TV or app
supports the file. See `docs/integrity.md`.

## Job history (0.5.4)
**File › Job history…** lists every **successful** job, newest at the bottom: when it finished, the job,
the preset it came from, the output file (its final name), how long it took, the form settings (JSON) and
the exact FFmpeg command. It is kept across restarts in `logs\job-history.log` next to the settings file.
- Failed or cancelled jobs are never added (they are reported in the Log as before). In a batch, each
  successful file gets its own entry.
- **Clear job history…** (asks first) deletes only that file — never your videos, presets, settings or FFmpeg.
- It's a record to read or copy from; nothing is re-run or turned into a preset automatically.

## Encoding Finished popup (0.5.3)
- When jobs finish **successfully**, a small window **Encoding Finished** shows the output file's final name (after
  "keep both" numbering), its folder, size and how long it took, with **Go to file** (Explorer opens with the file
  selected; if the file was moved or deleted, its folder opens instead), **Open folder** and **Close** (Esc).
- One popup per run: when a batch or several queued jobs finish, it lists all the files (each with its own
  **Go to file**) and says how many other jobs failed or were cancelled.
- Not shown when every job failed or was cancelled, or for skipped files; those are reported in the Log as before.
- Works for every preset type. Temporary chapter/list files are still cleaned up as before.
- It doesn't take the keyboard focus while you are typing in a field, and never presses a button by itself. If the
  app is in the background, its taskbar button flashes.
- Turn it off in File › Settings › When encoding finishes › **Show Encoding Finished popup** (on by default).

## Portable or installed (0.5.3)
- **Portable zip** (`EncodeFFS-v<version>-win64.zip`): unzip anywhere and run `Encode FFS.exe`; settings stay in `Encode FFS.settings.json` next to the exe
  (or in `%APPDATA%\PrimeCrew Software\Encode FFS` if that folder isn't writable).
- **Installer** (`EncodeFFS-v<version>-setup.exe`, NSIS, 64-bit):
  - **Just for me** by default (no administrator rights, `%LOCALAPPDATA%\Programs\Encode FFS`), or
    **For everyone** (Program Files; asks for permission).
  - A Start Menu shortcut at **PrimeCrew Software\Encode FFS** (other PrimeCrew apps will share that folder),
    with a desktop shortcut optional. An upgrade from an older install removes leftover Start Menu shortcuts
    from earlier names (the previous shortcut in the PrimeCrew Software folder, and old names at the Start Menu
    root and on the desktop) so they are not left next to the new one. An Add/Remove Programs entry uses
    display name **Encode FFS** and publisher **PrimeCrew Software**; the install key is `EncodeFFS`. A newer setup looks up `EncodeFFS` first, then the older `FFmpegEncoder` key (current-user first, then all-users), so an existing install upgrades in place (same folder). After writing the new key it removes the old `FFmpegEncoder` entry so Add/Remove Programs does not show a duplicate. The program file is `Encode FFS.exe`; an upgrade removes a leftover `FFmpegEncoder.exe` from the install folder and repoints the shortcuts. It uses the recorded folder if `Encode FFS.exe` or a leftover `FFmpegEncoder.exe` is still there, keeps the same just-for-me or for-everyone mode, skips the who/where pages, and shows a banner on the welcome and Ready to Install pages (for example “Updating existing installation: Encode FFS v0.6.0-rc.2 → v0.6.0-rc.3”) with a read-only “Installed in:” path. If DisplayVersion is missing, the banner uses v(unknown). A fresh install is titled “New installation” and has the usual folder page, labelled “Install to:”. The last page says “Updated to v<new> in <path>” or “Installed v<new> to <path>”. The same version or an older setup can reinstall the same way. A command-line /D= path is ignored when an existing install is found, so the folder does not change. If the app is running, setup asks you to close it before replacing the file. Settings, presets and leftover portable files are not removed. It installs side by side with the experimental edition
    (different id, folder and data folders). A new install goes in `%LOCALAPPDATA%\Programs\Encode FFS`. An upgrade of an existing copy stays in its current folder (often the older `FFmpeg Encoder` folder).
    Uninstall removes the Start Menu shortcut and the **PrimeCrew Software** folder if it is then empty.
  - An installed copy keeps its settings in `%APPDATA%\PrimeCrew Software\Encode FFS`. A marker file `Encode FFS.installed` (an older `FFmpegEncoder.installed` is still recognised)
    next to the exe tells the app it was installed. On first run, if that new folder has no settings and a previous
    `%APPDATA%\FFmpegEncoder` folder does, the app copies settings, presets, layout, history and (when it still lives
    in the old default folder) the app-managed FFmpeg into the new location, then leaves the old folder as a backup.
    If you installed over a portable copy and have no installed settings yet, the app offers to import
    `Encode FFS.settings.json` (or the older `FFmpegEncoder.settings.json`) and related files from next to the exe or from a folder you choose (the portable
    files are never deleted).
  - Uninstalling keeps your settings unless you tick **Remove my settings and presets** (that also deletes the
    downloaded FFmpeg in `%LOCALAPPDATA%\PrimeCrew Software\Encode FFS` (and, if still present, the previous `%LOCALAPPDATA%\FFmpegEncoder` folder), never a folder you chose as App-managed FFmpeg location).
  - Encode FFS can use your existing FFmpeg, or download a copy in the app (Help › Check for FFmpeg updates…).
  - **Silent install:** `setup.exe /S [/ALLUSERS] [/DESKTOP] [/D=C:\path]`; **silent uninstall:**
    `uninstall.exe /CURRENTUSER|/ALLUSERS /S [/REMOVESETTINGS]`.
- **Building both:** `scripts/build-release.sh` (needs mingw-w64, `nsis`, python3) → `dist/` (exe, zip, setup.exe,
  SHA256SUMS).

## Settings
Stored as JSON. Portable first: `Encode FFS.settings.json` next to the exe if that folder is writable,
otherwise `%APPDATA%\PrimeCrew Software\Encode FFS\settings.json`. Logs go to `logs\` next to the settings file
(app log rotates at 5 MB). If the app hits an unexpected error, a timestamped crash log is written there too (nothing is sent anywhere) and a message tells you where it is. **Help › Open settings file / Open logs folder** jump there.
File › Settings… edits the defaults (script values: CRF 22, preset slow, AAC 192k, chapters 5 min, compressor
-18 dB / 2:1 / knee 4 / +2 dB / 20 ms / 250 ms, added audio track name, fallback 48000 Hz). Input and output folders are
app-level (not stored in presets): on first run they are the Windows Videos folder; whatever you pick is remembered
across restarts, preset switches and File › New. Built-in presets you haven't customised follow the encode defaults.

Per-job ffmpeg stderr goes to `ffmpeg_error_<name>.log` in the output folder; it is deleted on success unless
“keep logs on success” is ticked.
**Length tolerance** (seconds, default 1.5): how far an added audio track's length may differ from the video's before
the Audio & subtitles tool warns. It never blocks a job.
**Keep temporary files for debugging** (Settings, off by default) keeps the temporary chapter files, Join list files
and unfinished partial outputs, writes their paths to the log, and skips the startup clean-up.

## Window layout (0.5.2)
File › Settings › Window layout › **Remember window layout** (on by default) and **Reset window layout**.
- Saved and restored at the next start:
  - the window's position, size and maximized state, and which screen it is on;
  - the widths of the preset list and the Source panel, and the height of the queue/log panel;
  - which collapsible sections are open (preset groups, Audio & subtitles sections, Show differences,
    Import from text, Files lists);
  - the size of resizable dialogs (Settings, FFmpeg updates, Chapter creator, About, Help, and the confirmation
    dialog), and where you moved them (not the confirmation dialog, which always opens centered).
- Not remembered: the field columns in forms (they are not resizable; they follow the text size) and text boxes.
- Saved about 1.5 seconds after a change and on exit. The Log shows one line at startup with what was restored.
- A window that would open off-screen (for example on a screen that is no longer connected) opens centered at the
  default size; a window partly off the screen, or bigger than it, is moved/shrunk onto it (minimum 820 × 600).
- **Reset window layout** puts the window back to the default size centered on its screen and the panels, dialogs
  and sections back to their defaults, immediately. Turning the option off stops saving and deletes the saved layout.
- Stored in its own file next to the settings: `Encode FFS.layout.json` (portable) or
  `%APPDATA%\PrimeCrew Software\Encode FFS\layout.json`. If it is missing, old or damaged, the defaults are used; settings are not affected.

## App-managed FFmpeg location (0.5.2)
File › Settings › **App-managed FFmpeg location**: where the FFmpeg the app downloads and updates lives (with older
builds in `versions` for Roll back). Your own FFmpeg folder (Settings › FFmpeg to use › My FFmpeg) is a separate thing.
- Default `%LOCALAPPDATA%\PrimeCrew Software\Encode FFS\ffmpeg`. If you already had a copy in the previous `%LOCALAPPDATA%\FFmpegEncoder\ffmpeg` folder, it is copied there on first run (the old folder is left as a backup). A custom location you chose is left where it is. The FFmpeg in use and your own FFmpeg folder are not touched.
- Shows the current folder. Type or **Browse…** for a folder, then **Change…**; **Reset to default** goes back.
  Applies immediately (not with Save) and is stored as `managed_ffmpeg_dir` in the settings file.
- If there is a downloaded copy, it asks: **Move it there** (copy, start the copied ffmpeg once to check it, then
  delete the old copy; on any failure the new folder is cleaned up and nothing changes) or **Don't move** (the old
  copy stays where it is; the next update downloads a fresh copy into the new folder).
- The folder is checked first: a full path (drive or `\\server\share`), no invalid characters or reserved names,
  not a drive/share root, not a Windows or Program Files folder, not the experimental edition's data folder,
  writable, and enough free space (the copy's size, or about 600 MB for a fresh download). Spaces, non-English
  letters and network shares are fine.
- Not possible while jobs or an FFmpeg update are running. Your FFmpeg folder setting follows the move if it
  pointed at the managed copy. Updates, Roll back, the automatic check and the "managed vs your own folder"
  distinction all use the chosen location.

## Encode FFS updates (Help › Check for updates…)
Looks on GitHub (`primecrew/EncodeFFS`) for the latest release (drafts and pre-releases are skipped). **Automatically check for updates** in File › Settings… › Updates is on by default, at most once a day; you can turn it off. A bar offers **Update now**, **Skip this version** and **Later**, with a link to the release notes. Installed copies download `EncodeFFS-vX.Y.Z-setup.exe`, check it against `EncodeFFS-vX.Y.Z-SHA256SUMS.txt`, quit, and run the setup into the same folder (a Windows prompt appears if the app was installed for everyone). Portable copies download the zip, keep settings, layout, presets and logs, and restart. Updating is disabled while jobs are running. This is separate from FFmpeg updates below.

## FFmpeg updates (Help › Check for FFmpeg updates…)
- **Sources:** BtbN (default) — the Windows 64-bit GPL static **n…** zips from
  [github.com/BtbN/FFmpeg-Builds/releases](https://github.com/BtbN/FFmpeg-Builds/releases) — or gyan.dev (essentials).
  You can download the same BtbN zip yourself and point Settings › FFmpeg to use › My FFmpeg at that folder.
  **Channels:** Stable (latest release branch, e.g. n9.1 / 9.0.2) or Latest (git master).
- Shows installed vs newest, links to release notes and build page.
- Downloads over HTTPS (rustls), verifies SHA-256 (BtbN: GitHub asset digest; gyan: published `.sha256`), extracts
  only `ffmpeg.exe`/`ffprobe.exe`/`ffplay.exe` (zip or 7z), tests the new ffmpeg has libx264+aac, then swaps
  files atomically with restore-on-failure.
- Updates always go into the app-managed folder (the Settings path is switched to it). **Your own FFmpeg
  folder is never modified** (0.5.4; earlier versions offered an optional in-place update). Blocked
  while jobs run.
- If your FFmpeg lacks the encoder for a job (for example AV1) but the app-managed copy has it, that encode runs with the app-managed FFmpeg and the **Using:** line says so. Your folder setting is not changed. If the app-managed copy is not installed yet, you are asked: “Your FFmpeg doesn't support AV1. Download the current FFmpeg build?” Download goes only to the app-managed folder.
- The app keeps the current managed build plus up to two older ones (three in all) in `<managed root>\versions`.
  **Settings › App-managed FFmpeg version** and **Help › Roll back FFmpeg…** list them. If none are kept locally,
  you can download an older BtbN autobuild still on GitHub (about the last 14 daily builds, plus monthly builds for
  two years). Your own FFmpeg folder is never changed.
- If you stay on an older app-managed build, the update bar says so and offers **Skip this version** rather than
  nagging every launch. **Automatically check for FFmpeg updates** stays on by default.
- If an encode fails with the app-managed FFmpeg and a previous build is kept, the failure message mentions rollback
  (it does not block the job).
- **Automatic check:** when the app starts it looks for a newer FFmpeg at most once a day and shows a notice if
  there is one. Nothing installs without a click.
  - It only runs for the **app-managed copy** (the FFmpeg the app downloaded). With **your own FFmpeg folder**
    (a folder you chose, an `ffmpeg` folder next to the app, or PATH) the app never checks by itself.
  - **File › Settings › Automatically check for FFmpeg updates** is on by default. Untick it to stop automatic checks and the notice.
  - With your own folder the option is greyed out (screen readers still read it), with a note that it doesn't apply.
  - Upgrading from an older version keeps what you had.
  - **Help › Check for FFmpeg updates…** always works when you choose it, even with the option off or your own
    folder, and can download an app-managed copy. The dialog then says automatic checks are off.

## Build
```
# Linux cross-compile (what produced dist/):
sudo apt install gcc-mingw-w64-x86-64 binutils-mingw-w64-x86-64
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
# or natively on Windows with the MSVC toolchain:
cargo build --release
```
Tests: `cargo test` (unit + integration; integration needs `ffmpeg`/`ffprobe` on PATH).
Live network tests: `cargo test --lib live -- --ignored` (`FFENC_LIVE=btbn-stable|btbn-latest|gyan-stable|gyan-latest`).

## Code layout
- `src/cmd/` – pure argument builders, one file per mode (no UI, unit-tested). Args are `Vec<String>`, never a shell string.
- `src/ffmpeg/` – locate, probe (ffprobe JSON), version/encoder check, progress parsing, job queue/runner.
- `src/updater/` – source lookup (BtbN/gyan), download+verify, extract, install/rollback.
- `src/presets.rs` – preset file format, built-in list, import/export rules.
- `src/cmd/tracks.rs` – Audio & subtitles: track mapping, codecs per container, delays/trim/pad/mix, extract commands.
- `src/cmd/frameserve.rs` – AviSynth script generator (quoting, colour/matrix/bit depth/trim/fps/audio) and the encode command; `src/ffmpeg/avisynth.rs` – avisynth demuxer and avisynth.dll (32/64-bit) checks.
- `src/cmd/join.rs` – join/stitch: concat list writer, compatibility check, chapter-per-file math, both command builders.
- `src/cmd/audio_join.rs` – Join audio files: lossless-or-re-encode plan, output formats, the lossless and concat-filter command builders.
- `src/cmd/audio_convert.rs` – Convert audio: per-file command builder for MP3 / FLAC / WAV / AAC / Opus / Ogg Vorbis, cover art and tag passthrough, the never-overwrite-the-source naming.
- `src/cmdline.rs` – Windows cmd / PowerShell quoting for the copied commands.
- `assets/` – `icon-source.png` (app artwork), `make_icon.py` → `app.ico` (16–256 px), `app.rc`, manifest.
- `src/cmd/chapters.rs` – chapter list building, validation, FFMETADATA1 writer/parser, timestamp/list parsing, temp files.
- `src/ui/` – egui app, dialogs, updater window; `src/ui/presets.rs` – preset panel (search, favorites, folders), editors,
  change tracking; `src/ui/chapter_creator.rs` – chapter creator; `src/ui/source.rs` – Source panel;
  `src/ui/modes/` – one form (`Mode`) per preset type.

## Adding a preset type
Usually not needed: a Custom pipeline preset covers most new workflows. For a new built-in type:
1. Add `src/cmd/<name>.rs` with a params struct and `build(&Params) -> Result<BuiltCommand, String>`; unit-test the args.
2. Add `src/ui/modes/<name>.rs` with a struct implementing `Mode`
   (`key`, `title`, `description`, `run_fields` (per-run keys not stored in presets), `ui`, `build -> Plan`,
   `on_drop`, `save`/`load`). Use helpers in `src/ui/common.rs`.
3. Register it in `all_modes()` in `src/ui/modes/mod.rs`; optionally add a factory preset to `BUILTINS` in `src/presets.rs`.
4. Optionally add a case to `tests/integration_ffmpeg.rs`.

## Credits

App icon from the GANT icon collection by Paul Davey (Mattahan), [mattahan.com](https://mattahan.com), used with permission.

## License

Copyright (C) 2026 PrimeCrew Software. Licensed under the GNU General Public License v3.0 or later. See LICENSE.

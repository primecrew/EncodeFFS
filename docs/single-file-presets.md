# Single-file presets

[Back to the guide](README.md)

These presets work on one input at a time (Join takes a list). Pick the preset, drop or browse to the file, then **Preview & run…**.

## Re-encode video

The everyday preset: H.264 video and AAC audio by default.

![The Re-encode video form with a video loaded. It shows the input and output boxes, the Trim section, the container and passthrough choices and the video codec settings.](images/main-window.png)

- **Trim**: cut time off the start and end. See [Trim and time formats](trim-and-time.md).
- **Output folder**: leave it blank to write next to the input file; the empty box says *(same as source folder)*. The **Recent** drop-down offers your Settings default output folder first, then folders you used lately. A preset you save keeps the Output folder you chose, and fills it in again when you open it. See [Output folder and Recent](#output-folder-and-recent) below.
- **Duration**: tick **Override ffprobe duration** if the reported length is wrong.
- **Container**: auto, MP4, MKV or MOV. **Passthrough** copies the video or the audio unchanged instead of re-encoding it.
- **Video codec**: H.264 (default, plays everywhere), HEVC / H.265 or AV1. The **Using:** line shows which FFmpeg does the encode. A codec your FFmpeg doesn't have is marked "(not in your FFmpeg)"; pick it and a button offers to use the app's own FFmpeg for it.
- **CRF** sets quality: lower is better quality and a bigger file. The **(?)** next to it explains the scale and suggests a range for your video. CRF numbers are not the same across codecs.
- **Preset** (encoder speed) and **Tune**. The **(?)** next to each opens a short note: a slower Preset gives a smaller file at the same quality but takes longer (with CRF it does not change the quality); Tune adjusts for the kind of content, and **none** is fine for most footage. HEVC and AV1 call the preset **Speed**.
- **Output frame rate**: leave it empty to keep the source rate, or type one (for example `30`, `29.97` or `30000/1001`). FFmpeg drops or repeats frames, so the length and audio sync stay the same.
- **Resize** (keeps the display shape, including anamorphic DVD sources), **Colour range** (full to limited range for PC/capture sources), deinterlacing (with a frame scan and a **Deinterlace anyway** override), **Crop** and **Add watermark**.
- **Audio**: AAC (default), AC3 or keep the original; bitrate, gain, compressor, optional loudness normalisation (off by default; choose a **Target** from the drop-down, or **Custom…**; see the **?** help), and an optional peak limiter (**Limit peaks**, off by default).
- **Chapters**: keep the source's, create one every N minutes, or make your own list with the **Chapter creator…**. The **Chapter wizard…** turns a messy list you paste (from a web page or a video description) into chapters. See [Chapter creator and Chapter wizard](#chapter-creator-and-chapter-wizard) below.

All audio and subtitle tracks are kept where the container allows.

![The About Preset note open next to the Preset drop-down: a slower preset gives a smaller file at the same quality but takes longer; with CRF it does not change the quality, just the size and the time.](images/preset-tip.png)

### Output folder and Recent

Every preset's **Output folder** starts blank. Blank means the same folder as the source: the input file's folder, the first slideshow image's folder, or the input folder of a batch. To write somewhere else, type a folder, use **Browse…**, or pick one from **Recent**.

![The Recent drop-down open next to the blank Output folder box. It lists C:\Videos\Encoded (default) first, then the recently used folders C:\Videos\Recordings and C:\Videos\Photos.](images/output-folder-recent.png)

- The Settings default output folder is first in the list, marked *(default)*, then the folders you used recently, newest first. How many are remembered is set in [Settings](settings.md).
- Saving a preset (**Save preset** or **Save as new preset…**) stores the Output folder on the form, and opening the preset fills it in again. Exporting a preset leaves folder paths out.
- The app never writes over an input file, even with a blank Output folder and an empty name suffix. The run confirmation flags such a name, and the output is kept under a new name or the job stops with a message.

### Chapter creator and Chapter wizard

**Chapter creator…** opens a window where you choose the chapter mode (none, automatic every N minutes, your own list, or both), edit your list, import chapters from text and see a preview.

![The Chapter creator set to Manual chapters only, with four chapters (Intro, Arriving at the lake, Setting up camp, Fishing at sunset), a green preview saying the chapters are valid, and the Save and close button at the bottom.](images/chapter-creator.png)

Your changes are kept as you edit. **Save and close** at the bottom closes the window, and closing it with **×** keeps your changes too.

**Chapter wizard…** (in the form, and above the list inside the Chapter creator) helps when you have a list of times from somewhere else:

1. **Paste your list.** The time can be at the start or the end of a line, or in brackets, as `h:mm:ss` or `mm:ss`. Bullets, numbers, dashes and citation marks such as `[1]` are cleaned off. Lines without a time are listed as skipped. You may still want to tidy a title or two afterwards.
2. **Check against the video.** Chapters past the end, times out of order and two chapters at the same time are flagged. **Sort by time** fixes the order. If you set a trim start, a box takes it off every time. These are warnings only.
3. **Use or save.** **Use these chapters and close** replaces your list, **Add to my list and close** adds to it, and **Save chapter file…** writes an FFmpeg chapter file or a simple list. **Cancel** or **×** closes the wizard without using the chapters, but keeps the pasted text for this session.

![The Chapter wizard with a pasted list. It found 5 chapters and skipped 1 line without a time, shows the times and cleaned-up titles in a table, warns that the last chapter is past the end of the video, and has Use these chapters and close, Add to my list and close and Cancel at the bottom.](images/chapter-wizard.png)

### Archive codecs

The **Archive codecs** folder holds four ready-made Re-encode presets for long-term storage: HEVC 10-bit and AV1 10-bit, each for game footage or camera footage.

## Audio & subtitles

Everything about a video's sound and subtitle tracks. The picture is never re-encoded.

![The Audio & subtitles form with a video loaded. It lists the audio track with title, language and default settings, and has sections to add, replace, extract or remove tracks.](images/audio-subtitles.png)

- **Tracks in the new file**: untick a track to remove it, edit its title and language, choose the default track, and move tracks with the arrows.
- **Add an audio track**: a commentary or second language, from an audio file or another video. Set volume, delay (if it's out of sync) and an optional mixed "main + new" track.
- **Replace audio**, **Add subtitles** (.srt, .ass, .ssa, .vtt, .sub, .sup), **Remove subtitles**.
- **Extract audio** to WAV, FLAC, MP3, AAC, Opus or the original format, and **extract subtitles** to .srt or .ass.
- **Output will have: …** sums up what the new file will contain.
- MKV takes every kind of audio and subtitle. MP4 plays everywhere but only takes some audio formats and text subtitles; the app converts or leaves things out and tells you.

An added track that is a little longer or shorter than the video is fine. Beyond the **Length tolerance** in Settings (1.5 s by default) you get a warning, but the job still runs.

## Join / stitch files

Joins several videos into one, top to bottom.

- Add files by dropping them, **Add files…** or **Add folder…**. Reorder by dragging or with the arrows, or sort by name or date.
- **Fast, lossless** (default) copies the streams. It needs files with the same format; if they differ, a warning explains how and offers **Switch to re-encode join**.
- **Re-encode** scales every file to the first one's size and frame rate, so mixed sources work.
- **One chapter per source file** is on by default, named after each file.

## Join audio files

Joins several audio files into one, top to bottom: WAV, MP3, FLAC, M4A, AAC, Opus, OGG, WMA, AC3, AIFF and phone voice notes. Voice notes include the M4A files that iPhone Voice Memos and the Samsung recorder save, older Android and Samsung `.amr`, `.awb`, `.3ga` and `.3gp` recordings, WhatsApp `.opus` and `.ogg`, and Apple `.caf`. These voice-note formats are accepted here only. Other presets work as before.

![The Join audio files form with four voice notes in the list: an AMR phone recording, two iPhone-style M4A memos and a WhatsApp Opus file. An amber note says the files will be re-encoded to M4A (AAC) because they differ in codec, sample rate or channels, with a Why it can't be lossless section below it.](images/join-audio.png)

- Add files by dropping them, **Add files…** or **Add folder…**. Reorder by dragging or with the arrows, or sort by name or by modified date (oldest first, handy for voice notes in the order you recorded them).
- A line under the list says how the files will be joined, before you run anything. **Lossless** means the audio is copied exactly. It needs every file to have the same codec, sample rate and channels, and the output format to be able to hold that audio. If not, the note turns amber, says why (the details are under **Why it can't be lossless**) and the job is re-encoded. Nothing is blocked.
- **Method:** **Lossless when possible, otherwise re-encode** is the default. **Always re-encode** converts even matching files.
- **Output format:** **Same as the first file** keeps WAV, FLAC, MP3, M4A or Opus as they are, so matching files can be joined losslessly. Anything else, such as AMR, becomes M4A (AAC). You can also choose M4A (AAC), MP3, Opus, FLAC, WAV or MKA (Matroska audio, AAC) yourself. MKA is the one place a lossless join of AMR voice notes is possible.
- When it re-encodes, every file is first converted to the same sample rate (the highest among the files) and channels (mono only if every file is mono, otherwise stereo). **Bitrate** applies to M4A, Opus and MKA, and is the default for MP3 (**Constant bitrate**). For MP3 you can also choose **Variable bitrate (VBR) quality** (V0 best, about 245 kbps average, through V9 smallest; V2, about 190 kbps, is the default quality). A **(?)** next to the choice opens a short note on what CBR and VBR mean. WAV is 16-bit (24-bit when a source is deeper) and FLAC keeps the same depth.
- If the FFmpeg in use has no MP3 encoder (libmp3lame) or no Opus encoder (libopus) and the join has to encode to that format, an amber warning says so before you run. Nothing is blocked; you can pick another output format or use the app's own FFmpeg.

![The Join audio files form with MP3 chosen as the output format and Variable bitrate (VBR) quality selected at V2 (about 190 kbps average). The note under the list says the files will be re-encoded to MP3 V2.](images/join-audio-mp3.png)

- **Advanced audio** is the same section as in the video presets: gain, compressor, loudness normalisation and the peak limiter. They change the sound, so turning any of them on re-encodes the join, and the note under the list says so.
- **One chapter per source file** is on by default, named after each file. M4A, MP3, Opus and MKA hold chapters; WAV and FLAC cannot, and the form says so.
- Only the first audio track of each file is used. A picture stored in a file (cover art) is not carried over.
- FFmpeg reads AMR itself. The app never writes AMR, so an AMR file is always an input, never the result.
- The length of an `.amr` file is estimated from its size, so chapter times for AMR files can be off by a fraction of a second.

## Other single-file presets

| Preset | What it does |
|--------|--------------|
| MP4 from still image | One image plus an audio file becomes a video. Length follows the audio or a fixed time. |
| Add Additional Audio Track | Copies the video and its audio and adds an audio file as a new track. |
| Extract audio to WAV | Saves an audio track as WAV. With several tracks you choose one, or each to its own file. |
| Replace primary audio with WAV | Copies the video and replaces its audio with a WAV file. |
| Mix audio tracks to one (MKV) | Mixes two or more audio tracks into one. The video is copied. |
| Copy subtitle tracks | Adds chosen subtitle tracks from a second file. |
| Add Watermark | Places an image on the video. Drag it into place, resize it and set the opacity. Works on files, a folder or dropped files. |
| Add chapters (no re-encode) | Copies everything and adds chapters every 5 minutes (or your own list). |

Next: [Batch re-encode](batch.md)

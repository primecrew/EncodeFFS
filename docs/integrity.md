# Analyze / check video

This tool describes a video in plain words: what kind of file it is, how long it is, the video and audio tracks, the frame rate, whether the picture is interlaced or progressive, subtitles and chapters. It can also check that the file is not damaged, by reading the whole file and decoding it.

It does not change your file. It does not make an output file.

Open it from **File › Analyze / check video…** (this was **Check a video's integrity…** before). You can also drop a video on the window once it is open. If the window is empty and the selected preset has an input file, that file is used, and a **Use the preset's input file** button offers it again if you clear the box.

## How to use it

1. Open **File › Analyze / check video…**.
2. Pick a video with **Browse…**, or drop one on the window. Any video file works.
3. A plain-English summary appears straight away, for example: "A 7-minute 11-second MKV with one DV video track, 720×480 widescreen (16:9), at 29.97 fps, interlaced (bottom field first), and one stereo 32 kHz PCM audio track. 8 chapters, no subtitles." This only reads the file's details with ffprobe, so it is quick.
4. The **Details** section below lists everything in more detail (see below).
5. To check for damage, press **Check integrity**. A progress bar shows how far it has got and how much time is left. **Cancel check** stops it at once.
6. Read the integrity result, which appears between the buttons and the details.

You can run an integrity check while other jobs are running. The app shows a short warning, but it does not stop you.

## Details

**Details** is always shown once a file has been read. It replaces the old **Show video information** fold-out, so there is only one report of what is in the file. It is information only: it is not a judgment of the file.

- **Container:** the kind of file, length, size, overall bitrate, and the title tag if the file has one. For MP4 and QuickTime files the container is named from the file's brand (for example "MP4 (brand isom)" or "QuickTime MOV (brand qt)"), not FFmpeg's generic "QuickTime / MOV" label, and compatible brands are listed. If the file's name does not match the brand (a QuickTime MOV named .mp4, for example), a note says so. It does not block you. The Remux job with MP4 output can rewrite it as a standard MP4 without re-encoding.
- **Video** (one block per video track): codec, profile and level, resolution, pixel and display shape (SAR and DAR), frame rate (and a note when the frame rate is variable, that is, when the frames are not evenly spaced), bit depth, pixel format and chroma subsampling, colour (range, primaries, transfer, matrix), HDR10, HDR10+ or HLG in plain words when flagged, the scan type the file claims (progressive, interlaced top field first, interlaced bottom field first, or not stated), bitrate, rotation, language and title.
- **Audio** (one block per audio track): codec, channels and layout, sample rate, bit depth where known, bitrate, language, title, and whether it is the default track.
- **Subtitles** (one block per subtitle track): format, whether it is text or picture, language, title, and default or forced flags.
- **Chapters** (the list folds up when there are many), attachments such as fonts in an MKV, and data streams.
- Programs, if the file has them (MPEG-TS and similar). MP4 and Matroska do not have DVD-style angles; in that case the report says "Angles: not used in this kind of file".

### Scan to be sure

Files sometimes say the wrong thing about interlacing, or say nothing. **Scan to be sure** (under the video details) decodes about 500 frames from a bit into the video (10 % in, between 2 and 60 seconds) with FFmpeg's `idet` filter and says what it saw:

- "Looks interlaced, top field first."
- "Looks interlaced, bottom field first."
- "Looks progressive."
- "Couldn't tell for sure." For example a still or very dark scene.

If the scan disagrees with what the file says, it tells you so, for example "The file says it is progressive, but the scan found interlaced video, bottom field first. Trust the scan." The scan is read-only and can be cancelled with **Cancel scan**.

![The Analyze / check video window: a plain-English summary at the top, Check integrity, and the Details section with the video and audio tracks and the "Scan to be sure" result.](images/analyze-video.png)

**Copy report** copies the summary, the details, the scan result and, if you ran it, the integrity check result as plain text.

## Reading the result

**Green: "No errors found. This file decoded cleanly from start to finish."** Every stream was read to the end and FFmpeg had nothing to say.

![The integrity window with a green result: No errors found. This file decoded cleanly from start to finish.](images/integrity-clean.png)

**Red: "Problems found. This file did not decode cleanly."** The problems are grouped and counted. Each group says what it means and where in the video it was seen, for example "at about 0:47".

![The integrity window with a red result. Groups: Damaged file structure (4 messages), The file ends early (2 messages), Damaged video frames (2 messages).](images/integrity-errors.png)

**Amber: notes.** Things like broken timestamps. The file decoded, but a player might stutter or lose sync.

The groups you can see:

- **Damaged video frames** or **Damaged audio**: some data could not be decoded. Expect glitches, grey blocks or short gaps at those places.
- **Damaged subtitles**: a subtitle track has bad data.
- **Broken timestamps** (amber): the timing inside the file is out of order. The picture and sound may drift or stutter.
- **Damaged file structure (header or index)**: the part that says where everything is has a problem. The file may not open, or not seek, in some programs.
- **The file ends early**: the file stops before its end. This is typical of an interrupted download or copy. The window compares the length the file says with the length that could be read.
- **Damaged data**: damaged data in a stream FFmpeg did not name.
- **Streams FFmpeg could not check** (amber): FFmpeg has no decoder for that stream, so it was skipped.
- **Other messages from FFmpeg**: anything else FFmpeg printed. It is amber for a warning and red for an error.

Press **Show FFmpeg's raw messages** to see the exact lines FFmpeg printed. **Copy FFmpeg's messages** copies them. **Copy summary** copies the result as plain text.

## What it can and cannot tell you

It tells you that the file reads and decodes cleanly.

It does **not** tell you whether a particular player, TV or app will play it. A clean file can still fail on a device that does not support its codec, profile or container. The check is about damage only.

It cannot repair anything. A clean result means the data is intact, not that it looks or sounds good.

Picture subtitles (PGS, DVD, DVB) are read, but not decoded.

## How it works

The tool runs the FFmpeg that the app uses (see [Settings](settings.md)). Video and audio are decoded together. Text subtitles are decoded in a second pass. The decoded data is thrown away (`-f null -`), so nothing is written anywhere. It does not stop at the first error.

A big file takes about as long as FFmpeg needs to decode it. That is usually much faster than playing it.

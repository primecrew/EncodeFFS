# Check a video's integrity

This tool checks that a video file is not damaged. It reads the whole file and decodes it, then tells you in plain words what it found.

It does not change your file. It does not make an output file.

Open it from **File › Check a video's integrity…**. You can also drop a video on the window once it is open.

## How to use it

1. Open **File › Check a video's integrity…**.
2. Pick a video with **Browse…**, or drop one on the window. Any video file works.
3. A one-line summary appears, for example "Matroska, 1:00, 1 video, 2 audio, 2 subtitle tracks".
4. Press **Check**.
5. A progress bar shows how far it has got and how much time is left. **Cancel** stops it at once.
6. Read the result. Open **Show video information** (below the result) for a full report of what is in the file.

You can run a check while other jobs are running. The app shows a short warning, but it does not stop you.

## Video information

**Show video information** is collapsed until you open it. It always sits below the integrity result (or below the Check button, if you have not run a check yet). It is information only: it is not a judgment of the file.

The report includes:

- The container, length, size, overall bitrate, and the title tag if the file has one. For MP4 and QuickTime files the container is named from the file's brand (for example "MP4 (brand isom)" or "QuickTime MOV (brand qt)"), not FFmpeg's generic "QuickTime / MOV" label, and compatible brands are listed. If the file's name does not match the brand (a QuickTime MOV named .mp4, for example), a note says so. It does not block you. The Remux job with MP4 output can rewrite it as a standard MP4 without re-encoding.
- Each video track: codec and profile, resolution, frame rate, bit depth and pixel format, colour (range, primaries, transfer), HDR10 or HLG when those are flagged, bitrate if known, title, and whether it is the default track.
- A count of audio tracks, then each one: title or name if present, language, codec, channels, sample rate, bitrate, and default or forced flags.
- A count of subtitle tracks, then each one: title, language, format in plain words (text SRT, styled ASS, picture PGS, VobSub), and default or forced flags.
- Chapters (the list folds up when there are many), attachments such as fonts in an MKV, and data streams.
- Programs, if the file has them (MPEG-TS and similar). MP4 and Matroska do not have DVD-style angles; in that case the report says "Angles: not used in this kind of file".

**Copy video information** copies the whole report as plain text.

![The integrity window with Show video information open, listing the container, video, audio and subtitle tracks under the result.](images/integrity-info.png)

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

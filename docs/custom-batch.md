# Custom pipeline and custom batches

[Back to the guide](README.md)

**Custom pipeline** lets you build a job from separate choices for video, audio and subtitles. It works on one file, or on every video in a folder.

![The Custom pipeline form set to Every video in a folder, with C:\Videos\Recordings scanned (4 files), the Output folder left blank (same as source folder), name suffix, container and trim, followed by the video settings.](images/custom-batch.png)

## One file or a folder

Under **Input & output**, choose the **Input type**:

- **Single file**: a video or audio file, in the same file box as the other presets (drop it on the box, or **Browse…**).
- **Every video in a folder**: pick the **Input folder** (drop it on the box, **Browse…** or **Recent**) and **Scan folder**. Open **Files** to tick or untick each file. Choose the **Output folder**, or leave it empty to write into the input folder; every file uses the same settings.

## The choices

- **Video**: copy, re-encode (H.264 by default, or HEVC / AV1, with CRF, speed, resize, colour range and deinterlacing), or drop. Resize uses the display shape for anamorphic sources. **Deinterlace anyway** forces the filter when detection misses a file. When the video is re-encoded, **Add watermark** and **Crop** are there too, with the same **Set up crop…** window and saved crops as Re-encode (see [Crop and saved crops](single-file-presets.md#crop-and-saved-crops)).
- **Audio**: copy all, encode all (AAC or AC3), drop, replace with a file, mix all tracks into one, or copy and add a file as an extra track. Bitrate, **Convert to mono** (when the audio is encoded; greyed out for copy), gain, compressor, optional loudness normalisation, an optional peak limiter, and a track title are available.
- **Subtitles**: **Copy as is** (MP4 converts text subtitles, because MP4 can only hold its own text format), convert text subtitles, drop, or import from a file.
- **Trim**, **chapters** (chapter creator, auto-create when missing, or remove them), **container** (same as input, MP4, MKV, MOV, M4V, M4A or MKA), **name suffix** and **faststart**.
- **Extra input options** and **extra output options** for anything else FFmpeg can do. They go before `-i` and before the output file. Put quotes around values with spaces.

## Matching files in a folder batch

When you replace audio, add an audio track or import subtitles in folder mode, the app uses the file with the same name next to each video. For example `game.mkv` gets `game.wav` or `game.srt`.

## Tips

- Check the command in **Preview & run…** before you run a big batch.
- Save a pipeline you use often as your own preset (**Save as new preset…**). See [Presets](presets.md).
- **Add chapters (no re-encode)** in the Default Presets is a ready-made Custom pipeline.

Next: [Trim and time formats](trim-and-time.md)

# Custom pipeline and custom batches

[Back to the guide](README.md)

**Custom pipeline** lets you build a job from separate choices for video, audio and subtitles. It works on one file, or on several files at once.

## One file or several

At the top, the **Input files** list works like the lists in the other presets with several files:

- Drop one or more video or audio files, or a folder, on the list, or use **Add files…** or **Add folder…**. Files are added in natural name order (file2 before file10); dropping the same files again adds nothing.
- Each file shows its details once it has been read. **✖** removes one file from the list; **Clear** empties the list.
- **One file:** choose the **Output folder** and edit the **Output file name**, as before.
- **Several files:** choose the **Output folder** (leave it empty to save each new file next to its source) and the **Name suffix**. Each file is processed on its own with the same settings. Two files that would get the same output name (same name in different folders, saved to one folder) are saved as `clip_chapters.mkv` and `clip_chapters_2.mkv`, with a note.
- When you replace audio, add an audio track or import subtitles for several files, the app uses the file with the same name next to each file. For example `game.mkv` gets `game.wav` or `game.srt`.

Drafts and presets saved before 1.5.6 still load: a saved single file goes into the list, and a saved folder from the old **Every video in a folder** choice is listed as its videos.

## The choices

- **Video**: copy, re-encode (H.264 by default, or HEVC / AV1, with CRF, speed, resize, colour range and deinterlacing), or drop. Resize uses the display shape for anamorphic sources. **Deinterlace anyway** forces the filter when detection misses a file. When the video is re-encoded, **Add watermark** and **Crop** are there too, with the same **Set up crop…** window and saved crops as Re-encode (see [Crop and saved crops](single-file-presets.md#crop-and-saved-crops)).
- **Audio**: copy all, encode all (AAC or AC3), drop, replace with a file, mix all tracks into one, or copy and add a file as an extra track. Bitrate, **Convert to mono** (when the audio is encoded; greyed out for copy), gain, compressor, optional loudness normalisation, an optional peak limiter, and a track title are available.
- **Subtitles**: **Copy as is** (MP4 converts text subtitles, because MP4 can only hold its own text format), convert text subtitles, drop, or import from a file.
- **Trim**, **chapters** (chapter creator, auto-create when missing, or remove them), **container** (same as input, MP4, MKV, MOV, M4V, M4A or MKA), **name suffix** and **faststart**.
- **Extra input options** and **extra output options** for anything else FFmpeg can do. They go before `-i` and before the output file. Put quotes around values with spaces.

## Matching files when there are several

When you replace audio, add an audio track or import subtitles for several files, the app uses the file with the same name next to each video. For example `game.mkv` gets `game.wav` or `game.srt`.

## Tips

- Check the command in **Preview & run…** before you run a big batch.
- Save a pipeline you use often as your own preset (**Save as new preset…**). See [Presets](presets.md).
- **Add chapters (no re-encode)** in the Default Presets is a ready-made Custom pipeline.

## Analyze Video

**Analyze Video** (in the Utility folder) shows what is inside one video without changing it. Drop a video on the **Video** box or use **Choose file…** above it. The report shows:

- **Overview**: file name, container, duration, file size, overall bitrate and a summary of the streams (for example `1 video · 2 audio · 1 subtitle · 2 chapters`).
- **State & notes**: plain-English notes, such as interlaced (top or bottom field first) or progressive, full range, TV range or untagged colour, HDR, variable frame rate, and how many audio tracks, subtitle tracks and chapters there are.
- **Video**: codec with profile and level, resolution, aspect ratio, frame rate, bitrate, pixel format and bit depth, colour range, primaries, transfer and matrix, and **Interlacing**: what the file's own metadata says, and the result of a frame scan (which starts by itself) with its counts. **Re-scan frames** runs the scan again.
- **Audio tracks**, **Subtitle tracks** and **Chapters**: each track numbered, with codec, channels, sample rate, bitrate, language, title and default / forced flags.

**Copy report** copies the report as plain text; **Save report…** saves it as a text file. Analyze Video does not create files otherwise, so it has no **Preview & run…** button.

Next: [Trim and time formats](trim-and-time.md)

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

![The Custom pipeline form with three videos in the Input files list.](images/custom-batch.png)

## Analyze Video

![The Analyze Video preset with a video loaded and its report.](images/analyze-video-preset.png)

**Analyze Video** (in the Utility folder) shows what is inside one video without changing it. Drop a video on the **Video** box or use **Choose file…** above it. The report shows:

- **Overview**: file name, container, duration, file size, overall bitrate and a summary of the streams (for example `1 video · 2 audio · 1 subtitle · 2 chapters`).
- **State & notes**: plain-English notes, such as interlaced (top or bottom field first) or progressive, full range, TV range or untagged colour, HDR, variable frame rate, and how many audio tracks, subtitle tracks and chapters there are.
- **Video**: codec with profile and level, resolution, aspect ratio, frame rate, bitrate, pixel format and bit depth, colour range, primaries, transfer and matrix, and **Interlacing**: what the file's own metadata says, and the result of a frame scan (which starts by itself) with its counts. **Re-scan frames** runs the scan again.
- **Audio tracks**, **Subtitle tracks** and **Chapters**: each track numbered, with codec, channels, sample rate, bitrate, language, title and default / forced flags.

**Copy report** copies the report as plain text; **Save report…** saves it as a text file. Analyze Video does not create files otherwise, so it has no **Preview & run…** button.

## Edit metadata (no re-encode)

![The Edit metadata (no re-encode) form with a video in the Files to edit list.](images/edit-metadata.png)

**Edit metadata (no re-encode)** (in the Utility folder) strips, edits or adds the metadata stored in the file itself, such as a Title or Description you don't want. Every stream is copied, so there is no quality loss, and the original file is never changed.

1. Drop one or more videos or a folder on the **Files to edit** list (or anywhere on the window), or use **Add files…** and **Add folder…**. Each row shows the length and how many metadata tags the file has.
2. With one file, the new file is named with the **Name suffix** (default `_meta`), for example `holiday_meta.mkv`, and you can change the **Output file name**. With several files, each one is saved as its own new file with the suffix, in the **Output folder** or next to the file. Two files that would get the same name are saved as `clip_meta.mkv` and `clip_meta_2.mkv`. The new file always has the same file type as the original.
3. Choose what to do:
   - **Strip all metadata** (the default) removes the file's Title, Description, Comment, Year, Artist, Genre and any other file tags. The languages of the audio and subtitle tracks, the track titles and the chapters are kept. **Also clear track titles** also removes the names of the tracks (their languages stay). **Also remove chapters** leaves the chapters out.
   - **Edit / add metadata** shows **Title**, **Description**, **Comment**, **Year / Date**, **Artist / Author** and **Genre**, plus **Other / custom tags** with a **✖** to remove a tag and **+ Add tag** for your own tag. With one file, the fields are filled in from that file. With several files, use **Load tags from first file** to fill them in; the values are written to every file in the list. Tags you don't touch stay as they are in each file. A tag that was read from the file and then emptied or removed with **✖** is removed from the new file. **Clear all other existing tags first** starts with no file tags and writes only the fields you filled in. **Clear all fields** empties the form.
4. Click **Preview & run…** to see the commands, then run.

MP4 and MOV files can only store their standard tags (such as Title, Artist, Date, Comment, Genre and Description) in the usual way. Custom tags are written in MP4's own format for extra tags; some players and media libraries only show the standard tags.

Next: [Trim and time formats](trim-and-time.md)

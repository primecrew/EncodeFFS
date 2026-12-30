# Single-file presets

[Back to the guide](README.md)

These presets work on one input at a time (Join takes a list). Pick the preset, drop or browse to the file, then **Preview & run…**.

## File boxes

Every place where a preset takes a file looks and works the same:

- **One video** (Re-encode video and the Archive presets, Mix audio tracks, Audio & subtitles, Analyze Video, and the Frameserver signpost): the same bordered drop box as the file lists. Above it are **Choose file…** and **Clear**. When it is empty, the box says **Drop a video here, or use Choose file…**. With a file, it shows one row with **✖**, the file name (hover it for the full path), its folder and the green line with its length, size and tracks (or a red line if it can't be read). A new file you drop or pick replaces the old one. **Type a path…** shows a path box if you prefer to type or paste a path.
- **One file in the two-file presets** (New audio, Subtitle source, Destination video, the still image, the watermark image and so on): a box with the file's path, **Browse…** and **Clear**. You can type or paste a path too. After the file is read, a green line under the path shows its details. A new file you drop or pick replaces the old one.
- **When a preset has two or more file boxes**, drop a file on the box you want and it goes there. For example, in **Copy subtitle tracks** a video dropped on **Destination video** goes to Destination video. Drop anywhere else on the window and the file goes where its type fits.
- **Several files** (Join / stitch files, Join audio files, Convert audio, Add Watermark, Extract audio to WAV, Custom pipeline, Batch re-encode folder, Remux, Create Slideshow): one list with **Add files…**, **Add folder…** and **Clear** above the bordered drop box. Batch re-encode folder and Remux also have a tick box for each video, so you can leave one out without removing it.

## Re-encode video

The everyday preset: H.264 video and AAC audio by default.

![The Re-encode video form with C:\Videos\Gameplay 2026-03-14.mp4 in the Input video box, with Browse…, Clear and a green line with its length, size and audio. Below are the Trim section, the output boxes, the container and passthrough choices and the video codec settings, down to the Source range line, which sits right under the Input video box.](images/main-window.png)

- **Source range**: how the black and white levels are handled. Encode FFS only reports what the file says, in a bold line: **This video is Full range (0–255)**, **This video is Limited (TV) range (16–235)** or **Range not tagged – treated as TV range**. A Limited file, like an OBS recording set to Limited, is left as it is, so blacks never turn grey from a second squeeze, and it needs no choice. A file with no range label is treated as TV range and left alone too, unless you pick **Convert to TV range** for it. A full-range file, or an RGB file (usually full range), gets a small **!** icon and nothing is pre-selected: **Preview & run…** and **Run selected preset** stay off, with the reason shown, until you pick **Convert to TV range** (squeezes to 16–235 and labels the file TV range, BT.709), **Keep full range** (leaves the levels alone and labels the file full range, BT.709) or **Keep TV range as is** (treats the file as TV; dark scenes may look crushed, but it is the right choice for an RGB file from an editor set to video levels, 16–235). Save a preset with a choice already selected and it applies it without asking. The **(?)** next to it explains this in plain words.
- **Trim**: pick where the output starts (**Start At**) and where it stops (**End At**), both times on the video itself. See [Trim and time formats](trim-and-time.md).
- **Output folder**: leave it blank to write next to the input file; the empty box says *(same as source folder)*. The **Recent** drop-down offers your Settings default output folder first, then folders you used lately. A preset you save keeps the Output folder you chose, and fills it in again when you open it. See [Output folder and Recent](#output-folder-and-recent) below.
- **Duration**: tick **Override ffprobe duration** if the reported length is wrong.
- **Container**: auto, MP4, MKV or MOV. **Passthrough** copies the video or the audio unchanged instead of re-encoding it.
- **Video codec**: H.264 (default, plays everywhere), HEVC / H.265 or AV1. The **Using:** line shows which FFmpeg does the encode. A codec your FFmpeg doesn't have is marked "(not in your FFmpeg)"; pick it and a button offers to use the app's own FFmpeg for it.
- **CRF** sets quality: lower is better quality and a bigger file. The **(?)** next to it explains the scale and suggests a range for your video. CRF numbers are not the same across codecs.
- **Preset** (encoder speed) and **Tune**. The **(?)** next to each opens a short note: a slower Preset gives a smaller file at the same quality but takes longer (with CRF it does not change the quality); Tune adjusts for the kind of content, and **none** is fine for most footage. HEVC and AV1 call the preset **Speed**.
- **Output frame rate**: leave it empty to keep the source rate, or type one (for example `30`, `29.97` or `30000/1001`). FFmpeg drops or repeats frames, so the length and audio sync stay the same.
- **Resize** (keeps the display shape, including anamorphic DVD sources), **Deinterlace (smooth motion)** (a box that is ticked only when ffprobe or a short frame scan finds interlaced video, with a line saying what was found; you can tick or clear it yourself), **Add watermark** and **Crop**. See [Crop and saved crops](#crop-and-saved-crops) below.
- **Audio**: AAC (default), AC3 or keep the original; bitrate, **Channels** (**Convert to mono** mixes every channel down to one; greyed out when the audio is copied unchanged), gain, compressor, optional loudness normalisation (off by default; choose a **Target** from the drop-down, or **Custom…**; see the **?** help), and an optional peak limiter (**Limit peaks**, off by default).
- **Chapters**: keep the source's, create one every N minutes, or make your own list with the **Chapter creator…**. The **Chapter wizard…** turns a messy list you paste (from a web page or a video description) into chapters. See [Chapter creator and Chapter wizard](#chapter-creator-and-chapter-wizard) below.

All audio and subtitle tracks are kept where the container allows.

![The About Preset note open next to the Preset drop-down: a slower preset gives a smaller file at the same quality but takes longer; with CRF it does not change the quality, just the size and the time.](images/preset-tip.png)

### Source range and Deinterlace

In Re-encode video and Batch re-encode folder, **Source range** sits right under the input file (under the file list in Batch), because it is about what that file says. **Deinterlace (smooth motion)** is in the video settings. Encode FFS reads each file and reports what it found. It only asks you when it has to.

![The top of the Re-encode video form with C:\Videos\OBS capture (full range).mkv in the Input video box. Under it, the Source range line has a yellow ! icon and the bold text "This video is Full range (0–255)", with a Choose… drop-down and a (?) next to it, and the note "Choose what to do with this video's levels before running".](images/source-range-pick.png)

Until you choose, **Preview & run…** and **Run selected preset** stay off, and the reason is shown under the button:

![Run selected preset greyed out, with the note under it: Can't run yet: see the note on the form. The form asks for a Source range choice because the video is full range.](images/source-range-run-reason.png)

A Limited (TV) range file, or a file with no range label, needs no choice: the drop-down says **Nothing to choose** and the levels are left as they are.

![The top of the Re-encode video form with C:\Videos\Mixed captures\Camcorder tape.mkv in the Input video box. Under it, the Source range line says "This video is Limited (TV) range (16–235)", the drop-down says Nothing to choose, and a note says "Already TV range, so the levels are left as they are".](images/source-range-limited.png)

The **(?)** next to the drop-down opens a note that explains the choices:

![The About Source range pop-up. It explains TV and full range, says the app only reports what it finds, and describes Convert to TV range, Keep full range and Keep TV range as is, and what a saved preset with a choice does.](images/source-range-help.png)

The **Deinterlace (smooth motion)** box (it runs FFmpeg's bwdif filter at double the frame rate, which the hover help explains) is ticked only when ffprobe, or a short frame scan, finds that the file is interlaced, and the line under it says what was found:

![The Deinterlace line in the video settings for the same camcorder clip. The box "Deinterlace (smooth motion)" is ticked, and the line under it says "Found: interlaced, bottom field first."](images/deinterlace-found.png)

### Output folder and Recent

Every preset's **Output folder** starts blank. Blank means the same folder as the source: the input file's folder, the first slideshow image's folder, or the input folder of a batch. To write somewhere else, type a folder, use **Browse…**, or pick one from **Recent**.

![The Recent drop-down open next to the Output folder box. It lists C:\Videos\Encoded (default) first, then the recently used folders C:\Videos\Recordings and C:\Videos\Photos.](images/output-folder-recent.png)

- The Settings default output folder is first in the list, marked *(default)*, then the folders you used recently, newest first. How many are remembered is set in [Settings](settings.md).
- Saving a preset (**Save preset** or **Save as new preset…**) stores the Output folder on the form, and opening the preset fills it in again. Exporting a preset leaves folder paths out.
- The app never writes over an input file, even with a blank Output folder and an empty name suffix. The run confirmation flags such a name, and the output is kept under a new name or the job stops with a message.

### Crop and saved crops

Crop cuts pixels off the edges of the picture, for example black bars, or the sides of a wide video to make it tall for TikTok. It is in every preset that re-encodes video: Re-encode (and the Archive presets), Batch re-encode folder, Join / stitch files (Re-encode method), Frameserver, Custom pipeline (when the video is encoded) and Add Watermark.

On the form, Crop is one line: **Enable cropping**, **Set up crop…** and a short summary such as "Top 140, Bottom 140: result 1920×800" (or "No crop set yet"). A warning about the crop also shows there.

![The Watermark and Crop lines on the Re-encode video form. On the Crop line, Enable cropping is ticked, with the Set up crop… button and the summary Top 140, Bottom 140: result 1920×800.](images/crop-row.png)

Ticking **Enable cropping** with nothing set opens the **Set up crop** window. **Set up crop…** opens it any time. Changes apply as you make them.

![The Set up crop window. A large preview of the video with a gold frame 140 pixels in from the top and bottom, the cut-off parts darkened and gold handles on the edges and corners. On the left, the Saved crops list with Black bars and TikTok 9:16, a box to save the numbers under a name, and Save and Delete. Under the preview are Previous and Next, Source 1920×1080, result 1920×800, the Top, Right, Bottom and Left boxes, and Done.](images/crop-window.png)

- **The preview** shows the whole picture, made smaller to fit, so a tall phone video fits too. **◀ Previous** / **Next ▶** step through four frames (20, 40, 60 and 80 % into the video). With several files, a drop-down picks the file to look at.
- **Drag a gold edge or corner** on the picture to set the crop. The pointer turns into a double arrow over an edge. The numbers follow as you drag, kept even and inside the picture.
- **Top, Right, Bottom, Left** are the pixels cut off each side. Type an exact number here; the frame on the picture follows. The source and result size are on the right above them.
- **Warnings**: an odd number shows a warning with **Round to even**. A crop that leaves nothing stops the run. A result that is not a multiple of 8 is only a note. With several files, every file is checked.
- **Done** (or **×**) closes the window. The crop is kept with the job and saved with your preset.

**Saved crops**, the list on the left of the window, keep numbers you use often, so you don't have to remember them:

- Type a name in the **Save these numbers as** box under the list (for example "TikTok 9:16") and press **Save**. If that name is already saved, the button says **Replace** and updates it.
- Click a saved crop to use its four numbers. Cropping is turned on.
- **Delete** removes the one chosen in the list. Presets that already use its numbers keep them.
- Saved crops are listed A to Z and kept in your settings, so every preset with Crop has the same list. They are in pixels, so they suit videos of the same size: a crop saved for 1920×1080 video does not fit a 1280×720 one.

### Chapter creator and Chapter wizard

**Chapter creator…** opens a window where you choose the chapter mode (none, automatic every N minutes, your own list, or both), edit your list, import chapters from text and see a preview.

**Export .txt…** saves the chapters to a `.txt` file, and **Copy** puts them on the clipboard, in the same FFMETADATA1 format the preview shows. This lets you take the chapters from one version of a movie and use them on another version: load the file again with **Import from text** › **Open .txt…**, or paste its contents into the Import from text box. **Shift all chapters by [ ] seconds**, with **Shift back (-)** and **Shift forward (+)**, moves every chapter in the list earlier or later by whole or decimal seconds, keeping the titles. Chapters that would go before 00:00:00 stay there, and **Undo shift** reverses the last shift.

**Moving chapters from one version of a movie to another** (for example from a UHD MKV to a 1080p copy that has no chapters):

1. Open the version that has the chapters in the **Chapter creator** and click **Load the file's N chapter(s)**.
2. Click **Export .txt…** to save them, or **Copy** to put them on the clipboard.
3. Open the other version in the Chapter creator.
4. Bring the chapters in with the **Chapter wizard** (**Open .txt…**, or paste them), or with **Import from text** (**Open .txt…**, or paste, then **Replace list** or **Append**). Both read the FFmpeg chapter file.
5. If the second version starts a little earlier or later, use **Shift all chapters** with **Shift back (-)** or **Shift forward (+)** by that many seconds. **Undo shift** reverses the last shift.

![The Chapter creator on a video with no chapters. Mode choices include No chapters, Automatic every n minutes, Manual chapters only and Automatic + manual, with Add row, the chapter wizard, import from text, a preview, and Save and close.](images/chapter-creator.png)

Your changes are kept as you edit. **Save and close** at the bottom closes the window, and closing it with **×** keeps your changes too.

**Chapter wizard…** (in the form, and above the list inside the Chapter creator) helps when you have a list of times from somewhere else:

1. **Paste or open a chapter list.** Several kinds of list work, and the wizard detects which one you used:
   - **Simple list:** one chapter per line, such as `0:00 Intro` or `12:30 Boss fight`. The time can be at the start or the end of a line, or in brackets, as `h:mm:ss` or `mm:ss`. Bullets, numbers, dashes and citation marks such as `[1]` are cleaned off. Lines without a time are listed as skipped. Numbered lists copied from a chapter site (such as `1`, tab, `Target`, tab, `00:00:00.000`) work too: the row numbers are left off the titles, while numbers that belong to a title, like `12 Monkeys`, stay. Tables separated by tabs, commas, semicolons, `|` or wide spaces work, with the time in any column, and a heading row is ignored. When a line has a start and an end time, the start is used. Times can also use a comma before the milliseconds (`00:05:37,086`) or look like `1h02m03s`.
   - **OGM chapter lists and Matroska chapter XML:** lists with `CHAPTER01=00:00:00.000` and `CHAPTER01NAME=Intro` lines, and chapter XML files from MKVToolNix, are read as well.
   - **Import from text** in the Chapter creator reads all of the same lists.
   - **FFmpeg chapter file (FFMETADATA1):** the format FFmpeg and the Chapter creator's **Export .txt…** use. It looks like this:
     ```
     ;FFMETADATA1
     [CHAPTER]
     TIMEBASE=1/1000
     START=0
     END=750000
     title=Intro
     ```
     A paste that starts at `[CHAPTER]`, without the `;FFMETADATA1` line, is recognised too. Other time bases, such as `TIMEBASE=1/1000000000`, are read correctly.

   Above the box, **Format** is **Auto-detect** unless you want to force **Simple list** or **FFmpeg (FFMETADATA1)**. The **(?)** beside it shows an example of each kind. **Open .txt…** opens a saved list or chapter file, and **Clear** empties the box. Under the box, a line says which format was read and how many chapters were found, for example "Detected FFmpeg chapter file (FFMETADATA1) — found 23 chapters." You may still want to tidy a title or two afterwards.
2. **Check against the video.** Chapters past the end, times out of order and two chapters at the same time are flagged. **Sort by time** fixes the order. If you set a trim start, a box takes it off every time. These are warnings only.
3. **Use or save.** **Use these chapters and close** replaces your list, **Add to my list and close** adds to it, and **Save chapter file…** writes an FFmpeg chapter file or a simple list. **Cancel** or **×** closes the wizard without using the chapters, but keeps the pasted text for this session.

![The Chapter wizard with a pasted list. It found 5 chapters and skipped 2 lines without a time, shows the times and cleaned-up titles in a table, warns that the last chapter is past the end of the video, and has Use these chapters and close, Add to my list and close and Cancel at the bottom.](images/chapter-wizard.png)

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
- With the **Re-encode** method you can also crop (see [Crop and saved crops](#crop-and-saved-crops)) and add a watermark.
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
- When it re-encodes, every file is first converted to the same sample rate (the highest among the files) and channels (mono only if every file is mono, otherwise stereo). **Bitrate** applies to M4A, Opus and MKA, and is the default for MP3 (**Constant bitrate**). For MP3 you can also choose **Variable bitrate (VBR) quality** (V0 best, about 245 kbps average, through V9 smallest; V2, about 190 kbps, is the default quality). A **(?)** next to the choice opens a short note on what CBR and VBR mean. WAV is 16-bit (24-bit when a source is deeper) and FLAC keeps the same depth. **Convert to mono** makes the joined file mono (it re-encodes, unless every file is mono already).
- If the FFmpeg in use has no MP3 encoder (libmp3lame) or no Opus encoder (libopus) and the join has to encode to that format, an amber warning says so before you run. Nothing is blocked; you can pick another output format or use the app's own FFmpeg.

![The Join audio files form with MP3 chosen as the output format and Variable bitrate (VBR) quality selected at V2 (about 190 kbps average). The note under the list says the files will be re-encoded to MP3 V2.](images/join-audio-mp3.png)

- **Advanced audio** is the same section as in the video presets: gain, compressor, loudness normalisation and the peak limiter. They change the sound, so turning any of them on re-encodes the join, and the note under the list says so.
- **One chapter per source file** is on by default, named after each file. M4A, MP3, Opus and MKA hold chapters; WAV and FLAC cannot, and the form says so.
- Only the first audio track of each file is used. A picture stored in a file (cover art) is not carried over.
- FFmpeg reads AMR itself. The app never writes AMR, so an AMR file is always an input, never the result.
- The length of an `.amr` file is estimated from its size, so chapter times for AMR files can be off by a fraction of a second.

## Convert audio

Converts audio files to another format, one file after another: WAV, MP3, FLAC, M4A, AAC, Opus, OGG, MKA, AC3 and WMA go in, and MP3, FLAC, WAV, AAC (M4A), Opus or Ogg Vorbis come out. Use it to shrink a folder of WAV files to MP3, to keep WAV recordings as smaller FLAC files without losing anything, or to make an Opus copy for a phone. Every file becomes its own job, so a failed file never stops the rest.

![The Convert audio form with two files in the list, Evening Tune.flac and Morning Walk.wav, each with its length, codec, sample rate and channels. Output format is MP3 with Constant bitrate (CBR) at 192 kb/s under the heading Convert to, then Channels, Tags and cover art, Advanced audio, the Output folder and Name suffix boxes, and Preview & run….](images/convert-audio.png)

- Add files by dropping them, **Add files…** or **Add folder…**. Each row shows the file's length, codec, sample rate and channels. Only the first audio track of a file is converted; if a file has more, a note says so.
- **Output format** has a **(?)** next to it that explains each format in plain words:
  - **MP3** plays everywhere. Choose **Constant bitrate (CBR)** (a fixed bitrate, 192 kbps by default, up to 320) or **Variable bitrate (VBR) quality** (V0 best, about 245 kbps average, through V9 smallest; V2, about 190 kbps, is a good choice). It is the same choice as in Join audio files, with the same **(?)**.
  - **FLAC (lossless)** keeps every detail and is about half the size of WAV. **Compression** 0 to 8 only changes the file size and the time it takes; the sound is identical. The default is 5.
  - **WAV (uncompressed)** is **16-bit** (CD quality, the default) or **24-bit**.
  - **AAC (M4A)** is a bitrate of 128, 160, 192 (default), 256 or 320 kbps.
  - **Opus** is a bitrate of 64, 96, 128 (default), 160, 192 or 256 kbps. It is very good for its size and is the usual choice for voice.
  - **Ogg Vorbis** is a quality from q3 to q10 (default q6, about 192 kbps).
- **Channels** are kept as they are. Tick **Convert to mono** to mix everything down to one channel.
- **Tags and cover art:** title, artist, album, track number, year, genre and comment are copied to the new file (a **(?)** explains this). A cover picture is copied too when the new format can hold one: MP3, FLAC and M4A. WAV, Opus and Ogg Vorbis files are written without the picture, and the form says so before you run. MP3 files are written with ID3v2.3 tags, which every player and car stereo reads.
- **Advanced audio** is the same section as in the other presets: gain, compressor, loudness normalisation and the peak limiter. They change the sound of every converted file.
- **Output:** the default is **(same as source folder)**: each converted file is saved next to its original. Or pick a folder with **Browse…** or the **Recent** list. **Name suffix** (empty by default) is added to each name, for example `_mp3`.
- **Your files are never overwritten.** If a result would have the same name as its source (for example an MP3 converted to MP3 in the same folder with no suffix), it is saved as `name_converted.mp3` instead, and a note under the list says so. Two files that would get the same name get `_2`, `_3` and so on.
- Converting from MP3, AAC, Opus, OGG or another lossy format to a lossy format compresses the sound a second time, which can lose a little quality. An amber note says so; nothing is blocked. For the best result start from WAV or FLAC.
- If the FFmpeg in use has no encoder for the chosen format (libmp3lame, libopus or libvorbis), an amber warning says so before you run. You can pick another format or use the app's own FFmpeg.

## Add or Replace Audio Track

Puts an audio file into a video without touching the picture. It is in the **Audio** folder.

![The Add or Replace Audio Track form with C:\Videos\Gameplay 2026-03-14.mp4 in the Video box and C:\Videos\Voice notes\Voice Memo 001.m4a in the New audio box, each with a green information line. Original audio is set to Keep the original audio tracks, with Track name, the AAC bitrate and Advanced audio below, a note that the file is already compressed, and an amber warning that the new audio is 8 min 36 s shorter than the video.](images/audio-track.png)

- **Video**: the video. Its picture is copied, never re-encoded.
- **New audio**: any common audio file: WAV, MP3, FLAC, M4A, AAC, OGG, Opus, MKA, AC3 or WMA. WAV is listed first in **Browse…**. The new audio is always encoded to AAC.
- **Original audio**: **Keep the original audio tracks** (the default) adds the new audio as another track, after the ones the video has. **Replace them** makes the new audio the only audio track.
- **Track name**, the AAC **bitrate**, **Convert to mono**, and **Advanced audio** (gain, compressor, loudness and the limiter). When you keep the original tracks, these only change the new track.
- If the new audio is more than about a second longer or shorter than the video, a warning says so. The output runs to the longer of the two (the picture holds its last frame while longer audio finishes). Nothing is trimmed and the job still runs.
- An MP3, AAC, M4A, OGG, Opus, AC3 or WMA file gets a short note that WAV or FLAC gives the best quality, because the audio is encoded again.
- **Faststart** is there for MP4.

This one preset replaces **Add Additional Audio Track** and **Replace primary audio with WAV** from earlier versions. Presets you saved from them become Add or Replace Audio Track presets with the same choice (Keep or Replace) the first time the new version starts.

## Other single-file presets

| Preset | What it does |
|--------|--------------|
| MP4 from still image | One image plus an audio file becomes a video. Length follows the audio or a fixed time. |
| Add or Replace Audio Track | Adds an audio file as a new track, or replaces the original audio with it. See [above](#add-or-replace-audio-track). |
| Extract audio to WAV | Saves an audio track as WAV, from one video or from several at once (drop any mix of videos or a folder; each gets its own WAV). With several tracks you choose one, or each to its own file. |
| Mix audio tracks to one (MKV) | Mixes two or more audio tracks into one. The video is copied. |
| Copy subtitle tracks | Adds chosen subtitle tracks from a second file. Drop each file on its own box (**Destination video** or **Subtitle source**). |
| Add Watermark | Places an image on the video. Drag it into place, resize it and set the opacity. Works on files, a folder or dropped files. |
| Add chapters (no re-encode) | Copies everything and adds chapters every 5 minutes (or your own list). Works on one file or several at once. |
| Analyze Video | Shows a detailed report on a video: codecs, tracks, colour range, interlacing and field order, subtitles and chapters. Nothing is changed. |

Next: [Batch re-encode](batch.md)

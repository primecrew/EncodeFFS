# Changelog

User-facing history for **Encode FFS** (stable edition, `master`, `Encode FFS.exe`). Developer notes are in [NOTES.md](NOTES.md).

Create Slideshow is part of this stable build (the old **Slideshow** branch is archived as `archive/slideshow`). The **Codecs** edition (optional HEVC / AV1 video and AC3 audio, H.264 + AAC remaining the default) is now also merged into this stable app. The `codecs` branch is kept for history and is tagged `archive/codecs`. The retired **Experimental UI** branch (`ui-experimental`) remains separate.

## 1.5.14 (unreleased, chapter-export-shift test branch)

- **Chapter lists: more kinds are recognised.** The **Chapter wizard** and **Import from text** in the Chapter creator now read the same lists, and accept more of them. Numbered lists copied from a chapter site, such as `1`, tab, `Target`, tab, `00:00:00.000`, load with the row numbers left off the titles. Numbers that belong to a title, such as `12 Monkeys`, `2001: A Space Odyssey` or `Apollo 13 Launch`, stay. Labels such as `Chapter 01 -`, `Ch. 2:`, `Scene 3` and `#4` are left off too; if nothing else is on the line, `Chapter 1` is kept as the title.
- **Tables and other chapter files.** Lists laid out in columns (tabs, commas, semicolons, `|` or wide spaces) work with the time in any column, and a heading row such as `Number,Title,Start` is ignored. When a line has both a start and an end time, the start is used. OGM chapter lists (`CHAPTER01=00:00:00.000` with `CHAPTER01NAME=Intro`) and Matroska chapter XML are read too. Times can use a comma before the milliseconds (`00:05:37,086`) or look like `1h02m03s`. In the Chapter wizard, the line under the box names an OGM list or Matroska XML when that is what was pasted.
- **Import from text** no longer stops with an error on a line it cannot read. Lines without a time are left out, and the chapters that were found are imported.
- Includes the 1.5.13 Chapter wizard format changes, the 1.5.12 Chapter creator export, copy and shift changes, and the 1.5.11 Trim changes.

## 1.5.13 (unreleased, chapter-export-shift test branch)

- **Chapter wizard reads FFmpeg chapter files.** Step 1 is now **1. Paste or open a chapter list**. A simple timestamp list (such as `0:00 Intro`) and an FFmpeg chapter file (FFMETADATA1, the format **Export .txt…** writes) both work, and the wizard detects which one it is. A compact row above the box has **Format** (**Auto-detect**, **Simple list**, **FFmpeg (FFMETADATA1)**), a **(?)** tip with an example of both, **Open .txt…** and **Clear**. Under the box, a line says which format was used, for example "Detected FFmpeg chapter file (FFMETADATA1) — found 23 chapters." If **FFmpeg (FFMETADATA1)** is chosen and the text is a plain list, a short message says so instead of listing every line as skipped.
- **FFmpeg chapter files from other tools.** Chapter files can use other time bases, such as the nanoseconds (`TIMEBASE=1/1000000000`) that `ffmpeg -f ffmetadata` writes, or `1/90000`. These are read correctly, and titles with escaped characters (`\=`, `\;`, `\#`, `\\`) come back as normal text. A paste that starts at `[CHAPTER]` without the `;FFMETADATA1` line is recognised too. **Import from text** in the Chapter creator uses the same reading.
- **Chapter creator.** When **Export .txt…** or **Copy** is greyed out because the video already has chapters that are not loaded yet, the hover tip says to click **Load the file's N chapter(s)** or add chapters first. The **Import from text** note mentions both simple lists and FFmpeg chapter files.
- Includes the 1.5.12 Chapter creator export, copy and shift changes, and the 1.5.11 Trim changes.

## 1.5.12 (unreleased, chapter-export-shift test branch)

- **Chapter creator: Export .txt… and Copy.** Two new buttons, **Export .txt…** and **Copy**, save the chapters as a `.txt` file or copy them to the clipboard, in the same FFMETADATA1 format the preview shows ("Show the FFMETADATA1 file"). This makes it easy to take the chapters from one version of a movie (for example a UHD MKV) and use them on another version that has none. The suggested file name is the video's name plus `-chapters.txt`. An exported file can be loaded again with **Import from text** › **Open .txt…**, and its contents can also be pasted into the Import from text box. When the video length isn't known, the manual list is exported and the last chapter is saved as 1 second long. Both buttons are greyed out until there are chapters.
- **Chapter creator: Shift all chapters.** A new row, **Shift all chapters by [ ] seconds**, with **Shift back (-)** and **Shift forward (+)**, moves every chapter in the list earlier or later by that many seconds (whole or decimal, for example `1.5` or `0.25`), keeping the titles. Chapters that would go before 00:00:00 stay at 00:00:00, and the message says how many. If any chapter ends up at or past the end of the video, the message says so (nothing is dropped). **Undo shift** puts the times back to how they were before the last shift. The list and preview update right away.
- Includes the 1.5.11 Trim changes (blank Start At and End At with grey placeholders).

## 1.5.11 (unreleased, trim-placeholder test branch)

- **Trim: blank boxes instead of 0.** Start At and End At now start empty instead of showing `0`, which some people read as "the beginning" in End At. An empty Start At shows a grey `0:00`, and an empty End At shows the video's length in grey, for example `0:31.23 (end)`, or `End of video` when the length isn't known (no file yet, Batch re-encode, several files, or Settings defaults). The grey note beside the boxes now says "Leave blank for full video". Blank means the same as `0` before: a typed `0` or `0:00` still works and turns back into the empty box when you leave it, and saved presets with `0` show the empty box. The FFmpeg commands are unchanged.

## 1.5.10 (2026-12-25)

This is the first published release since 1.5.2. It includes everything added in the 1.5.3 through 1.5.10 builds.

### Trim: Start At and End At

- **Trim: Start At and End At, side by side.** In Re-encode video (and the Archive presets), Batch re-encode folder, Custom pipeline and the Settings defaults, **Trim** (at the normal text size) has **Start At** and **End At** next to each other on one row. Both are times on the video itself: Start At is where the output starts (`0` = the beginning), and End At is where it stops (`0` = the end). For example, Start At = `5:00` and End At = `15:00` keeps 5:00 to 15:00. A small grey note says "0 = start / end of video". This replaces the old **From Start** / **From End** boxes, where From End was how much to cut off the end.
- A **Length** line under the boxes shows what is kept, for example "Length 0:10 (0:05 to 0:15 of 1:00)", "Length 0:55 (0:05 to end of 1:00)" or "Length 1:00 (full video)". When the video length isn't known (no file yet, or Batch re-encode), it shows the times only, for example "Length 0:10 (0:05 to 0:15)" or "0:05 to end of video".
- If End At is not after Start At, a warning and a pop-up say "End At (…) must be after Start At (…). Leave End At at 0 to keep to the end." and the job does not run. This also applies when the video length isn't known, including Batch re-encode. If Start At is at or past the end of the video, a warning and a pop-up say so. If End At is past the end of the video, the output stops at the end and a warning says so (the job still runs).
- Older saved presets, drafts and Settings still load: those from before 1.5.9 with the old **From End** value, and saves from the 1.5.9 test builds with **Trim 2 (Length)**. Neither value is turned into an End At time, so End At starts at `0` (keep to the end). Start At keeps its old value. Check End At if an old preset cut time off the end or kept a set length.
- With no trim (both boxes at `0`), the output is exactly as before.

### New presets

- **Analyze Video** (Utility). Shows a detailed, easy-to-read report on one video: an overview (container, duration, size, bitrate, streams), plain-English notes, the video codec with profile and level, resolution, aspect ratio, frame rate, pixel format and bit depth, colour details and range, and interlacing with the field order, both from the file's metadata and from a frame scan that starts by itself (with **Re-scan frames**). Every audio track and subtitle track is listed with its language, title and flags, plus the chapters. **Copy report** copies the report as text and **Save report…** saves it as a text file. It only shows information, so it has no **Preview & run…** button. It was first added as **Video report** and is now called **Analyze Video**.
- **Edit metadata (no re-encode)** (Utility). Strips, edits or adds the metadata stored in a file, such as an unwanted Title or Description, without re-encoding. Drop one or more videos or a folder on the **Files to edit** list (**Add files…**, **Add folder…**, **Clear**, remove for each file). Each file is saved as a new copy with the same file type and the name suffix (default `_meta`); with one file you can change the **Output file name**, and two files that would get the same name are saved as `clip_meta.mkv` and `clip_meta_2.mkv`. **Strip all metadata** (the default) removes the file's Title, Description, Comment, Year and other file tags, while keeping the track languages, track titles and chapters. **Also clear track titles** removes the track names too (languages stay), and **Also remove chapters** leaves the chapters out. **Edit / add metadata** shows Title, Description, Comment, Year / Date, Artist / Author and Genre, plus other and custom tags with **✖** and **+ Add tag**. One file fills the fields in from the file; for several files, **Load tags from first file** does the same, and the values are written to every file. Tags you don't touch stay as they are; a tag read from the file that you empty or remove is removed. **Clear all other existing tags first** writes only the fields you filled in.
- The app now ships with **23** built-in presets.

### Several files at once

- **Extract audio to WAV takes several videos at once.** Drop or add any mix of MP4, MKV, MOV and other videos, or a folder, and they are listed with **Add files…**, **Add folder…**, **Clear** and a remove button for each file. Each video's audio is saved as its own 16-bit WAV, next to the video or in the output folder you choose, with the name suffix (for example `clip_audio.wav`). Two videos that would get the same WAV name (same name in different folders, saved to one folder) are saved as `clip_audio.wav` and `clip_audio_2.wav`, with a note. A video without audio is skipped with a note; the others still run. **Default track** and **Each track to its own WAV** work for every video. **A specific track** takes the same track number from every video; a video that has no such track gives its default track instead, with a warning. With one video everything works and looks as before, including the **Output file name** box, and the FFmpeg command is unchanged. Drafts and presets saved before this still load.
- **Custom pipeline takes several files at once.** Custom pipeline and **Add chapters (no re-encode)** now use the same file list as Extract audio to WAV: drop any mix of files or a folder, or use **Add files…** and **Add folder…**, with **Clear** and a remove button for each file. Files are added in natural name order, and dropping the same files again adds nothing. With one file everything works as before, including the **Output file name** box, and the FFmpeg command is unchanged. With several files, each file is processed on its own with the same settings and saved with the **Name suffix**, in the output folder or next to the file; two files that would get the same output name are saved as `name_chapters.mkv` and `name_chapters_2.mkv`, with a note. The old **Input type** choice (Single file / Every video in a folder) is gone. Drafts and presets saved before this still load: a saved single file goes into the list, and a saved folder is listed as its videos.

### Drag and drop

- **One drag-and-drop box everywhere.** The single-video presets now use the same bordered drop box as the file lists: a heading, **Choose file…** and **Clear** above a full-width box that says **Drop a video here, or use Choose file…** when empty, and shows the file with **✖**, its name, folder and details when filled. This applies to **Re-encode video** (and the four Archive presets), **Mix audio tracks to one (MKV)**, **Audio & subtitles**, **Analyze Video** and the **Signpost .avi** in **Frameserver (AviSynth)**. Dropping a file anywhere on the window still works, and **Type a path…** shows a path box for typing or pasting a path. Saved drafts and presets load as before.
- **Batch re-encode folder and Remux use the file list.** Both now show the same list with **Add files…**, **Add folder…** and **Clear**, so you can mix videos and folders from different places. Each video keeps its tick box, and **All** / **None** tick or untick them all. A blank Output folder still writes next to the videos, in the folder they came from. Older drafts that had an Input folder or Source folder load with that folder's videos in the list.
- **Create Slideshow** draws its empty drop box with the same shared look as the others.
- **Dropping a file onto a file box:** a file dropped on a preset's file box that was not drawn at that moment is now sorted by the preset like a drop anywhere else on the window, instead of being ignored.

### Frameserver Editor levels

- **Frameserver: Editor levels.** A new **Editor levels** row right under the signpost asks what black and white levels your editor sends, because a signpost can't be checked for this: **Video levels (16–235)** (Vegas projects set to 8-bit or 32-bit floating point "video levels") or **Full range (0–255)** (Vegas "full range" projects and most other editors, such as Premiere Pro, DaVinci Resolve and After Effects). For full range, choose **Convert to TV range (16–235)** (best for TVs, Plex and web players) or **Keep full range (0–255)**. The app then sets the colour matrix and the range label so the picture is squeezed once at most and the label matches the picture. Until you choose, a small **!** icon and a bold line ask for it and **Preview & run…** stays off with the reason shown (when the script converts to YUV). A preset saved with a choice uses it without asking. The **Colour matrix** list and the **Convert full range to TV range** box are still there for manual control; a choice that disagrees with Editor levels shows a warning with a **Use the colour matrix that matches** button, and the encode still runs if you keep it. The matrix names now say what they do ("PC.709 – HD, levels pass through unchanged", "Rec709 – HD, squeezes full range to TV range"), and the help no longer assumes Vegas.
- **Older Frameserver presets:** a preset that used Rec709 (or Rec601, Rec2020, or no matrix), or PC.709 with **Convert full range to TV range** ticked, loads as **Full range** with **Convert to TV range** and makes the same file as before. A preset that used PC.709 on its own (used both for Vegas video levels and for full range kept) asks once; after you choose, the picture is the same as before.
- **Fixed: frameserved video levels were labelled full range.** With PC.709 (the default), the picture was right but the file said it was full range, so players and TVs that read the label showed grey blacks. With **Video levels** the file is now labelled TV range. FFmpeg 7.1 and newer also convert a picture to match its label on their own, and AviSynth+ marks a PC.709 picture as full range, so the app now tells FFmpeg what the levels really are first; nothing is squeezed a second time. At 10-bit, video levels are scaled as TV levels (64–940).
- **Fixed: RGB files in Re-encode video and Batch re-encode folder.** FFmpeg ignores the input range for RGB, so **Keep TV range as is** squeezed an RGB file a second time (black 16 became 30). It now passes 16–235 through unchanged and labels the file TV range, which is the right choice for an RGB file rendered from an editor set to video levels. **Convert to TV range** and **Keep full range** gave the right levels before; all three now also use BT.709 colours for RGB (FFmpeg used BT.601 before, which shifted reds and greens slightly against the BT.709 label). The status line now says "This video is RGB, which is usually Full range (0–255)". YUV files are unchanged.

### Installer

- **Installer: "Start Encode FFS now" starts the app as a normal user.** At the end of the Windows installer, ticking **Start Encode FFS now** used to start Encode FFS with the installer's Administrator rights when it was installed or updated for all users. Windows then blocked dragging files from File Explorer into the app (the "no" symbol). It now launches Encode FFS through Windows Explorer, so the app always starts as a normal user and drag-and-drop works right away.

## 1.5.2 (2026-12-14)

- **Source range (Re-encode video and Batch re-encode folder):** the **Colour range** checkbox is replaced by a **Source range** row with a **(?)** that explains it in plain words. The app only reports what it finds, in a bold coloured line: "This video is Full range (0–255)", "This video is Limited (TV) range (16–235)" or "Range not tagged – treated as TV range". A Limited file needs no choice and is left as it is, so its blacks are never squeezed twice and turned grey; a file with no range label is treated as TV range and left alone unless you pick Convert to TV range. A full-range file (or RGB video such as a Vegas frameserve) is marked with a small **!** icon and has nothing pre-selected; **Preview & run…** and **Run selected preset** stay off, with the reason shown beside them, until you pick **Convert to TV range**, **Keep full range** or **Keep TV range as is**. A preset saved with a choice applies it without asking. **Keep full range** is new: it leaves the levels alone and labels the new file full range (0–255), BT.709, for H.264, HEVC and AV1, including 10-bit and GPU encoding. In Batch, every file is checked, the row counts how many are full and how many are TV range, and one pick covers the full-range files while the others are left alone. Presets saved with the old checkbox ticked load as **Convert to TV range**; ones saved on Auto load with no choice. The Frameserver and the other presets are unchanged. The **Source range** row now sits right under the **Input video** box in Re-encode video (under the file list in Batch re-encode folder), where the file's report is, instead of far down the video settings.
- **Fixed: leaving a full-range file as it was labelled the new file TV range.** The result is no longer tagged limited range when the levels were not converted; use **Keep full range** to keep the levels and have the label match.
- **Fixed: Deinterlace was ticked for progressive video.** In Re-encode video and Batch re-encode folder the box showed as ticked on every file because the preset's switch was on by default, not because the file was interlaced. Now the box is ticked only when ffprobe (or the frame scan) says the file is interlaced (top or bottom field first), a line under it says what was found, and you can tick or clear it yourself. A box you set is kept in a saved preset, and a preset saved before this change keeps following the file unless the box was cleared. **Deinterlace anyway** is folded into the same box. The box is now called **Deinterlace (smooth motion)** in Re-encode video and Batch re-encode folder (and in the other presets that have it); the hover help still explains the bwdif double-rate filter behind it. In Batch, the line under it reads "1 of the 4 videos is interlaced".
- **Convert audio:** a new built-in preset in the Audio folder that converts audio files (WAV, MP3, FLAC, M4A, AAC, OGG, Opus, MKA, AC3, WMA) to MP3, FLAC, WAV, AAC (M4A), Opus or Ogg Vorbis, one file after another. MP3 has the same **Constant bitrate (CBR)** or **Variable bitrate (VBR) quality** choice as Join audio files; FLAC has a compression level, WAV is 16 or 24-bit, and AAC, Opus and Ogg Vorbis have a bitrate or quality list. **(?)** buttons next to **Output format**, the MP3 choice and **Tags and cover art** explain each option in plain words. Titles, artist, album and the other tags are copied, and cover art is kept in MP3, FLAC and M4A files (MP3 tags are written as ID3v2.3). **Convert to mono** and the **Advanced audio** options (gain, compressor, loudness, limiter) are there too. Results go next to the originals by default, with an optional **Name suffix**, and a file is never overwritten: a result with its source's name is saved as `name_converted`. Converting one lossy format to another shows a warning, never a block. Existing preset lists pick the new preset up on their own, and the list now has 21 built-in presets. The form has one clear **Output format** label (its section is headed **Convert to**).
- **Dropping a file onto a file box:** a file dropped on a preset's file box that was not drawn at that moment is now sorted by the preset like a drop anywhere else on the window, instead of being ignored.

## 1.5.1 (2026-12-12)

- **Icon credit:** Help › About, the README, the COPYRIGHT file and the user guide now credit the app icon to Paul Davey (Mattahan) and the GANT icon collection, used with permission.

## 1.5.0 (2026-12-11)

Preset folders and Favorites, one Add or Replace Audio Track preset, the same file box everywhere, Crop in its own window with draggable edges and saved crops, Convert to mono, and a refreshed user guide.

### New
- **Preset folders:** the Default Presets now start in folders (Video, Archive codecs, Audio, Create, Utility), A to Z inside each. A preset you already put in your own folder stays there, and the folders open and close as before. Right-click a folder name and choose **Rename folder…** (Default or User Presets); renaming to a name that already exists merges the two folders. User Presets are also listed A to Z inside their folders, and only Favorites can be moved by hand with the arrows.
- **Add or Replace Audio Track:** the two presets **Add Additional Audio Track** and **Replace primary audio with WAV** are now one preset in the Audio folder. Pick the video and the new audio (any common audio file: WAV, MP3, FLAC, M4A, AAC, OGG, Opus, MKA, AC3 or WMA), then choose **Keep the original audio tracks** (the default: the new track is added after the existing ones, as before) or **Replace them** (the new audio is the only audio track). The new audio is always encoded to AAC. Both choices have a **Track name**, the AAC bitrate, and the **Advanced audio** options (gain, compressor, loudness, limiter); when you keep the originals, those options only change the new track. Faststart is still there for MP4. The picture is copied, never re-encoded.
- **Audio length warning:** if the new audio is more than about a second longer or shorter than the video, a warning says so and explains that the output runs to the longer of the two (the picture holds its last frame while longer audio finishes). Nothing is trimmed, and you can still run it.
- **Compressed audio note:** when the new audio is an MP3, AAC, M4A, OGG, Opus, AC3 or WMA file, a short note says WAV or FLAC gives the best quality, because the audio is encoded to AAC.
- **Your old presets keep working:** the first time this version starts, presets you saved from either old preset become **Add or Replace Audio Track** presets (Keep or Replace as before), and the form you last had open carries over. A favorite **Replace primary audio with WAV** becomes a favorite of your own called **Replace audio track**. This is done once.
- **Custom pipeline:** the replace-audio choice no longer says "WAV" in its warning ("all of them are replaced by the new audio"). It already accepted any audio file.
- **The same drop box for files everywhere:** every place where you give a preset a file now looks and works the same. A preset that takes one file (Re-encode video, Extract audio to WAV, Mix audio tracks to one, Audio & subtitles, Frameserver, Add or Replace Audio Track, MP4 from still image, Copy subtitle tracks, Custom pipeline, Create Slideshow's audio, the watermark image) has a bordered box with the file's path, **Browse…**, **Clear** and the green file details under it. You can still type or paste a path. A new file you drop or pick replaces the old one. Presets with several files (Join / stitch files, Join audio files, Add Watermark) share one list with **Add files…**, **Add folder…** and **Clear**, and Join and Join audio files keep their sort buttons and reordering. Input folders (Batch re-encode folder, Remux, Custom pipeline in folder mode) keep their **Recent** list inside the same kind of box. Nothing about what is saved in your presets or what FFmpeg is asked to do has changed.
- **Drop a file on the box you mean:** when a preset has more than one file box, drop a file on the box you want and it goes there. For example, in Copy subtitle tracks a video dropped on **Destination video** goes to Destination video, not to Subtitle source. Drop anywhere else on the window and it is sorted by file type as before.
- **Crop opens in its own window:** in every preset that has Crop (Re-encode video, Batch re-encode folder, Join / stitch files, Frameserver, Custom pipeline, Add Watermark), Crop is now one tidy line: **Enable cropping**, **Set up crop…** and a short summary such as "Top 140, Bottom 140: result 1920x800". Ticking **Enable cropping** with nothing set opens the window for you, as Watermark does. The window shows the whole picture (a tall phone video fits too, with nothing to scroll), **Previous** / **Next** to look at other frames, the Top, Right, Bottom and Left numbers, the source and result size, any warning with **Round to even**, and **Done**. Changes apply as you make them. Drag the gold edges or corners on the picture to set the crop, or type exact numbers; the two stay in step. Dragging is smooth: the picture stays put while you drag, and the edge you grabbed follows the pointer until you let go. What is saved in your presets and what FFmpeg is asked to do are unchanged.
- **Saved crops:** in the list on the left of the Crop window, give the numbers a name (for example "TikTok 9:16") and press **Save**, so you never have to remember them. Click a saved crop to use its four numbers (and turn cropping on). Saving under a name you already have replaces it (**Replace**); **Delete** removes one. They are listed A to Z, kept in your settings, and the same list is there in every preset with Crop. Saved crops are in pixels, so they suit videos of the same size.
- **Convert to mono:** a **Convert to mono** box in the Audio section mixes every audio channel down to one (FFmpeg `-ac 1`). It is in every preset that uses the shared audio options: Re-encode video (and the Archive presets), Batch re-encode folder, Join / stitch files (Re-encode method), Frameserver, Custom pipeline, MP4 from still image, Create Slideshow, Add Watermark, Add or Replace Audio Track and Join audio files. It is off by default, so existing presets and commands stay as they were. When the audio is copied unchanged (Passthrough copies audio, Audio codec **Keep original audio**, or Custom pipeline **Copy all tracks**), the box is greyed out. In Add or Replace Audio Track with **Keep the original audio tracks**, only the new track becomes mono; the original tracks are copied as they are.
- **User guide refreshed:** the help pages and screenshots now show the preset folders (20 Default Presets), the file boxes, Add or Replace Audio Track, the Crop line with the Set up crop window and its Saved crops list, and Convert to mono. New sections: **File boxes**, **Crop and saved crops** and **Add or Replace Audio Track** (Single-file presets), and the list of Default Preset folders (Presets).

## 1.4.0 (2026-12-09)

A Join audio files preset (with MP3 CBR or VBR), Analyze / check video, a Chapter wizard, Save and close for the chapter windows, and output folders that default to the source folder with a Recent list.

### New
- **Join audio files:** a new built-in preset that joins several audio files into one, top to bottom. It takes WAV, MP3, FLAC, M4A, AAC, OGG, Opus, MKA, AC3, WMA and AIFF, plus phone voice notes: the M4A files from iPhone Voice Memos and the Samsung recorder, older `.amr`, `.awb`, `.3ga` and `.3gp` recordings, WhatsApp `.opus` and `.ogg`, and Apple `.caf`. Those voice-note types are accepted only in this preset. A line under the list says whether the join will be lossless (the audio is copied exactly) or re-encoded, and why. It is lossless when every file has the same codec, sample rate and channels and the output format can hold that audio. Otherwise the files are converted to one sample rate and channel layout and re-encoded, and the job still runs. **Output format** is the same as the first file by default, or M4A (AAC), MP3, Opus, FLAC, WAV or MKA. The gain, compressor, loudness and limiter controls are the same **Advanced audio** section as elsewhere; turning any of them on re-encodes the join. Chapters are written per file for M4A, MP3, Opus and MKA. AMR is only ever read, never written.
- **MP3 constant or variable bitrate (Join audio files):** when the output is MP3 and the join is re-encoded, choose **Constant bitrate (CBR)** (a fixed bitrate, the default) or **Variable bitrate (VBR) quality** (LAME V0 best, about 245 kbps average, through V9 smallest; V2, about 190 kbps, is the default quality). A **(?)** next to the choice explains the difference: CBR gives a predictable size and plays in the most places; VBR gives better quality per megabyte.
- **Encoder check:** if the FFmpeg in use has no MP3 encoder (libmp3lame) or no Opus encoder (libopus) and the join needs one, an amber warning says so before you run. The job is not blocked.
- **Analyze / check video:** **File › Check a video's integrity…** is now **File › Analyze / check video…**, one window for both jobs. As soon as you pick or drop a video, a plain-English summary appears, for example "A 7-minute 11-second MKV with one DV video track, 720×480 widescreen (16:9), at 29.97 fps, interlaced (bottom field first), and one stereo 32 kHz PCM audio track. 8 chapters, no subtitles." The **Details** section lists the container and every video, audio and subtitle track, chapters, attachments and data streams in plain words. If the window is empty, it uses the selected preset's input file. **Scan to be sure** is an optional, short check of about 500 frames that says whether the picture really looks interlaced (and which field first) or progressive, and notes when that disagrees with what the file says. **Check integrity** is the same full-decode check as before, with progress, **Cancel check**, plain-English error groups and the cut-off (truncation) flag. **Copy report** copies everything as plain text. Nothing is changed and no file is written.
- **Chapter wizard:** a new **Chapter wizard…** button (next to **Create chapters…** when the input has no chapters, next to **Chapter creator…**, and above the manual chapter list inside the creator) turns a messy pasted list into chapters in three steps. **1. Paste your list** from a web page, a video description or your notes: the time can be at the start or end of a line, or in brackets, as `h:mm:ss` or `mm:ss`; bullets, list numbers, dashes and citation marks such as `[1]` are cleaned off; lines without a time are listed as skipped; a table shows each time and title. **2. Check against the video:** chapters past the end, times out of order and duplicate times are flagged, **Sort by time** fixes the order, a trim start can be taken off every time (on by default when a trim start is set), and a missing 00:00:00 chapter can be added as "Start". These are warnings only. **3. Use or save:** **Use these chapters and close** replaces the manual list, **Add to my list and close** adds to it, and **Save chapter file…** writes an FFmpeg chapter file or a simple list like `00:12:30 Boss fight`.
- **Preset and Tune help:** a **(?)** next to the encoder **Preset** (H.264), **Speed** (x265 and SVT-AV1) and **Tune** opens a short note. Preset and Speed trade encoding time for file size and do not change the quality when you use CRF. Tune adjusts for the kind of content; **none** is fine for most footage, and **grain** suits camcorder tape or film grain.

### Changed
- **Output folder starts blank, with a Recent list:** every preset's **Output folder** starts blank when the app starts and after File › New, instead of showing the last used folder. A blank Output folder means "same folder as the source" (the folder of the input file, the first slideshow image, or the input folder), and the empty box says *(same as source folder)*. Next to **Browse…** a **Recent** drop-down lists the Settings default output folder first, then folders you used recently. Batch re-encode and Custom pipeline in folder mode no longer ask for an output folder; blank writes into the input folder (the app still refuses to overwrite an input file). Saving a preset stores the Output folder chosen on the form, and opening that preset fills it in again. Exporting a preset still leaves folder paths out.
- **Save and close for the chapter windows:** the **Chapter creator** has a **Save and close** button at the bottom. Your chapter changes are kept as you edit, and closing with × keeps them too. In the **Chapter wizard**, closing with × or **Cancel** does not use the pasted chapters, but the pasted text is kept for this session.
- **Subtitles:** in Custom pipeline, the subtitle action **Copy (MP4: text -> mov_text)** is now labelled **Copy as is (MP4 converts text subs)**.

### Fixed
- **Updates:** the library that unpacks the portable update zip and the FFmpeg download zip was updated to close three known security holes in the older version. A zip that tries to write outside the extract folder is still refused, and a zip that contains a shortcut or link is now refused as well. This does not change how videos are encoded.

## 1.3.0 (2026-12-05)

Loudness normalisation and a peak limiter, better handling of DVD rips, FFmpeg 9.1 frameserve support, FFmpeg rollback, and a read-only integrity checker.

- **Advanced audio:** Gain, the compressor, **Normalise loudness** and **Limit peaks** sit under an **Advanced audio** heading, collapsed by default. Codec and bitrate stay outside it. Loudness (off by default) is a two-pass EBU R128 `loudnorm` with common targets (-14, -16, -23 and -24 LUFS, plus Custom). **Limit peaks** is a hard peak limiter at the end of the chain. A one-line summary shows the active steps (Gain → Compressor → Loudness → Limiter). Copied audio ignores these; the job still runs, with a warning.
- **Deinterlace:** if ffprobe does not already report interlaced video, a short frame scan (`idet`) runs when the file is probed. The Source panel then says **Scan: interlaced (detected by frame scan)**, and the deinterlace box is no longer greyed out. **Deinterlace anyway** forces the filter when detection misses a file (off by default). This helps typical DVD rips.
- **Resize:** anamorphic sources (typical 4:3 DVD rips such as 720×480) are resized to the display shape, for example 1440×1080, and tagged square (`setsar=1`). A short note appears when this correction applies. Square-pixel sources are unchanged.
- **Frameserve + FFmpeg 9.1:** FFmpeg 9.1 no longer opens `.avs` scripts from the file name alone. The app now passes `-f avisynth` when it encodes or tests a frameserve script, so the app-managed FFmpeg works the same as older builds. If the selected FFmpeg has no avisynth demuxer, Frameserver shows a warning and still lets you start the job. Your own FFmpeg folder is not changed.
- **App-managed FFmpeg versions:** the app keeps the current build and up to two older ones (three in all) and removes older copies automatically. File › Settings › **App-managed FFmpeg version** and **Help › Roll back FFmpeg…** list them. If you stay on an older build, the update bar offers **Skip this version**. A failed job mentions rollback when a previous build is kept (warn, don't block). Your own FFmpeg folder is not changed.
- **Check a video's integrity:** **File › Check a video's integrity…** opens a small window. Pick or drop any video, read a one-line summary, then press **Check**. FFmpeg reads and decodes the whole file (`-f null -`) without writing or changing anything. A progress bar shows time remaining, and **Cancel** stops it. The result is plain English: a green "No errors found…" or a red or amber list of grouped problems (damaged frames, broken timestamps, a damaged header or index, a file that ends early). **Show video information** (collapsed by default) lists tracks, chapters and other details. MP4 and QuickTime files are named by their brand (for example "MP4 (brand isom)" or "QuickTime MOV (brand qt)"), not FFmpeg's generic "QuickTime / MOV" label. If the file name does not match the brand, a note says so and points to Remux with MP4 output; the note does not block. The check is about damage, not whether a particular player or TV will play the file.

## 1.2.2 (2026-12-03)

Clearer FFmpeg update wording, a link to the project on GitHub, and help fixes.

- **FFmpeg updates:** the update bar and the FFmpeg updates dialog now show the installed and newest builds the same way, as a release name and build date, for example "n9.1 built 2026-12-03" (you have n9.1 built 2026-11-30). A newer build of the same release still counts as an update.
- **Help:** **Help › About** and **Help › Encode FFS on GitHub** open the project on GitHub. The F1 help lists **Archive codecs** (not the old Experimental codecs name). When automatic FFmpeg checks are off, the updates dialog names the current **Automatically check for FFmpeg updates** option. The user guide and README describe which video files you can open, including FLV and unusual extensions.

## 1.2.1 (2026-12-02)

A broader set of video files, and a small Settings cleanup.

- **Video files:** dragging, opening, or adding a video now accepts the usual containers FFmpeg can read, including FLV, F4V, WebM, MPEG/TS (TS, M2TS, MTS), WMV, VOB, 3GP, OGV, RM, MXF and others, as well as AviSynth and VapourSynth scripts. The file picker lists them under **Video files**, with **All files (*.*)** as well. If you drop a file whose extension isn't in that list (and isn't a known audio, image or subtitle type), it is still added, with a note that FFmpeg will check the file. Folder scans still look for the usual video extensions, so a folder of mixed files does not pick up every .txt. Remux still does not take AviSynth or VapourSynth scripts.
- **Settings:** the **Remove leftover FFmpeg from the old folder…** button is gone. Stale `.ffmpeg-update-*` staging folders are still cleaned automatically. Your own FFmpeg folder is not touched.

## 1.2.0 (2026-12-01)

The naming cleanup, the app updater, crash logs, and a few fixes since 1.1.0.

- **Product name:** the program is **Encode FFS** everywhere you see it (window title, Start menu, Add/Remove Programs, portable settings files). Older portable files named `FFmpegEncoder.settings.json` (and the matching presets, layout and log files) are renamed on first run. An existing installed copy is upgraded in place; the old Add/Remove Programs entry is replaced so there is not a duplicate.
- **Check for updates:** Help › **Check for updates…** looks on GitHub for a newer Encode FFS (the latest release, not a draft or pre-release). **Automatically check for updates** in File › Settings… › Updates is on by default (at most once a day). A bar offers **Update now**, **Skip this version** and **Later**, with a link to the release notes. Installed copies download the setup and run it into the same folder (you may see a Windows prompt if the app was installed for everyone). Portable copies download the zip, keep your settings, and restart. Updating is disabled while jobs are running. This is separate from **Automatically check for FFmpeg updates**.
- **Crash log:** if the app hits an unexpected error, it writes a timestamped log (the message, location, backtrace, app version and OS — nothing is sent anywhere) in the logs folder, then shows a message saying where that log is. Help › **Open logs folder** opens that folder: next to the program for a portable copy, or `%APPDATA%\PrimeCrew Software\Encode FFS\logs` for an installed copy.
- **GPU heading:** the Video section heading names the GPU encoder in use (for example `h264_nvenc`) when GPU encoding is on and the test passed, not the CPU encoder.
- **Leftover FFmpeg:** if a previous version left a copy in `%LOCALAPPDATA%\FFmpegEncoder\ffmpeg` after moving to the current folder, the log mentions it and File › Settings… › App-managed FFmpeg location has **Remove leftover FFmpeg from the old folder…**. The FFmpeg in use and your own FFmpeg folder are not touched. One rollback backup (`bin.previous`) is kept.

## 1.1.0 (2026-11-26)

Everything since 1.0.0, in short. The release-candidate entries below have the details.

**Encoding**

- **GPU encoding** (File › Settings… › Encoding hardware), off by default. The app tests your FFmpeg for NVIDIA (NVENC), Intel (Quick Sync) and AMD (AMF) encoders and, with **Use my GPU**, re-encodes H.264, HEVC and AV1 on the GPU. If a GPU encode fails, that file is encoded again on the CPU. With it off, commands are exactly as before.
- **Codec fallback:** codecs your FFmpeg doesn't have stay selectable, marked "(not in your FFmpeg)", with a **Use the app's own FFmpeg for <codec>** button. A (?) next to "Using:" explains which FFmpeg a job uses.
- **Crop** and **Add watermark** on every preset that re-encodes video, and a new **Add Watermark** preset. Crop has one large preview with Previous / Next; the watermark box is **Maintain Aspect Ratio**.
- **Fast start (web streaming)** is only offered for MP4, MOV and M4V outputs.
- **Frameserver: the audio stays in sync when the frame rate changes.** The old script frame-rate option (which changed the speed) is gone; **Output frame rate** is the only control.

**Forms**

- **Time boxes** accept seconds, mm:ss or hh:mm:ss (for example `84.5`, `12:30`, `1:02:03`). FFmpeg still gets plain seconds.
- **Trim** is a heading with **From Start** and **From End** rows (in Re-encode, Batch, Custom and Settings). Re-encode shows the **New length**. An invalid time, or a trim that removes the whole video, opens a pop-up and the box goes back to its last good value.
- **Input boxes start blank** when the app starts: single-file presets no longer bring back the previous input file or output name. Folder-based presets keep their folders. **Browse…** opens in the folder of the last input you used.
- **Right padding:** scroll bars no longer cover controls, and **Browse…** / **Recent** stay inside the panel at every text size.
- Menus stay on one line at every text size.

**FFmpeg**

- **FFmpeg to use** (File › Settings…): choose **My FFmpeg** (your own folder) or **App's FFmpeg** (the copy the app downloads and updates) with one click. Each shows its version and what it supports, for example HEVC, AV1, AC3 and the GPU encoders. The app remembers your own folder, so switching back loses nothing, and your own FFmpeg folder is never changed.
- The FFmpeg version at the top right is a drop-down with the same choice and **FFmpeg settings…**.
- **Switch to the app-managed FFmpeg** and installing an FFmpeg update keep your own folder for switching back. Clearer hints in the FFmpeg updates window and the App-managed FFmpeg location.

**Look and help**

- **Header** under the menu bar: the app icon and "Encode FFS v<version>".
- **User guide** with screenshots (start at `docs/README.md`), opened with **Help › User Guide**. The installer and the portable zip include an offline copy, which opens first.
- **Installing the frameserving tools** in the guide: official downloads and steps for AviSynth+ (64-bit) and DebugMode FrameServer v7, the signpost settings in Vegas, and how to check it. When a Frameserver check says **Problem:**, **How to install…** opens that section.
- About reads "A dedicated front end for FFmpeg by Tolwyn".

### Since 1.1.0-rc.3

- **User guide: Installing the frameserving tools** (Frameserver page): where to get AviSynth+ (64-bit, tested 3.7.5) and DebugMode FrameServer v7 (64-bit) from their official pages, which installer and options to pick, pointing the FrameServer installer at your Vegas folder, the signpost settings (audio on; RGB24, RGB32 or YUY2), and how to check it with the two **OK:** lines. Linked from the guide index and troubleshooting.
- Frameserver: when an AviSynth or FFmpeg check says **Problem:**, a **How to install…** button opens that guide section (the offline copy when it came with the app, otherwise the online guide).

- **FFmpeg to use** (File › Settings…, replacing the "FFmpeg bin folder" box): choose **My FFmpeg** (your own folder, with Browse…) or **App's FFmpeg** (the copy the app downloads and updates, with **Download…** when it isn't there yet). Each shows its version and what it supports, for example "Has HEVC, AV1 and AC3 · GPU: NVIDIA NVENC (H.264, HEVC, AV1)". One click switches and applies straight away. The app remembers your own folder while it uses its own copy, so switching back loses nothing. Existing settings keep working: the folder you had set becomes My FFmpeg.
- The FFmpeg version at the top right is now a drop-down (**FFmpeg <version>** with a small arrow), with **My FFmpeg**, **App's FFmpeg** (the one in use is ticked) and **FFmpeg settings…**. Switching is off while jobs or an FFmpeg update run. The tooltip with the folder in use stays.
- **Switch to the app-managed FFmpeg** and installing an FFmpeg update while you use your own FFmpeg now remember your own folder, so you can switch back. Your own FFmpeg folder is still never changed. The per-job **Use the app's own FFmpeg for <codec>** is unchanged.
- The FFmpeg updates window no longer suggests that Help › Roll back FFmpeg switches back to your own FFmpeg (it goes back to the app's previous build), and a custom App-managed FFmpeg location is labelled "(custom location)" rather than "(your folder)".

- **Header** under the menu bar: the app icon (32 × 32, sharp at every text size) and "Encode FFS v<version>" in large bold text that follows the text size. The FFmpeg version and its tooltip stay at the top right of the menu bar.
- **User guide** with screenshots, in Markdown in the `docs` folder (start at `docs/README.md`): getting started, the single-file presets, Batch, Remux, Frameserver, Slideshow, Custom pipeline and custom batches, Trim and time formats, Presets, Settings, Job history and a short troubleshooting page.
- **Help › User Guide** opens it. The installer and the portable zip now include an offline copy (HTML pages and images in `docs` next to the program), which opens first; without it the app opens the online guide on GitHub. Uninstall removes the guide's files.

- In the guide's Frameserver page, the Vegas step says **Render** (File › Render As…).
## 1.1.0-rc.3

- **Fast start (web streaming)** is only offered for MP4, MOV and M4V outputs. For MKV it is greyed out with a note, because it only applies to MP4-style files. Create Still Image Video follows the same rule.
- Menus stay on one line at every text size (for example View › Choose size no longer wraps after changing the text size).
- **Video codec picker:** codecs that the FFmpeg in use does not have stay selectable, marked "(not in your FFmpeg)". Picking one shows a short warning and a **Use the app's own FFmpeg for <codec>** button, which downloads the app's own copy (your own FFmpeg folder is never changed). A (?) next to the "Using:" line explains which FFmpeg is used and why.
- **GPU encoding** (File › Settings… › Encoding hardware), off by default. The app checks your FFmpeg for NVIDIA (NVENC), Intel (Quick Sync) and AMD (AMF) encoders with a short test encode, in the background on first start and with **Re-check**, and shows what it found, for example "NVIDIA GeForce RTX 4070 found: H.264, HEVC and AV1 can use your GPU (much faster, slightly bigger files)". Choose **Use my GPU** or **CPU only (best quality per size)**; after the first successful check the app offers once to turn it on. When on, every preset that re-encodes H.264, HEVC or AV1 uses the GPU encoder that passed its test. The CRF value is converted to the GPU's quality setting, 10-bit stays 10-bit where the GPU can do it, and the run preview and the "GPU: …" line under "Using:" show the GPU encoder. If a GPU encode fails, that file is encoded again on the CPU and the batch carries on. Copy/remux and Custom are never changed. With it off, commands are exactly as before.
- **Frameserver: audio stays in sync when the frame rate changes.** The script's old "Force a frame rate" option relabelled the frames (AviSynth AssumeFPS), so the video got faster or slower while the PCM audio from the signpost kept its length (for example 29.97 → 23.976 fps made 10 s of video last 12.5 s). That option is removed: the **Output frame rate** box is the only frame rate control. It repeats or drops frames, so the length and the audio stay the same. Presets saved with the old option still load; their rate moves into Output frame rate when that box is empty.

## 1.1.0-rc.2

- Crop: one large preview instead of four small pictures. **◀ Previous** and **Next ▶** step through the frames at 20, 40, 60 and 80 % into the video, with a label such as "2 of 4 (40 %)". The crop outline and the file drop-down (several files) are unchanged. The Top / Right / Bottom / Left boxes, with the source and result size, are now under the preview.
- Watermark: the "Keep the image's shape" box is now called **Maintain Aspect Ratio** (it works the same way).

## 1.1.0-rc.1

- **Crop** on every preset that re-encodes video (Re-encode and the archive presets, Batch re-encode, Join with the Re-encode method, Custom pipeline when video is encoded, Frameserving, Add Watermark). Off by default. Tick **Crop** and enter Top / Right / Bottom / Left in pixels; four preview pictures (20, 40, 60 and 80 % into the video) show the crop outline, with the source size and the result size. With several files, a drop-down picks which file to preview, and every file is checked. An odd value or odd result shows a red warning with a **Round to even** button; a crop that removes the whole picture stops the run; a result that is not a multiple of 8 is only a note. The crop is the first step, before deinterlace and resize.
- **Add Watermark** preset: add videos (files, a folder or drag and drop), pick an image (PNG, JPG, WebP, BMP, GIF, TIFF — PNG transparency is kept) and place it on the picture from the middle of the video. Drag it to move, drag a corner to resize (shape locked by default, untick "Keep the image's shape" to stretch), set opacity 0–100 %, type X / Y / W / H, or use the corner and center buttons with a margin. The position and size are stored as a share of the picture, so they suit every file. The output is as long as the video; audio is copied by default and all the usual video and audio options are there. Optional crop runs first.
- **Add watermark** check box (off by default) on the same re-encode presets as Crop, with **Set up watermark…** to open the same placement window. Ticking it the first time opens the window. With Crop on, the watermark is placed on the cropped picture. Join puts the watermark on the joined video.
- About text is now "A dedicated front end for FFmpeg by Tolwyn" (the old PowerShell-script line is gone). The heading and the GPL v3 line are unchanged.

## 1.0.0

- First stable release.

- LICENSE is the official GPL v3 text again (so GitHub can detect it). A short COPYRIGHT file next to it has the PrimeCrew Software copyright line; the portable zip and installer include that file.

## 0.6.0-rc.7

- A first-time install goes in `%LOCALAPPDATA%\Programs\Encode FFS` (or Program Files\Encode FFS when installing for everyone). An upgrade of an existing copy stays in its current folder and still uses the Add/Remove Programs key `FFmpegEncoder`. The portable zip and installer are now named `EncodeFFS-v<version>-win64.zip` and `EncodeFFS-v<version>-setup.exe`. The setup footer is "PrimeCrew Software". The About box shows "Encode FFS v<version> by PrimeCrew Software, (C) 2026", and the same copyright line is at the top of LICENSE (above the official GPL v3 text) and in the exe's file properties.

- The installer welcome and Ready to Install pages show when they are updating an existing copy: a banner "Updating existing installation: Encode FFS v<old> → v<new>" and a read-only "Installed in:" path (the folder cannot be changed). A first-time setup is titled "New installation" and keeps the usual "Install to:" folder page with Browse. The last page says "Updated to v<new> in <path>" or "Installed v<new> to <path>". If the previous version is not recorded, the banner shows v(unknown).

## 0.6.0-rc.6

- Folder-based presets (Remux, Batch re-encode, Custom in folder mode) start with empty folder fields, including after File › New. A Recent drop-down lists the Settings default folder first, then folders you used recently. File › Settings › Remember recent folders is 4 by default (0 = none, maximum 20). Picking a folder or running a job remembers it; the Settings default folders are not changed. Other presets still use the Settings output folder on New.

## 0.6.0-rc.5

- The Encoding Finished window is wide enough for a typical file name such as `2025-04-25 17-01-45.mp4` to stay on one line, with the size and time underneath and the Go to file buttons aligned. Scroll, Open folder and Close are unchanged.

- **Remux MKV → MP4** is now **Remux**. Add files, a folder, or drag and drop, and pick the output container: MKV, MP4, MOV, WebM or TS (no AVI). Tracks are always stream-copied, never re-encoded. Each container warns about tracks (video, audio, subtitles, attachments) that FFmpeg cannot copy into it. Files already in the chosen container are skipped. MPEG-TS notes that chapters and track names are mostly lost. Older “Remux MKV → MP4” presets still load as Remux with MP4. A remux from MKV to MP4 uses the same command as before.

- If your FFmpeg does not have the encoder for a job (for example AV1) and the app-managed FFmpeg does, that encode runs with the app-managed copy. The **Using:** line shows this. Your own FFmpeg is not changed. If the app-managed copy is not installed yet, you are asked: “Your FFmpeg doesn't support AV1. Download the current FFmpeg build?” with Download / Cancel. A download goes only into the app-managed folder.

- A **(?)** next to CRF opens a short explanation (lower number = better quality, bigger file) and a suggested range for the current video's size. Suggestions follow HandBrake's official quality tables (the same x264/x265 ranges, and a separate SVT-AV1 table). Your CRF value is never changed automatically.

## 0.6.0-rc.4

- Extract audio to WAV warns when a file has more than one audio track, names the default-disposition track FFmpeg would pick, and offers a choice: the default track (same command as today), a specific track, or each track to its own WAV (`<name> - Track 2 - Mic.wav`). The status line and sample rate follow the track that will actually be extracted.

- Join / stitch files (re-encode method) warns when any file has more than one audio track that only the first track of each file is kept. The lossless copy method is unchanged.

- Custom pipeline’s Replace action shows the same “all N tracks are replaced” warning as Replace primary audio.

- The **Add commentary track** preset is now **Add Additional Audio Track** (sidebar, form, hover help). The default track title is **Additional audio** (File › Settings › Added audio track name). Saved presets and the `commentary_name` settings key are unchanged; existing saved titles are kept.

- Remux MKV → MP4 warns when a copied audio or subtitle track cannot go in an MP4 (for example TrueHD, MLP, some PCM, SRT, ASS, PGS, WebVTT) or when the file has attachments, naming the track. FLAC, Opus, Vorbis and the PCM types FFmpeg can store in MP4 get a note that many players will not play them. The remux command is unchanged (warn, don’t block); a failed job still keeps its MKV.

## 0.6.0-rc.3

- Installer and first-run wording offers to use your existing FFmpeg or download a copy in the app (Help › Check for FFmpeg updates…), instead of leading with “FFmpeg is not included”. Behaviour is unchanged: the installer does not download FFmpeg, and a download never overwrites your own FFmpeg folder.

- The visible app name is now **Encode FFS**, and the publisher is **PrimeCrew Software** (window title, About box, installer display name, Add/Remove Programs, and the exe version-info resource). The Start Menu shortcut is **PrimeCrew Software\Encode FFS**; an upgrade removes leftover Start Menu shortcuts from earlier names (the previous shortcut in the PrimeCrew Software folder, and old names at the Start Menu root and on the desktop) so they are not duplicated, and uninstall removes the shortcut and the PrimeCrew Software folder if it is empty. The program file is `Encode FFS.exe` (the install folder and Add/Remove Programs key stay `FFmpeg Encoder` / `FFmpegEncoder`). An upgrade from a copy that still has `FFmpegEncoder.exe` removes that leftover file and repoints the shortcuts. Portable settings stay in `FFmpegEncoder.settings.json` next to the exe, so an existing portable folder keeps working. Installed settings now live in `%APPDATA%\PrimeCrew Software\Encode FFS`, and the default app-managed FFmpeg in `%LOCALAPPDATA%\PrimeCrew Software\Encode FFS\ffmpeg`. On first run, if the new folder is empty and the previous `%APPDATA%` / `%LOCALAPPDATA%\FFmpegEncoder` folders exist, those files (and a default-location FFmpeg copy) are copied across; the old folders are left as a backup. A custom FFmpeg location is left where it is. Portable mode is unchanged (settings stay next to the exe). If you install over a portable copy and have no installed settings yet, the app offers to import the portable files without deleting them. “Remove my settings and presets” on uninstall clears both the new folders and any leftover previous folders, never a custom FFmpeg location you chose.

- Conflict warning text wraps to the window width, and the fix button (plus “Keep my setting” or the pre-run “Run as set” footer) sits on the next line at a natural width, so the button is not squeezed into a narrow column at small windows or large text. The warning no longer panics when it is drawn inside a two-column form grid. Unusual settings again show a pre-run “Fix it / Run as set” popup before the command preview. Create Slideshow no longer crashes when its Duration / Transition / Size headings are drawn.

- Create Slideshow and MP4 from still image have the same video and audio codec pickers as Re-encode (H.264 + AAC remain the default, so existing default commands are unchanged). File › Settings › Encoding defaults is codec-aware as well. The sidebar folder for the HEVC / AV1 starting points is now **Archive codecs** (the old “Experimental codecs” name is renamed on load). Built-in padlocks stay in a fixed slot on the right of the name. Settings has a visible scrollbar, an **Apply** button (save and keep the window open; **Save** applies and closes; **Cancel** discards unapplied changes), and the automatic FFmpeg-update checkbox is labelled **Don't automatically check for FFmpeg updates**. Hover help is capped so large text does not bury the panel. The unused Help › Check for app updates stub is gone. The exe’s File Version / Product Version now follow the crate version (0.6.0-rc.3 → 0.6.0.3), and release builds remap compiler paths so panic messages do not include the build machine.

- A newer installer finds an existing Add/Remove Programs entry (current-user first, then all-users), upgrades in that same folder and install mode, and says so on the welcome page (for example “Encode FFS 0.6.0-rc.2 is installed. This will upgrade it in place to 0.6.0-rc.3. Your settings and presets are kept.”). The who/where pages are skipped. Installing the same version again, or an older one, is allowed, with a plain reinstall or older-version note. If the app is running, setup asks you to close it (Retry / Cancel) before replacing the exe. Settings, presets and leftover portable files are not removed. A fresh install is unchanged. Passing `/D=` still uses that folder.

- Preset names in the sidebar are left-aligned again (the padlock stays in a fixed slot on the right, and the selection highlight still spans the row).

- The video codec picker shows a short **Using:** line for the FFmpeg that is in use (“your FFmpeg” with its folder, or “app-managed FFmpeg”). If a codec is greyed out because that copy lacks the encoder, but the app-managed copy has it, a **Switch to the app-managed FFmpeg** button points the FFmpeg folder setting at the managed copy (saved), re-probes encoders, and leaves your own FFmpeg files alone. If there is no managed copy, the existing hover still points to Help › Check for FFmpeg updates…. The missing-encoder note names which FFmpeg is in use.

- The program file is now `Encode FFS.exe` (the crate, repo, zip and setup names stay `FFmpegEncoder`). An installer upgrade deletes a leftover `FFmpegEncoder.exe` from the install folder and repoints shortcuts. A portable copy still reads `FFmpegEncoder.settings.json` next to the exe.

- The **Using:** line under the codec picker is normal body text (full-strength colour, not small or grey). The **Switch to the app-managed FFmpeg** button is shown once per form: under the video picker when a missing video encoder is in the managed copy, or under the audio picker if only AC3 is the reason.

- The MP4 from still image subtitle is now “One image + one audio file -> MP4 video.” Create Slideshow’s subtitle no longer hard-codes H.264/AAC either (the defaults are unchanged).


## 0.6.0-rc.2

- The Codecs edition is merged into the stable app: optional HEVC / AV1 video and AC3 or stream-copy audio (H.264 + AAC remains the default), hover help, one-click conflict fixes, colour-range warnings, and the Frameserver default colour matrix of PC.709. Create Slideshow from rc.1 is kept. The app identity stays FFmpegEncoder / %LOCALAPPDATA%\FFmpegEncoder; the standalone Codecs first-run import is not carried over.
- README now describes the merged app in one place: Frameserver default colour matrix is PC.709 (example script updated), codec pickers on Frameserver and Custom pipeline, Create Slideshow in the preset list (19 built-ins), Default Presets / User Presets sidebar, Faststart off for new jobs, and HEVC starting points in **Choosing a codec**.
- File › Settings › Encoding defaults: the Gain row uses the same pre-gain hover as the encode forms.
- Advanced compressor controls are easier to find: the Compressor drop-down uses **advanced…**, and the ratio, threshold, knee, attack, release and make-up gain fields appear in that order (after the Gain / pre-gain row) when Advanced is selected. Audio & subtitles now shows those controls under the track list. File › Settings lists them as **Advanced compressor defaults**.
- Frameserver colour matrix defaults to **PC.709** (keep full range, recommended for Vegas 8-bit). Rec709 is labelled as the squeeze-to-TV choice for 32-bit full-range Vegas projects. Saved presets keep the matrix they stored; older files that omitted the field still load as Rec709.
- Re-encode, Batch, Custom pipeline and similar forms warn (but still run) when the source is tagged as TV (limited) range and **Convert full-range to limited-range** is on. A one-click fix turns the conversion off; **Run as set** keeps it. Missing or unknown tags are not warned about (a short hover notes that the range is untagged). README has a **Colour range and Vegas frameserving** section.
- Faststart (`-movflags +faststart` on MP4/MOV) is off by default for new jobs. Saved presets keep the value they stored; older files that omitted the field still load as on. The Faststart hover text was updated.
- README has a **Choosing a codec** chapter: when to use H.264, HEVC or AV1, rough starting points, a short test-clip method, and a note on frameserved audio.

## 0.5.5-codecs.3

- Unusual option combinations (double range conversion, 10-bit with an 8-bit-only colour format, a 10-bit encoder that does not match the script, AV1 in .mov, copied audio in MP4, and similar) now offer a one-click fix next to the warning and in a pre-run popup. “Fix it” tells you exactly what it will change; “Keep my setting” / “Run as set” leaves your choice alone. Settings are never changed unless you click. Warnings with no single obvious fix still only warn.
- Frameserver 10-bit is one control: the HEVC/AV1 10-bit box also adds ConvertBits(10) to the script. The separate script Bit depth row is gone. H.264 stays 8-bit. Old presets that had script bits set to 10-bit turn the codec 10-bit box on when the codec supports it.
- The preset sidebar lists **Default Presets** (built-ins, including the Experimental codecs folder) and **User Presets** (saved, duplicated and imported). User Presets is empty until you add one; presets from older files appear there automatically.
- Audio bitrate is a drop-down of typical rates (AAC: 96, 128, 160, 192, 256, 320; AC3: 192, 256, 384, 448, 640) plus Custom… to type another value. The **Will encode: N kb/s** readout is unchanged.
- Hover help was added on technical option labels that did not have it (codec, CRF, 10-bit, film grain, colour range, container, trim, resize, deinterlace, faststart, and the Frameserver colour/signpost/audio rows, plus chapters and interval).
- Leftover FFmpeg update folders (`.ffmpeg-update-…`, left behind if the app was stopped mid-download) are removed in the background when the app starts. Only the app-managed FFmpeg folders are scanned; a download still in progress is left alone.
- HEVC and AV1 encoder speed is labelled **Speed** (H.264 stays **Preset**). AV1 is a drop-down of useful speeds (2, 4, 5, 6, 8, 10, 12, 13) with short labels, plus Custom… to type any value from 0–13. Film grain and **Denoise first** have plain-words help; Denoise first is disabled when film grain is off. The codec and CRF notes are one line each; the full comparison is in the hover (the expanding ⓘ text is gone).

## 0.5.5-codecs.2

- Frameserver (AviSynth script) now has the same video and audio codec pickers as Re-encode: H.264 + AAC stays the default; HEVC, AV1, AC3 and copy are optional. Old saved presets without the new fields still load and behave as before.
- Colour range in Frameserver: Rec709 / Rec601 / Rec2020 already convert to TV range in the script. The default is not to apply a second full-to-TV filter (that would look washed out). You can still turn it on; a clear warning is shown and the encode still runs. PC.709 / PC.601 keep full range and are tagged as full range, with an optional “Convert full range to TV range” choice. Unusual bit-depth or colour combinations also warn instead of blocking or silently changing your settings.
- 10-bit HEVC/AV1 in Re-encode, Batch, Join and Custom pipeline: a full-range → TV conversion and the 10-bit pixel format happen in one step, so the squeeze is not done at 8-bit. H.264 and 8-bit commands are unchanged.

## 0.5.5-codecs.1

- Input and output folders are remembered at the app level (File › Settings), not in presets. On first run they default to the Windows Videos folder. Switching presets or File › New does not change them. Exporting a preset omits folder paths. Existing saved folders are kept.
- Audio bitrate shows a distinct **Will encode: N kb/s** readout and a highlighted selected rate, plus a custom value.

## 0.5.4-codecs.2

- File › New (Ctrl+N), optional output frame rate, job history, top-aligned option rows, and hover help, brought over from stable 0.5.4.
- The updater never modifies an FFmpeg folder you installed yourself — only the app-managed copy.

## 0.5.4-codecs.1

- First Codecs edition: optional HEVC (libx265) and AV1 (SVT-AV1) video, and AC3 or stream-copy audio, with H.264/AAC remaining the default. Separate exe and data folder; first start can import stable settings (read only).

## 0.6.0-rc.1

- **Create Slideshow** is a built-in preset in the stable app (images → H.264/AAC MP4 with optional audio and crossfades). Vertical image list, pop-out, drag-and-drop reorder, additive transitions (`total = N×D + (N−1)×T`). List display options are stored in `slideshow-ui.json` next to the stable settings file. The separate Slideshow edition identity (own exe, data folder, and first-run import from stable) is not used.
- Input and output folders are remembered at the app level (File › Settings), not in presets. On first run they default to the Windows Videos folder. Switching presets or File › New does not change them. Exporting a preset omits folder paths. Existing saved folders are kept.
- Audio bitrate shows a distinct **Will encode: N kb/s** readout and a highlighted selected rate, plus a custom value.

## 0.5.5

- Input and output folders became app-level settings (Windows Videos on first run; remembered thereafter).
- Audio bitrate selector gained a clear **Will encode** readout and a highlighted selected rate.

## 0.5.4

- File › New (Ctrl+N) starts a fresh job for the selected preset without changing presets, Settings, or the queue.
- Optional output frame rate on re-encode tools (empty = same as the source). Uses an `fps` filter so duration and audio stay the same.
- Job history of successful jobs (File › Job history…).
- Option-row labels are top-aligned; more hover help.
- The updater never modifies an FFmpeg folder you installed yourself — only the app-managed copy.

## 0.5.3

- Encoding Finished popup when the queue is idle, with Go to file.
- Windows installer (NSIS) alongside the portable zip (stable edition).
- The Bold text option was removed; older settings files that still have it load fine.

## 0.5.2

- Remembers window layout (position, size, panels, open sections, dialog sizes) with Remember / Reset.
- Configurable folder for the app-managed copy of FFmpeg, with move, verify and rollback.

## 0.5.1

- **Turn off Update Check for FFMPEG** in Settings. Automatic checks run only for the app-managed copy. Help › Check for FFmpeg updates… still works.

## 0.5.0

- Frameserver preset (AviSynth / DebugMode FrameServer script).
- Built-in presets are read-only; changes are saved as a new preset. Existing customised built-ins are migrated.

## 0.4.0

- Audio & subtitles tool: add, replace or extract audio, and add, remove or extract subtitles, with a length-tolerance warning.

## 0.3.3

- Overwrite protection: keep both, overwrite, or skip, including clashes in the same queue and with inputs. Partial outputs are published atomically.

## 0.3.2

- Themes (System, Dark, Light, High contrast), text size 75–300%, monospace size, keyboard focus ring, and screen-reader names (AccessKit).

## 0.3.1

- Drag-and-drop targets throughout the UI.
- Join / stitch files preset.
- Application icon.

## 0.3.0

- Chapter creator (FFMETADATA1, detect / auto-create, import, validation).
- HandBrake-style preset panel (search, favorites, folders, run).
- Source info panel from ffprobe.

## 0.2.0

- Modes became named, editable presets (built-ins plus a Custom pipeline type, import and export).
- First-run dialog to locate FFmpeg, or download a build, or skip for now.

## 0.1.0

- First public Windows GUI (Rust + egui) for these FFmpeg jobs, with an FFmpeg updater.

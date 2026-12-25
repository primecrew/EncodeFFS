# Getting started

[Back to the guide](README.md)

## What you need

- Windows 10 or 11 (64-bit).
- `ffmpeg.exe` and `ffprobe.exe`. Use a copy you already have (for example `C:\ffmpeg\bin`), or let the app download one for you. The download is the Windows 64-bit GPL static build (the n… zip) from [BtbN's FFmpeg-Builds](https://github.com/BtbN/FFmpeg-Builds/releases). You can also get that zip yourself and choose the folder in Settings › FFmpeg to use › My FFmpeg.

## Install

Choose one:

- **Installer** (`EncodeFFS-v<version>-setup.exe`). "Just for me" is the default and needs no administrator rights. "For everyone" installs to Program Files. You get a Start Menu shortcut under **PrimeCrew Software**, and a desktop shortcut if you want one. An update installs over the existing copy and keeps your settings and presets.
- **Portable zip** (`EncodeFFS-v<version>-win64.zip`). Unzip it anywhere, for example `C:\Apps\EncodeFFS`, and run `Encode FFS.exe`. Settings are kept in `Encode FFS.settings.json` next to the program (or in `%APPDATA%\PrimeCrew Software\Encode FFS` if that folder isn't writable). Older `FFmpegEncoder.settings.json` files are renamed on first run.

## First start: finding FFmpeg

If the app can't find a working FFmpeg, it asks where it is.

![The Locate FFmpeg dialog on first start. It has a folder box with Browse, and the buttons Use this folder, Download newest FFmpeg and Skip for now.](images/first-start.png)

- **Browse…** to the folder that holds `ffmpeg.exe` and `ffprobe.exe`, then **Use this folder**. The parent of a `bin` folder works too.
- **Download newest FFmpeg** puts a copy in the app's own folder. Nothing is installed system-wide. See [Settings](settings.md#ffmpeg).
- **Skip for now** closes the dialog. You can come back with **Help › Locate FFmpeg folder…** or **File › Settings…**.

The version of FFmpeg in use is shown at the top right of the window.

## The main window

- **Top: menu bar and header.** The File, Presets, View and Help menus, with the FFmpeg version in use on the right (hover it to see the folder). Below them, the app icon, name and version, for example "Encode FFS v1.5.10".
- **Left: presets.** Favorites (presets you pin) at the top, then the Default Presets in folders (Video, Archive codecs, Audio, Create, Utility), then User Presets (the ones you save). Click one to select it. See [Presets](presets.md).
- **Middle: the form** for the selected preset: input, output and options.
- **Right: Source.** What ffprobe reports about the input file: container, length, size, video, audio tracks, subtitles and chapters. Turn it on or off in **View › Source info panel**.
- **Bottom: Queue and Log.** Progress for each job, with cancel buttons, and the app's messages.

## Your first encode

1. Select **Re-encode video** in the preset list.
2. Drop a video on the **Input video** box, or click **Browse…** in it. You can also drop files or folders anywhere else on the window; the selected preset gets them. Once a file is in, the box shows its path and a green line with its length, size and tracks; **Clear** empties it.
3. Check the **Output folder** and **Output file name**. A blank Output folder writes next to the input file; pick another folder from **Recent** or **Browse…** if you like. The name is made from the input name plus the **Name suffix** (`_encoded` by default).
4. Change any options you want. The defaults (H.264, CRF 22, preset slow, AAC 192 kb/s) suit most videos.
5. Press **Preview & run…** (or **F5**, or double-click the preset).
6. The confirmation shows the exact FFmpeg command. Press **Run** to add it to the queue.

![The run confirmation for Re-encode video. It shows the full FFmpeg command for PowerShell, a Copy button, and Run and Cancel buttons.](images/run-preview.png)

**Copy** puts the command on the clipboard for PowerShell or Command Prompt (pick under **Command syntax**), so you can run it yourself.

The queue shows each job's progress. If you turned on **Normalise loudness**, the first pass is labelled **measuring loudness…**; the encode starts after that.

## Loudness, deinterlace and resize

- **Normalise loudness** (in the Audio section, off by default) matches the finished level to a LUFS target. Choose a target from the drop-down, or **Custom…** to type a LUFS value. The **?** button explains LUFS (including how it relates to dB), the targets, true peak, loudness range, and how Gain and the limiter fit in. When this is on, Gain is not applied.
- **Limit peaks** (off by default) is a hard limiter at the end of the chain. Set the **Ceiling** (default -1 dB). Use it with Gain as a hard limit with boost, or as a safety net after loudness. These sit under **Advanced audio** in the Audio section, collapsed by default. If any processing is on while the section is closed, the **Signal chain** line still shows under the heading.
- **Deinterlace (smooth motion)** is ticked for you only when ffprobe (or a short frame scan) finds that the file is interlaced, and a line under it says what was found. Tick it yourself if a DVD rip still looks combed, or clear it to leave the file alone.
- **Resize** keeps the display shape. Anamorphic DVD sources use that shape (for example 720×480 4:3 becomes 1440×1080), not the stored pixel size.

## Which files you can open

Drop a video, use **Browse…**, or press **Ctrl+O**. Every file box works the same way in every preset; see [File boxes](single-file-presets.md#file-boxes). The usual containers FFmpeg can read are accepted, including MP4, MKV, MOV, AVI, FLV, WebM, MPEG/TS (TS, M2TS, MTS), WMV, VOB, 3GP, OGV, RM, MXF and others, plus AviSynth and VapourSynth scripts (`.avs`, `.vpy`).

The file picker lists them under **Video files**, and also has **All files (*.*)**.

If you drop or open a file whose extension isn't in that list (and isn't a known audio, image or subtitle type), it is still added. A note says FFmpeg will check the file.

**Scan folder** and dropping a folder only list the usual video extensions, so a mixed folder does not pick up every `.txt`. Remux also skips AviSynth and VapourSynth scripts. The Frameserver preset only takes a DebugMode signpost `.avi`.

## While it runs

- The queue shows each job's progress. **Cancel** stops one job; **Cancel all** stops everything.
- FFmpeg writes to a temporary `.ffenc-partial-…` file first. The app renames it to the final name only when FFmpeg succeeds, so a failed or cancelled job never leaves a half-written file under the real name.
- When the jobs finish, an **Encoding Finished** window shows the file, its folder, size and how long it took, with **Go to file** and **Open folder**. You can turn it off in Settings.

## If the output file already exists

Before anything runs, the confirmation lists any file that already exists. For each one choose **Keep both** (the default; the new file gets a name like `name (2).mp4`), **Overwrite** or **Skip this file**. An input file is never overwritten. You can set a fixed choice in [Settings](settings.md).

## Handy keys

| Key | What it does |
|-----|--------------|
| F5 | Run the selected preset |
| Ctrl+O | Open a file or folder for the selected preset |
| Ctrl+N | File › New: start fresh with the selected preset |
| Ctrl+S | Save the preset |
| Ctrl+F | Search presets |
| Ctrl + plus / minus, Ctrl+0 | Text size up, down, back to 100 % |
| F1 | List of keyboard shortcuts |

Tab moves between controls and Esc closes dialogs.

## Keeping the app up to date

**Help › Check for updates…** looks on GitHub for a newer Encode FFS. **Automatically check for updates** in File › Settings… is on by default (at most once a day). A bar offers **Update now**, **Skip this version** and **Later**. This is separate from FFmpeg updates (**Help › Check for FFmpeg updates…**).

![A bar under the header: Encode FFS 1.6.0 is available (you have 1.5.10), with Update now, Skip this version, Later, and a Release notes link.](images/update-bar.png)

If the app hits an unexpected error, it writes a crash log in the logs folder and tells you where it is. **Help › Open logs folder** opens that folder. Nothing is sent anywhere. **Help › About** shows the version, with a link to the project on GitHub (**Help › Encode FFS on GitHub** opens the same page).

Next: [Single-file presets](single-file-presets.md)

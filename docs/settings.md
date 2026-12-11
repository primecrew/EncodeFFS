# Settings

[Back to the guide](README.md)

Open **File › Settings…**. **Save** applies and closes, **Apply** applies and keeps the window open, **Cancel** closes without applying. **Reset to script defaults** puts the encoding defaults back.

![The Settings window showing Appearance (theme and text size), Window layout, Folders (input folder C:\Videos, output folder C:\Videos\Encoded), FFmpeg to use (My FFmpeg or App's FFmpeg) and App-managed FFmpeg location.](images/settings.png)

## Appearance

- **Theme**: System (follows Windows), Dark, Light or High contrast. Also in the **View** menu.
- **Text size**: 75 % to 300 %, for the whole window. Ctrl + plus / minus, Ctrl+0 and Ctrl + mouse wheel work too, as does **View › Text size**. **Code / log text** sets the size of commands and the log on top of that.

Appearance changes apply straight away.

## Window layout

**Remember window layout** (on by default) brings back the window's size and position, the panel sizes and which sections were open. **Reset window layout** goes back to the defaults.

## Folders

- **Input folder** and **Output folder**: the defaults offered first in the **Recent** drop-downs next to folder fields, and where **Browse…** opens. They start as your Windows Videos folder. Output folder fields on the forms start blank (blank = same folder as the source); they are not filled in from here.
- **Remember recent folders**: how many recent folders the **Recent** lists offer next to folder fields. 4 by default, 0 to turn it off.

## Kept with your settings

Your **saved crops** (from the **Set up crop** window, see [Crop and saved crops](single-file-presets.md#crop-and-saved-crops)) are kept in the same settings file. They are not in this window, and **Save**, **Apply** and **Reset to script defaults** here leave them as they are.

## FFmpeg

### FFmpeg to use

![The FFmpeg to use section in Settings. My FFmpeg is selected, with its folder C:\ffmpeg\bin, a Browse button, its version and what it supports. Below it is App's FFmpeg with its folder, version and support line.](images/settings-ffmpeg-choice.png)

Pick which FFmpeg the app uses. One click switches, and it applies straight away (no need to press Save).

- **My FFmpeg**: your own FFmpeg folder, the one with `ffmpeg.exe` and `ffprobe.exe`. Type it or press **Browse…**. The app uses it as it is and **never changes or updates it**.
- **App's FFmpeg**: a copy the app downloads for you and keeps up to date (from the first-start dialog, **Download…** here, or **Help › Check for FFmpeg updates…**). Updates only ever go into this copy. Those downloads are the Windows 64-bit GPL static builds (the **n…** zips) from [BtbN's FFmpeg-Builds](https://github.com/BtbN/FFmpeg-Builds/releases) on GitHub. You can download the same zip yourself, unzip it, and point **My FFmpeg** at the folder that contains `ffmpeg.exe`. The app never changes that folder.

Under each choice you see its version and what it can do, for example "Has HEVC, AV1 and AC3 · GPU: NVIDIA NVENC (H.264, HEVC, AV1)". The GPU part comes from the **Encoding hardware** check.

The app remembers your own folder while it uses its own copy, so switching back is one click and you never have to find the folder again. You can't switch while jobs or an FFmpeg update are running.

**The FFmpeg menu at the top right** does the same thing. Click the FFmpeg version (**FFmpeg <version>**, with a small arrow) at the right of the menu bar, then pick **My FFmpeg** or **App's FFmpeg**. The one in use is ticked. **FFmpeg settings…** opens this page. Hover over the version to see which folder is in use.

![The FFmpeg menu open at the top right of the window, with My FFmpeg (C:\ffmpeg\bin) ticked, App's FFmpeg with its version, and FFmpeg settings.](images/ffmpeg-menu.png)

With no folder chosen at all, the app looks for an `ffmpeg` folder next to the app, then the app-managed copy, then your PATH.

![The App-managed FFmpeg location and Encoding hardware sections. The current location is D:\Tools\Encode FFS\ffmpeg\bin, with a New location box, and the hardware check found an NVIDIA GeForce RTX 4070 with the choices Use my GPU and CPU only.](images/settings-ffmpeg-gpu.png)

### App-managed FFmpeg location

By default the app-managed copy lives in `%LOCALAPPDATA%\PrimeCrew Software\Encode FFS\ffmpeg`. To keep it elsewhere (another drive or a network share), type or **Browse…** to a folder under **New location** and press **Change…**. If a copy is already there, the app offers to move it. **Reset to default** goes back. This applies straight away. Older builds the app kept (see below) move with it.

### App-managed FFmpeg version

The app keeps the current build and up to two older ones (three in all) in a `versions` folder next to `bin`, and deletes older copies automatically. The list shows each as a release name and date, for example **n9.1 built 2026-12-03 (current)**. Pick one and press **Use this version**. **Help › Roll back FFmpeg…** opens the same list.

If no older build is kept on this computer, **Download an older build** lists BtbN autobuilds that are still on GitHub (win64 GPL static n… zips). BtbN keeps about the last 14 daily builds, and the last build of each month for two years; a build that has been removed will not appear. You can also download a zip yourself from [github.com/BtbN/FFmpeg-Builds/releases](https://github.com/BtbN/FFmpeg-Builds/releases) and choose it as **My FFmpeg**.

Your own FFmpeg folder is never changed.

### FFmpeg updates

- **Help › Check for FFmpeg updates…** shows the installed and newest builds as a release name and build date, for example "n9.1 built 2026-12-03". A newer build of the same release counts as an update. Downloads are checked before they are used. The default source is BtbN (the win64 GPL static n… zip from [FFmpeg-Builds](https://github.com/BtbN/FFmpeg-Builds/releases)); gyan.dev essentials is also offered.
- **Source**: BtbN (default) or gyan.dev. **Channel**: Stable or Latest.
- When you use the app-managed copy, the app checks for a newer build at most once a day and shows a notice, for example "A newer FFmpeg build is available: n9.1 built 2026-12-03 (you have n9.1 built 2026-11-30)." Nothing installs without a click. If you rolled back to an older kept build, the bar says "You're using an older FFmpeg you picked (…)." and offers **Use the newest** and **Skip this version** (that newest build is not offered again until a still-newer one appears). **Automatically check for FFmpeg updates** is on by default. Untick it to stop the automatic check and the notice.
- **Help › Roll back FFmpeg…** lets you pick a previous app-managed build. It doesn't switch to your own FFmpeg: use **FFmpeg to use › My FFmpeg** for that.
- Installing an update while you use your own FFmpeg switches to **App's FFmpeg**. Your folder is remembered and left as it is, so you can switch back.
- If your own FFmpeg lacks an encoder a job needs (for example AV1) but the app-managed copy has it, that job uses the app-managed copy and the **Using:** line says so.

## Encoding hardware (GPU)

GPU encoding is **off by default**. The app tests your FFmpeg for NVIDIA (NVENC), Intel (Quick Sync) and AMD (AMF) encoders with a short test encode, and shows what it found.

- **Use my GPU**: much faster encodes, slightly bigger files. Every preset that re-encodes H.264, HEVC or AV1 uses the GPU encoder that passed the test. The Video heading names that encoder (for example **Video (h264_nvenc)**), and the run preview and the **GPU:** line under **Using:** show it.

![The Re-encode video form with GPU encoding on. The heading is Video (h264_nvenc), and under Using it says GPU: NVIDIA (h264_nvenc). Faster, slightly bigger files.](images/gpu-heading.png)
- **CPU only (best quality per size)**: the default.
- **Re-check** runs the test again, for example after a driver or FFmpeg update.

If a GPU encode fails, that file is encoded again on the CPU and a batch carries on. Copy, remux and Custom pipeline jobs are never changed.

## Encoding defaults

The values used by default presets you haven't changed and by new blank presets: CRF, preset, audio bitrate, chapter interval, gain and compressor, the name for an added audio track, the fallback sample rate, and the **Length tolerance** for added audio tracks. Loudness normalisation and the peak limiter are not settings here: they are off by default, and you turn them on per preset in the Audio section.

## When encoding finishes

**Show Encoding Finished popup** (on by default).

## Updates

**Automatically check for updates** (on by default). When the app starts it looks on GitHub for a newer Encode FFS, at most once a day, and only shows a notice; nothing installs without asking. **Help › Check for updates…** always works. A bar offers **Update now**, **Skip this version** and **Later**, with a link to the release notes. Updating is disabled while jobs are running.

![The Settings window scrolled to Updates, with Automatically check for updates ticked, and FFmpeg updates & logs below with Automatically check for FFmpeg updates.](images/settings-updates.png)

## FFmpeg updates & logs

- **Keep ffmpeg_error\*.log files when a job succeeds**: FFmpeg's detailed log for each job is normally deleted after a successful job and kept when it fails.
- **When the output file exists**: Ask (default), Always keep both, Always overwrite or Always skip. The run confirmation still lists the files.
- **Keep temporary files for debugging**: keeps chapter and list files and unfinished outputs, and writes their paths to the log.

## Where things are stored

- Portable: `Encode FFS.settings.json` and `Encode FFS.presets.json` next to the program (older `FFmpegEncoder.*` names are renamed on first run).
- Installed (or a portable folder that isn't writable): `%APPDATA%\PrimeCrew Software\Encode FFS`.
- Logs are in the `logs` folder next to the settings file (portable: next to the program; installed: `%APPDATA%\PrimeCrew Software\Encode FFS\logs`). If the app hits an unexpected error, a timestamped crash log is written there (the message, location, backtrace, app version and OS). Nothing is sent anywhere. A message tells you where the log is. **Help › Open logs folder** and **Help › Open settings file** take you there.

![A Windows message box titled Encode FFS: the app hit an error and has to close, a crash log was saved to the logs folder, and nothing was sent anywhere.](images/crash-message.png)

Next: [Job history](history.md)

# Encode FFS user guide

Encode FFS is a Windows front end for FFmpeg from PrimeCrew Software. You pick a preset, choose your files, check the exact FFmpeg command, and run the job in a queue.

![The Encode FFS main window with the Re-encode video preset selected and a 10-minute gameplay video loaded. The header under the menu bar shows the app icon, name and version. Presets are on the left, the form in the middle, the Source panel on the right and the queue and log at the bottom.](images/main-window.png)

## Contents

1. [Getting started](getting-started.md): install, find FFmpeg, the main window, your first encode
2. [Single-file presets](single-file-presets.md): file boxes; Re-encode, crop and saved crops, Audio & subtitles, Add or Replace Audio Track, Join, Join audio files, Convert audio, still image, watermark and more; the output folder and Recent list; the Chapter creator and Chapter wizard
3. [Batch re-encode](batch.md): re-encode every video in a folder
4. [Remux](remux.md): change the container without re-encoding
5. [Frameserver](frameserver.md): encode straight from your editor with DebugMode FrameServer and AviSynth+ ([installing them](frameserver.md#installing-the-frameserving-tools))
6. [Create Slideshow](slideshow.md): turn still images into a video
7. [Custom pipeline and custom batches](custom-batch.md): build your own job, for one file or a whole folder
8. [Trim and time formats](trim-and-time.md): picking where to start and how long to keep, and how to type times
9. [Presets](presets.md): Default Presets and their folders, User Presets, favourites, import and export
10. [Settings](settings.md): folders, FFmpeg, the app-managed copy, GPU encoding, appearance
11. [Job history](history.md): what ran, how long it took and the command that was used
12. [Analyze / check video](integrity.md): a plain-English description of a video, and a check for damaged frames, a damaged index or a cut-off file
13. [Troubleshooting and FAQ](troubleshooting.md)

## Opening this guide from the app

**Help › User Guide** opens this guide. The installer and the portable zip include a copy in the `docs` folder next to the program, so it works offline. Without that copy, the app opens the online guide on GitHub.

![The Help menu open, with User Guide at the top, followed by Keyboard shortcuts & accessibility, Locate FFmpeg folder, Check for updates, Check for FFmpeg updates, Roll back FFmpeg, Open logs folder, Open settings file, Encode FFS on GitHub and About.](images/help-menu.png)

---

App icon from the GANT icon collection by Paul Davey (Mattahan), [mattahan.com](https://mattahan.com), used with permission.

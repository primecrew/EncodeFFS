# Troubleshooting and FAQ

[Back to the guide](README.md)

## "FFmpeg not found"

The top right of the window says **FFmpeg not found** when there is no working FFmpeg. Click it to pick **My FFmpeg** or **App's FFmpeg**, or use **Help › Locate FFmpeg folder…** to pick the folder with `ffmpeg.exe` and `ffprobe.exe`, or download a copy from the same dialog. See [Getting started](getting-started.md#first-start-finding-ffmpeg).

## The Source panel says ffprobe isn't found

`ffprobe.exe` must be in the same folder as `ffmpeg.exe`. Most FFmpeg downloads include both.

## A codec says "(not in your FFmpeg)"

Your FFmpeg doesn't include that encoder. Pick it anyway and press **Use the app's own FFmpeg for …**: the app downloads its own copy (or uses it if it's already there) for those jobs. Your own FFmpeg folder is left alone. **Help › Check for FFmpeg updates…** works too.

To use the app's own FFmpeg for everything instead, pick **App's FFmpeg** in the FFmpeg menu at the top right (or in **Settings › FFmpeg to use**).

## How do I switch between my own FFmpeg and the app's?

Click the FFmpeg version at the top right of the window and pick **My FFmpeg** or **App's FFmpeg**. **Settings › FFmpeg to use** has the same choice with more detail. It switches straight away, and the app remembers your own folder, so switching back is one click. Your own FFmpeg folder is never changed. See [Settings](settings.md#ffmpeg-to-use).

## A video I dropped was not added

Known audio, image or subtitle files are not treated as video.

If the preset has more than one file box, drop the file on the box you mean. A drop elsewhere on the window goes to the first box its type fits.

**Scan folder** and dropping a folder only list the usual video extensions. Drop or open the file itself if its extension is unusual: it is still added, with a note that FFmpeg will check it. See [Which files you can open](getting-started.md#which-files-you-can-open).

The Frameserver preset only takes a DebugMode signpost `.avi`. Remux does not take AviSynth or VapourSynth scripts.

## A job failed

- The **Log** at the bottom says what went wrong.
- FFmpeg's own log is kept as `ffmpeg_error_<name>.log` in the output folder.
- Nothing half-written is left under the real file name. The unfinished temporary file is deleted.
- **Copy** in the run confirmation gives you the exact command, so you can run it in PowerShell or Command Prompt to look at it more closely.

## The output file already exists

The run confirmation asks: **Keep both** (adds ` (2)` to the new name), **Overwrite** or **Skip this file**. Set a fixed answer in **Settings › When the output file exists**.

## Frameserving doesn't work

- Keep the editor **serving** until the encode has finished.
- Install **64-bit AviSynth+**. The checks at the top of the Frameserver form say what is missing.
- Use **Test the script** for a plain explanation of what went wrong.
- Audio problems: try **Keep it, converted to 16-bit**.

See [Frameserver](frameserver.md).

If a check line at the top of the Frameserver form starts with **Problem:**, AviSynth+ is missing or doesn't match FFmpeg, or the FFmpeg in use can't read AviSynth scripts. **How to install…** next to the line opens [Installing the frameserving tools](frameserver.md#installing-the-frameserving-tools), which has the official downloads and the steps for AviSynth+ and DebugMode FrameServer.

## Dark scenes look grey or washed out

The levels were probably squeezed from full range to TV range twice, or a full-range file was treated as TV range. In Re-encode and Batch re-encode, read the bold line next to **Source range**: a file that says it is Limited (TV) range is never squeezed again. If the video really is full range, pick **Convert to TV range** (best for TVs and Plex) or **Keep full range** (labels the new file full range; some TVs and web players ignore the label). **Keep TV range as is** on a full-range file makes dark scenes look crushed. A file with no range label is treated as TV range; if it is really full range, pick **Convert to TV range** and it is converted. In the other presets, leave **Convert full-range to limited-range** off for normal captures (OBS and similar). For frameserving, check **Editor levels** under the signpost: Vegas projects set to video levels (8-bit or 32-bit) send **Video levels (16–235)**; Vegas full-range projects and most other editors (Premiere Pro, DaVinci Resolve, After Effects) send **Full range (0–255)**. If the colour matrix doesn't match that choice, a warning says so.

A frameserved file made before 1.5.3 with the PC.709 matrix from a video-levels project (such as Vegas 8-bit or 32-bit video levels) has the right picture but is labelled full range, so players that read the label show grey blacks while others look fine. Encode it again with **Editor levels** set to **Video levels (16–235)**, which labels it TV range.

An RGB file rendered from an editor set to video levels (16–235 in RGB) is reported as RGB, which is usually full range. In Re-encode and Batch re-encode, pick **Keep TV range as is** for it: the 16–235 levels pass through unchanged and the file is labelled TV range.

## Which codec should I use?

- **H.264**: plays on almost anything and encodes quickly. The default.
- **HEVC**: often 30–50 % smaller at a similar look; most recent TVs and phones play it.
- **AV1**: often smaller still, but slower to encode and needs newer hardware to play smoothly.

A short test on the screen you'll actually watch is the best check. Hover the codec or the CRF **(?)** for more.

## GPU encoding is greyed out or missing

Open **File › Settings › Encoding hardware** and press **Re-check**. The GPU encoders need a recent graphics driver and an FFmpeg built with them (the app's download has them).

## What is LUFS, and which loudness target should I use?

LUFS measures how loud a programme sounds, not just its peak level. **Normalise loudness** (off by default) is in the Audio section. The **Target** drop-down lists common targets, not rules: **-14 LUFS (streaming)** (YouTube, Spotify), **-16 LUFS (podcasts)** (Apple Podcasts), **-23 LUFS (EBU R128)** (European broadcast), **-24 LUFS (ATSC)** (US broadcast). Choose **Custom…** to type another value. A louder custom value is fine. FFmpeg allows -70 to -5 LUFS. The **?** button next to the drop-down explains this, plus LUFS and dB, true peak, loudness range (LRA), and how Gain and the limiter work. When loudness is on, Gain is not applied. Copied audio cannot use loudness or the limiter; you get a warning and the job still runs.

The job measures loudness first (**measuring loudness…** in the queue), then encodes.

### LUFS and dB

LUFS is loudness averaged over time, weighted the way the ear hears (K-weighting). It is measured on the same decibel scale as a level meter, relative to digital full scale.

1 LU equals 1 dB. Going from -23 LUFS to -14 LUFS is a 9 dB gain.

It is not a peak meter. It is closer to an average or RMS-style loudness reading, but it is frequency-weighted and gated so silence does not drag the number down.

A typical loud pop master is around -8 to -10 LUFS. Streaming targets are often -14 LUFS. Broadcast is often -23 or -24 LUFS.

True peak (dBTP) is the peak ceiling, like a peak meter that also catches inter-sample overs. Loudness range (LRA), in LU, is how much the loudness swings — the dynamic range of the programme.

## What does the limiter do?

**Limit peaks** (off by default) is a hard peak limiter at the end of the signal chain. It stops peaks going above the **Ceiling** (default -1 dB) and does not raise the rest of the level. Use it with Gain as a hard limit with boost: raise the level first, then cap the peaks. You can also use it alone, or after loudness, as a safety net. Release (how quickly it lets go) defaults to 50 ms and is under **Advanced…**. Copied audio cannot use the limiter; you get a warning and the job still runs.

The Audio section lists Gain, Compressor, Loudness and Limiter in that order, with a **Signal chain** line of the steps that are on.

## A DVD rip still looks combed (interlaced)

Encode FFS runs a short frame scan when ffprobe does not already report interlaced video. The Source panel says **Scan: interlaced (detected by frame scan)** when that scan finds it. In Re-encode and Batch re-encode the **Deinterlace (smooth motion)** box is ticked only when the file is found to be interlaced, and the line under it says what was found. If the picture is still combed, tick the box yourself; you can also clear it for a file that was found interlaced. A box you set is kept when you save a preset. Do not tick it for progressive video: it doubles the frame rate for no benefit.

## A resized DVD looks stretched or the wrong shape

Resize uses the display shape, not only the stored pixel size. A typical 4:3 NTSC rip (720×480) at 1080 high becomes 1440×1080, and is tagged square. A short note appears when this correction applies. Leave resize off to keep the original size.

## The text is too small or too big

Use **View › Text size**, Ctrl + plus / minus, or the slider in Settings › Appearance. Ctrl+0 goes back to 100 %.

## Where are my settings and presets?

See [Settings › Where things are stored](settings.md#where-things-are-stored). **Help › Open settings file** opens the settings file.

## Does uninstalling remove my settings?

No, unless you tick **Remove my settings and presets** in the uninstaller. Your own FFmpeg folder is never removed.

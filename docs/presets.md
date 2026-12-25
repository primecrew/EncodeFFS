# Presets

[Back to the guide](README.md)

Everything in the list on the left is a **preset**: a named set of options for one kind of job.

![The preset list. Favorites at the top holds the pinned presets Game clips 1080p (CRF 20) and Remux. Default Presets (23) is split into the folders Video, Archive codecs, Audio, Create and Utility, each preset with a padlock. User Presets holds Phone video, 720p.](images/presets.png)

## Default Presets and User Presets

- **Default Presets** come with the app (22 of them), sorted into folders, each A to Z. They show a padlock and "Built-in, read-only". An update to the app can refresh them.
- **Favorites** sits at the top of the list once you pin a preset (see **Pin** below).
- **User Presets** are the ones you make. They are fully yours: save, rename, delete.

| Folder | Default Presets in it |
|--------|-----------------------|
| Video | Batch re-encode folder, Frameserver (AviSynth script), Re-encode video |
| Archive codecs | Archive – AV1 10-bit (camera / game footage), Archive – HEVC 10-bit (camera / game footage) |
| Audio | Add or Replace Audio Track, Convert audio, Extract audio to WAV, Join audio files, Mix audio tracks to one (MKV) |
| Create | Add Watermark, Create Slideshow, MP4 from still image |
| Utility | Add chapters (no re-encode), Analyze Video, Audio & subtitles, Copy subtitle tracks, Custom pipeline, Edit metadata (no re-encode), Join / stitch files, Remux |

Click a folder name to open or close it; the app remembers which folders are open. Right-click a folder name and choose **Rename folder…** to rename it. If you give it the name of a folder that already exists, the two folders become one.

## Trying changes on a default preset

You can change any option on a default preset to try something. The preset gets a `*` and a note that changes can't overwrite it.

- **Save as new preset…** (or Ctrl+S) keeps your changes as a new User Preset.
- **Discard changes** puts the defaults back.
- If you pick another preset with unsaved changes, the app asks whether to save them as a new preset, discard them, keep them for later, or cancel.

Default presets can't be renamed or deleted, but you can **hide** one. **Presets › Restore built-in presets…** brings hidden ones back.

## Your own presets

- **New…** starts from a copy of any preset or a blank one of any type.
- **Duplicate** copies the selected preset.
- **Save preset** (Ctrl+S) stores changes, **Revert** drops them, **Save as new…** makes a copy.
- A preset stores every choice on its form, including the crop numbers and **Convert to mono**. Presets saved before **Convert to mono** existed open with it off. Saved crops are kept in your settings, not in a preset.
- **Pin** puts a preset in **Favorites** at the top of the list. **Set folder…** (right-click) moves a preset to a folder, a Default Preset too. **Rename folder…** (right-click a folder name) renames it; if the name already exists, the two folders merge.
- Presets are listed A to Z inside each folder. The arrow buttons move a pinned preset up or down in Favorites.
- Search the list with the box at the top (Ctrl+F). It matches names, types, folders and descriptions.

Right-click a preset for all of these actions. They are also in the **Presets** menu.

## Running a preset

- Click to select it. Double-click, press **▶ Run selected preset** or **F5** to load the current input and open the confirmation.
- **File › New** (Ctrl+N) starts a fresh job with the selected preset: the options go back to the preset's settings and the file boxes are cleared.

Files you pick (inputs and output names) are not saved in presets. They carry over while the app is open when you switch to another preset that takes a file. When you start the app again, the file boxes are empty and **Browse…** opens in the folder you last used.

Earlier versions had two separate presets, **Add Additional Audio Track** and **Replace primary audio with WAV**. They are now one, **Add or Replace Audio Track**. Presets you saved from either of them carry over by themselves (see [Single-file presets](single-file-presets.md#add-or-replace-audio-track)).

## Import and export

- **Import…** reads a presets file (one or many presets). Imported presets get unique names and become User Presets.
- **Export this preset…** or **Export all presets…** saves them to a file you can share or back up. Folder paths are left out.

Next: [Settings](settings.md)

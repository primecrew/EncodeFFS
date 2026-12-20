# Batch re-encode

[Back to the guide](README.md)

**Batch re-encode folder** re-encodes several videos with the same settings: whole folders, single videos, or a mix from different folders.

![The Batch re-encode folder form with C:\Videos\Recordings scanned. Four files are listed with their length, size and audio, each with a tick box, followed by the shared settings.](images/batch.png)

1. Select **Batch re-encode folder**.
2. Drop videos or a folder on the **Videos to re-encode** list (or anywhere on the window), or use **Add files…** and **Add folder…**. The videos are read and listed. **Clear** empties the list, and **✖** removes one video.
3. Untick any file you want to leave out (**All** / **None** tick or untick them all). Each file shows its length, resolution, audio tracks and chapters.
4. Choose an **Output folder**, or leave it empty to write into the folder the videos came from.

Drafts saved before 1.5.7 had an **Input folder**: its videos are put into the list when the draft loads.
5. Set the **Shared settings**: container (MP4 or MKV), name suffix, trim, passthrough, chapters, and the same video and audio options as Re-encode, including **Crop** with its **Set up crop…** window and saved crops, and **Convert to mono** under the audio (greyed out when the audio is copied unchanged).
6. **Preview & run…** shows one command per file. **Run** queues them all.

Tips:

- **Create chapters for files without any, every N min** adds chapters only to files that have none. Files with chapters keep theirs.
- Each file gets its own progress line in the queue. If one file fails, the others still run.
- **Source range** works per file. Encode FFS checks every file and the row reports what it found, for example "3 videos: 2 Full range (0–255), 1 Limited (TV) range (16–235)". Limited and untagged files are left as they are. If any file is full range (or RGB), nothing is pre-selected and **Preview & run…** stays off, with the reason beside it, until you choose one thing for those files: **Convert to TV range**, **Keep full range** or **Keep TV range as is**. The choice applies to the full-range files; Limited files are never changed, so a folder of mixed OBS Limited and Full recordings comes out right. The one extra: **Convert to TV range** also converts files that have no range label, and the line under the choice says how many. A saved preset with a choice applies it without asking.
- Trim applies to every file. See [Trim and time formats](trim-and-time.md).
- The **Recent** list starts with your Settings folder, then folders you used lately.

A folder that mixes full-range and Limited files, and one interlaced camcorder clip:

![The Batch re-encode folder form with C:\Videos\Mixed captures scanned: four files, one marked interlaced (bt). Right under the file list, the Source range line has a yellow ! icon and reports "4 videos: 2 Full range (0–255), 2 Limited (TV) range (16–235)", with a Choose… drop-down. Further down, Deinterlace (smooth motion) is ticked with the line "Found: 1 of the 4 videos is interlaced." Preview & run… is greyed out, with the reason under it.](images/batch-mixed-range.png)

Want different steps for each file, like copying the video but encoding the audio? Use [Custom pipeline with several files](custom-batch.md).

Next: [Remux](remux.md)

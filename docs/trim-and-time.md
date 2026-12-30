# Trim and time formats

[Back to the guide](README.md)

## Trim

Re-encode, Batch re-encode and Custom pipeline have a **Trim** section.

The Trim section has **Start At** and **End At** side by side, with a **Length** line below that shows what is kept.

![The Trim section at normal text size, with Start At and End At side by side and the Length line underneath.](images/trim-section.png)

- **Start At**: where the output starts, as a time on the video itself. Leave it blank to start at the beginning (the empty box shows a grey `0:00`). For example, `5:00` skips the first 5 minutes.
- **End At**: where the output stops, also as a time on the video itself. Leave it blank to keep to the end of the video: the empty box shows a grey placeholder with the video's length, for example `0:31.23 (end)`, or `End of video` when the length isn't known (no file yet, or Batch re-encode). For example, Start At = `5:00` and End At = `15:00` keeps 5:00 to 15:00.
- Leave both blank to keep the whole video. A small grey note beside the boxes says "Leave blank for full video". A typed `0` (or `0:00`) still means the same and turns back into the empty box when you leave it, and saved presets that have `0` show the empty box.
- The **Length** line shows what is kept, for example "Length 10:00 (5:00 to 15:00 of 1:30:00)". With End At blank, it reads "Length 1:25:00 (5:00 to end of 1:30:00)". When the length of the video isn't known (no file yet, or Batch re-encode), it shows the times without the video length, for example "Length 10:00 (5:00 to 15:00)" or "5:00 to end of video".
- If End At is past the end of the video, the output stops at the end and a warning says so. The job still runs.
- If End At is not after Start At, a warning and a pop-up say so, for example "End At (0:05) must be after Start At (0:10). Leave End At blank to keep to the end." The job does not run until this is fixed.
- If Start At is at or past the end of the video, a warning and a pop-up say so.
- Older saved presets, drafts and Settings still load: those from before 1.5.9 used **From End** (how much to cut off the end), and saves from the 1.5.9 test builds used **Trim 2 (Length)** (how long to keep). Neither value is turned into an End At time, so End At starts blank (keep to the end). Start At keeps its old value. Check End At if an old preset cut time off the end or kept a set length.

The [Frameserver](frameserver.md) preset trims in frames instead.

## Typing times

Every box that takes a time (trim, the duration override, the still image length, slideshow times and the Settings defaults) accepts:

| You type | It means |
|----------|----------|
| `84.5` | 84.5 seconds |
| `90` | 90 seconds (a whole number on its own is seconds) |
| `12:30` | 12 minutes 30 seconds (mm:ss) |
| `1:05.5` | 1 minute 5.5 seconds |
| `1:02:03` | 1 hour 2 minutes 3 seconds (hh:mm:ss) |
| `1:02:03.25` | the same plus a quarter second |

FFmpeg always gets plain seconds.

## When a time isn't valid

If an entry can't be read (letters, a negative number, minutes or seconds of 60 or more in the colon forms, too many colons), a message pops up when you leave the box or press Enter. The box goes back to its last good value. A trim that would remove the whole video gets the same message.

![A Check this time message: "1:75" isn't a valid time. Seconds must be below 60. The box goes back to 2:15.](images/time-popup.png)

## Chapter times

The chapter creator's **Set from timestamp** and **Import from text** accept the same forms, plus `1h2m3s`. One chapter per line, for example:

```
00:00:00 Intro
00:12:30 Boss fight
1:02:03.250 - Credits
```

**Import from text** and the **Chapter wizard** also read numbered lists, tables, OGM chapter lists, Matroska chapter XML and FFmpeg chapter files (FFMETADATA1). See [Chapter creator and Chapter wizard](single-file-presets.md#chapter-creator-and-chapter-wizard).

Chapter times count from the start of the trimmed output.

The **Chapter wizard…** is more forgiving: paste a list from anywhere and it finds the time on each line, at the start, at the end or in brackets, as `h:mm:ss` or `mm:ss`. A list from a web page usually counts from the start of the original video, so when you have set a trim start, the wizard offers to take the trim start off every time. See [Chapter creator and Chapter wizard](single-file-presets.md#chapter-creator-and-chapter-wizard) for the whole window.

Next: [Presets](presets.md)

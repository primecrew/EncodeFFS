# Trim and time formats

[Back to the guide](README.md)

## Trim

Re-encode, Batch re-encode and Custom pipeline have a **Trim** section.

The Trim section of Re-encode video has **Trim 1 (Start)** and **Trim 2 (Length)**, with a line below that shows what is kept.

- **Trim 1 (Start)**: where the output starts. `0` = the beginning of the video. For example, `5:00` skips the first 5 minutes.
- **Trim 2 (Length)**: how long to keep after Trim 1. `0` = keep to the end of the video. For example, Trim 1 = `5:00` and Trim 2 = `10:00` keeps 5:00 to 15:00.
- Leave both at `0` to keep the whole video.
- Where the length of the source is known, a line shows what is kept, for example "Keeps 5:00 to 15:00 (length 10:00 of 1:30:00)". With Trim 2 at `0`, it reads "Keeps 5:00 to end (length …)".
- If Trim 2 asks for more than is left, the output stops at the end of the video and a warning says so. The job still runs.
- If Trim 1 is at or past the end of the video, a warning and a pop-up say so.
- Older saved presets and drafts that used the old **From End** box (how much to cut off the end) still load. That old value is not turned into a length, so Trim 2 starts at `0` (keep to the end). Check Trim 2 if an old preset cut time off the end.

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

The chapter creator's **set from timestamp** and **import from text** accept the same forms, plus `1h2m3s`. One chapter per line, for example:

```
00:00:00 Intro
00:12:30 Boss fight
1:02:03.250 - Credits
```

Chapter times count from the start of the trimmed output.

The **Chapter wizard…** is more forgiving: paste a list from anywhere and it finds the time on each line, at the start, at the end or in brackets, as `h:mm:ss` or `mm:ss`. A list from a web page usually counts from the start of the original video, so when you have set a trim start, the wizard offers to take the trim start off every time. See [Chapter creator and Chapter wizard](single-file-presets.md#chapter-creator-and-chapter-wizard) for the whole window.

Next: [Presets](presets.md)

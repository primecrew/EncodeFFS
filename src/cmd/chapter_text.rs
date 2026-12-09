//! The Chapter wizard's brains: a lenient reader for pasted chapter lists (web pages,
//! video descriptions, notes) plus the small list operations the wizard offers
//! (shift by the trim start, sort, add a first chapter, check, save).
//!
//! `chapters::parse_chapter_list` stays the strict importer (time must be the first
//! word); this module is separate on purpose and never changes its behaviour.

use super::chapters::{fmt_ms, Chapter, ManualChapter};

/// One chapter found in pasted text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub ms: i64,
    pub title: String,
    /// 1-based line in the pasted text (0 for a chapter the wizard added).
    pub line: usize,
}

/// Result of reading pasted text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pasted {
    pub chapters: Vec<Found>,
    /// Lines with something on them but no usable time: (1-based line number, text).
    pub skipped: Vec<(usize, String)>,
}

struct Time {
    start: usize,
    end: usize,
    ms: i64,
}

fn is_digit(c: char) -> bool {
    c.is_ascii_digit()
}

/// Every `h:mm:ss` / `mm:ss` (optionally `.mmm`) in the line, left to right.
fn find_times(c: &[char]) -> Vec<Time> {
    let n = c.len();
    let mut out = vec![];
    let mut i = 0;
    while i < n {
        let prev_ok = i == 0 || !(c[i - 1].is_alphanumeric() || c[i - 1] == ':' || c[i - 1] == '.');
        if !(is_digit(c[i]) && prev_ok) {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < n && is_digit(c[j]) {
            j += 1;
        }
        let g1: String = c[i..j].iter().collect();
        let two = |p: usize| p + 2 <= n && is_digit(c[p]) && is_digit(c[p + 1]) && !(p + 2 < n && is_digit(c[p + 2]));
        if g1.len() > 3 || j >= n || c[j] != ':' || !two(j + 1) {
            i = j.max(i + 1);
            continue;
        }
        let g2: i64 = c[j + 1..j + 3].iter().collect::<String>().parse().unwrap_or(99);
        let mut end = j + 3;
        let mut g3 = None;
        if end < n && c[end] == ':' && two(end + 1) {
            g3 = Some(c[end + 1..end + 3].iter().collect::<String>().parse::<i64>().unwrap_or(99));
            end += 3;
        }
        // optional fraction, only when digits follow the dot
        let mut frac = 0i64;
        if end + 1 < n && c[end] == '.' && is_digit(c[end + 1]) {
            let mut k = end + 1;
            let mut digits = String::new();
            while k < n && is_digit(c[k]) {
                digits.push(c[k]);
                k += 1;
            }
            let d: String = digits.chars().chain("000".chars()).take(3).collect();
            frac = d.parse().unwrap_or(0);
            end = k;
        }
        // a further ":digit" means this is not a clean time ("1:02:3", "1:02:03:04")
        let glued = end + 1 < n && c[end] == ':' && is_digit(c[end + 1]);
        let first: i64 = g1.parse().unwrap_or(0);
        let (h, m, s) = match g3 {
            Some(s) => (first, g2, s),
            None => (0, first, g2),
        };
        let valid = !glued && (g3.is_none() || g2 < 60) && s < 60;
        if valid {
            out.push(Time { start: i, end, ms: ((h * 60 + m) * 60 + s) * 1000 + frac });
            i = end;
        } else {
            i = end.max(i + 1);
        }
    }
    out
}

/// Remove `[1]`, `[[1]`, `[1]]`, `[1, 2]`, `[citation needed]` and similar markers.
fn strip_citations(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let n = c.len();
    let mut out = String::new();
    let mut i = 0;
    while i < n {
        if c[i] == '[' {
            let mut k = i;
            while k < n && c[k] == '[' {
                k += 1;
            }
            let mut e = k;
            while e < n && c[e] != ']' && c[e] != '[' {
                e += 1;
            }
            let body: String = c[k..e].iter().collect();
            if is_marker(&body) {
                let mut z = e;
                while z < n && c[z] == ']' {
                    z += 1;
                }
                i = z;
                continue;
            }
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

fn is_marker(body: &str) -> bool {
    let b = body.trim().to_lowercase();
    if b.is_empty() {
        return false;
    }
    if b.chars().all(|ch| ch.is_ascii_digit() || matches!(ch, ',' | ' ' | '-' | '–')) {
        return true;
    }
    if b.len() == 1 && b.chars().all(|ch| ch.is_ascii_lowercase()) {
        return true;
    }
    const WORDS: [&str; 7] = ["citation needed", "clarification needed", "when?", "who?", "original research?", "dubious", "verify"];
    WORDS.contains(&b.as_str()) || ["note ", "nb ", "citation ", "cn "].iter().any(|p| b.starts_with(p) && b[p.len()..].chars().all(|ch| ch.is_ascii_digit()) && b.len() > p.len())
}

fn clean_spaces(s: &str) -> String {
    s.chars().map(|c| if c.is_whitespace() || matches!(c, '\u{200b}' | '\u{feff}') { ' ' } else { c }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

const LEAD_BULLETS: &[char] = &['•', '·', '▪', '◦', '●', '‣', '-', '–', '—', '−', '*', '>', '○', '■'];

/// Leading bullets and list numbers ("-", "•", "*", "1.", "2)").
fn strip_list_marker(s: &str) -> String {
    let mut t = s.trim_start().to_string();
    for _ in 0..4 {
        let before = t.len();
        t = t.trim_start_matches(|c: char| c.is_whitespace() || LEAD_BULLETS.contains(&c)).to_string();
        let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
        if (1..=3).contains(&digits) {
            let mut rest = t.chars().skip(digits);
            if matches!(rest.next(), Some('.' | ')')) && rest.next().map(|c| c.is_whitespace()).unwrap_or(false) {
                let r: String = t.chars().skip(digits + 1).collect();
                if !r.trim().is_empty() {
                    t = r;
                }
            }
        }
        if t.len() == before {
            break;
        }
    }
    t
}

fn trim_separators(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut a = 0;
    while a < c.len() {
        let x = c[a];
        let sep = x.is_whitespace()
            || matches!(x, '-' | '–' | '—' | '−' | '|' | ':' | ')' | ']' | '}' | '>' | '•' | '·' | '*')
            || (x == '.' && c.get(a + 1).map(|n| n.is_whitespace()).unwrap_or(true));
        if !sep {
            break;
        }
        a += 1;
    }
    let mut b = c.len();
    while b > a {
        let x = c[b - 1];
        if x.is_whitespace() || matches!(x, '-' | '–' | '—' | '−' | '|' | ':' | '(' | '[' | '{' | ',' | ';') {
            b -= 1;
        } else {
            break;
        }
    }
    c[a..b].iter().collect()
}

/// Keep balanced quotes, drop one dangling quote at either end.
fn fix_quotes(s: &str) -> String {
    let is_q = |c: char| matches!(c, '"' | '“' | '”' | '„');
    let count = s.chars().filter(|c| is_q(*c)).count();
    if count % 2 == 0 {
        return s.to_string();
    }
    let mut ch: Vec<char> = s.chars().collect();
    if ch.first().map(|c| is_q(*c)).unwrap_or(false) {
        ch.remove(0);
    } else if ch.last().map(|c| is_q(*c)).unwrap_or(false) {
        ch.pop();
    }
    ch.into_iter().collect::<String>().trim().to_string()
}

fn is_open(c: char) -> bool {
    matches!(c, '(' | '[' | '{' | '<')
}

fn closer(c: char) -> char {
    match c {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        _ => '>',
    }
}

/// Read one line: the time and the cleaned title, or None when there is no time.
fn read_line(line: &str) -> Option<(i64, String)> {
    let line = clean_spaces(&strip_citations(line));
    let line = strip_list_marker(&line);
    let c: Vec<char> = line.chars().collect();
    let times = find_times(&c);
    if times.is_empty() {
        return None;
    }
    let only_open = |s: &[char]| s.iter().all(|x| x.is_whitespace() || is_open(*x) || matches!(x, '"' | '“'));
    let only_close = |s: &[char]| s.iter().all(|x| x.is_whitespace() || matches!(x, ')' | ']' | '}' | '>' | '"' | '”' | '-' | '–' | '—' | '|' | ':' | '.'));
    let t = times
        .iter()
        .find(|t| only_open(&c[..t.start]))
        .or_else(|| times.iter().rev().find(|t| only_close(&c[t.end..])))
        .unwrap_or(&times[0]);
    let mut before: Vec<char> = c[..t.start].to_vec();
    let mut after: Vec<char> = c[t.end..].to_vec();
    // "(12:30)" / "[12:30]": drop the brackets that wrap the time
    let bt = before.iter().rposition(|x| !x.is_whitespace());
    let at = after.iter().position(|x| !x.is_whitespace());
    if let (Some(b), Some(a)) = (bt, at) {
        if is_open(before[b]) && after[a] == closer(before[b]) {
            before.truncate(b);
            after.drain(..=a);
        }
    }
    let before: String = before.into_iter().collect();
    let after: String = after.into_iter().collect();
    let joined = format!("{} {}", trim_separators(&before), trim_separators(&after));
    let title = fix_quotes(&trim_separators(&clean_spaces(&joined)));
    Some((t.ms, clean_spaces(&title)))
}

/// Read pasted text leniently. A time may be anywhere in the line (start, end, or in
/// brackets), `h:mm:ss` or `mm:ss` with an optional `.mmm`. Citation markers, bullets,
/// numbering and the separator after the time are removed. Lines without a time are
/// listed as skipped; blank lines are ignored.
pub fn parse_pasted(text: &str) -> Pasted {
    let mut out = Pasted::default();
    for (i, raw) in text.lines().enumerate() {
        let raw = raw.trim().trim_start_matches('\u{feff}');
        if raw.is_empty() {
            continue;
        }
        match read_line(raw) {
            Some((ms, title)) => out.chapters.push(Found { ms, title, line: i + 1 }),
            None => out.skipped.push((i + 1, raw.to_string())),
        }
    }
    out
}

/// Shift times back by the trim start, the way `chapters::from_source` does: chapters
/// before the trim start are dropped. Returns how many were dropped.
pub fn shift_back(list: &[Found], trim_start_s: f64) -> (Vec<Found>, usize) {
    let trim = (trim_start_s * 1000.0).round() as i64;
    let kept: Vec<Found> = list.iter().filter(|f| f.ms - trim >= 0).map(|f| Found { ms: f.ms - trim, ..f.clone() }).collect();
    let dropped = list.len() - kept.len();
    (kept, dropped)
}

/// Stable sort by time.
pub fn sort_by_time(list: &mut [Found]) {
    list.sort_by_key(|f| f.ms);
}

/// Put a first chapter at 0:00 when nothing starts there. Returns true when added.
pub fn add_start(list: &mut Vec<Found>, title: &str) -> bool {
    if list.iter().any(|f| f.ms == 0) {
        return false;
    }
    list.insert(0, Found { ms: 0, title: title.to_string(), line: 0 });
    true
}

/// What looks wrong with a list (row numbers are 1-based).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Check {
    pub past_end: Vec<usize>,
    pub out_of_order: Vec<usize>,
    pub duplicates: Vec<usize>,
    pub no_start: bool,
}

impl Check {
    pub fn ok(&self) -> bool {
        self.past_end.is_empty() && self.out_of_order.is_empty() && self.duplicates.is_empty() && !self.no_start
    }
}

/// Check the list against the video length (after trim) when it is known.
/// "Past the end" matches `chapters::build_chapters`: a chapter must start before the end.
pub fn check(list: &[Found], duration_s: Option<f64>) -> Check {
    let mut c = Check { no_start: !list.is_empty() && !list.iter().any(|f| f.ms == 0), ..Default::default() };
    let end = duration_s.filter(|d| *d > 0.0).map(|d| (d * 1000.0).round() as i64);
    for (i, f) in list.iter().enumerate() {
        if end.map(|e| f.ms >= e).unwrap_or(false) {
            c.past_end.push(i + 1);
        }
        if i > 0 && f.ms < list[i - 1].ms {
            c.out_of_order.push(i + 1);
        }
        if list[..i].iter().any(|g| g.ms == f.ms) {
            c.duplicates.push(i + 1);
        }
    }
    c
}

/// Entries for the manual chapter list.
pub fn to_manual(list: &[Found]) -> Vec<ManualChapter> {
    list.iter().map(|f| ManualChapter { time: fmt_ms(f.ms), title: f.title.clone() }).collect()
}

/// A plain "00:00:00 Title" list, one chapter per line.
pub fn to_text_list(list: &[Found], crlf: bool) -> String {
    let nl = if crlf { "\r\n" } else { "\n" };
    let mut s = String::new();
    for f in list {
        s.push_str(&fmt_ms(f.ms));
        if !f.title.is_empty() {
            s.push(' ');
            s.push_str(&f.title);
        }
        s.push_str(nl);
    }
    s
}

/// Resolve the list into chapters for an FFMETADATA file: sorted, one per time, none
/// past the end, END = next START (the last one ends at the video length, or one second
/// after its start when the length is unknown). Untitled ones are named "Chapter N".
/// Returns the chapters, how many duplicates and how many past-the-end ones were left out.
pub fn to_chapters(list: &[Found], duration_s: Option<f64>) -> (Vec<Chapter>, usize, usize) {
    let end_total = duration_s.filter(|d| *d > 0.0).map(|d| (d * 1000.0).round() as i64);
    let mut sorted: Vec<&Found> = list.iter().collect();
    sorted.sort_by_key(|f| f.ms);
    let mut kept: Vec<&Found> = vec![];
    let (mut dups, mut past) = (0, 0);
    for f in sorted {
        if end_total.map(|e| f.ms >= e).unwrap_or(false) {
            past += 1;
        } else if kept.last().map(|k| k.ms == f.ms).unwrap_or(false) {
            dups += 1;
        } else {
            kept.push(f);
        }
    }
    let chapters = kept
        .iter()
        .enumerate()
        .map(|(i, f)| Chapter {
            start_ms: f.ms,
            end_ms: kept.get(i + 1).map(|n| n.ms).or(end_total).unwrap_or(f.ms + 1000),
            title: if f.title.is_empty() { format!("Chapter {}", i + 1) } else { f.title.clone() },
        })
        .collect();
    (chapters, dups, past)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "0:00:00 – Hawkeye cold open\n0:14:50 – Endgame title screen\n0:20:01 – \"Five years later\" time jump\n1:05:13 – Time Heist begins\n1:59:54 – Hulk snaps everyone back\n2:11:59 – \"Ok Thor, hit me\" [[1]";

    fn one(line: &str) -> (i64, String) {
        parse_pasted(line).chapters.first().map(|f| (f.ms, f.title.clone())).unwrap_or_else(|| panic!("no chapter in {line:?}"))
    }

    #[test]
    fn the_sample_paste() {
        let p = parse_pasted(SAMPLE);
        assert!(p.skipped.is_empty());
        let got: Vec<(String, &str)> = p.chapters.iter().map(|f| (fmt_ms(f.ms), f.title.as_str())).collect();
        assert_eq!(
            got,
            vec![
                ("00:00:00".to_string(), "Hawkeye cold open"),
                ("00:14:50".to_string(), "Endgame title screen"),
                ("00:20:01".to_string(), "\"Five years later\" time jump"),
                ("01:05:13".to_string(), "Time Heist begins"),
                ("01:59:54".to_string(), "Hulk snaps everyone back"),
                ("02:11:59".to_string(), "\"Ok Thor, hit me\""),
            ]
        );
        assert_eq!(p.chapters[5].line, 6);
    }

    #[test]
    fn time_at_the_end_or_in_brackets() {
        assert_eq!(one("Intro - 1:02:03"), (3_723_000, "Intro".into()));
        assert_eq!(one("Boss fight (12:30)"), (750_000, "Boss fight".into()));
        assert_eq!(one("(12:30) Boss fight"), (750_000, "Boss fight".into()));
        assert_eq!(one("[0:45] Credits"), (45_000, "Credits".into()));
        assert_eq!(one("Credits [1:02:03.250]"), (3_723_250, "Credits".into()));
        assert_eq!(one("Credits | 5:00"), (300_000, "Credits".into()));
        assert_eq!(one("12:30: Boss fight"), (750_000, "Boss fight".into()));
        assert_eq!(one("12:30 | Boss fight"), (750_000, "Boss fight".into()));
        assert_eq!(one("12:30 — Boss fight"), (750_000, "Boss fight".into()));
        assert_eq!(one("0:00"), (0, String::new()));
    }

    #[test]
    fn time_forms() {
        assert_eq!(one("1:02:03.5 x").0, 3_723_500);
        assert_eq!(one("02:03 x").0, 123_000);
        assert_eq!(one("75:30 long first part").0, 4_530_000);
        assert_eq!(one("2:03.25 x").0, 123_250);
        assert_eq!(one("10:05:00 x").0, 36_300_000);
    }

    #[test]
    fn citations_bullets_and_numbering() {
        assert_eq!(one("0:14:50 Endgame title screen [1]"), (890_000, "Endgame title screen".into()));
        assert_eq!(one("0:14:50 Endgame [[1]"), (890_000, "Endgame".into()));
        assert_eq!(one("0:14:50 Endgame [1]]"), (890_000, "Endgame".into()));
        assert_eq!(one("0:14:50 Endgame[2][3]"), (890_000, "Endgame".into()));
        assert_eq!(one("0:14:50 Endgame [citation needed]"), (890_000, "Endgame".into()));
        assert_eq!(one("0:14:50 Endgame [1, 2]"), (890_000, "Endgame".into()));
        assert_eq!(one("• 0:14:50 – Endgame"), (890_000, "Endgame".into()));
        assert_eq!(one("- 0:14:50 Endgame"), (890_000, "Endgame".into()));
        assert_eq!(one("* 0:14:50 Endgame"), (890_000, "Endgame".into()));
        assert_eq!(one("3. 0:14:50 Endgame"), (890_000, "Endgame".into()));
        assert_eq!(one("12) 0:14:50 Endgame"), (890_000, "Endgame".into()));
        assert_eq!(one("1. Endgame – 0:14:50"), (890_000, "Endgame".into()));
        // a bracket that is not a citation stays
        assert_eq!(one("0:14:50 Endgame [Director's cut]").1, "Endgame [Director's cut]");
    }

    #[test]
    fn quotes() {
        assert_eq!(one("0:10 \"Ok Thor, hit me\"").1, "\"Ok Thor, hit me\"");
        assert_eq!(one("0:10 “Ok Thor” returns").1, "“Ok Thor” returns");
        assert_eq!(one("0:10 \"Ok Thor, hit me").1, "Ok Thor, hit me");
        assert_eq!(one("0:10 Ok Thor, hit me\"").1, "Ok Thor, hit me");
        assert_eq!(one("0:10 Thor's hammer").1, "Thor's hammer");
    }

    #[test]
    fn skipped_lines_are_listed_with_numbers() {
        let p = parse_pasted("Chapters:\n\n0:00 Intro\nsee the description\n1:75 bad seconds\n3:00 Outro\n");
        assert_eq!(p.chapters.len(), 2);
        assert_eq!(p.skipped, vec![(1, "Chapters:".to_string()), (4, "see the description".to_string()), (5, "1:75 bad seconds".to_string())]);
        assert_eq!(p.chapters[1].line, 6);
    }

    #[test]
    fn plain_numbers_are_not_times() {
        assert!(parse_pasted("Part 2 of 3\nScore 3-2\nIt was 12.30 pm").chapters.is_empty());
        assert_eq!(parse_pasted("Part 2 of 3").skipped.len(), 1);
    }

    #[test]
    fn strict_parser_is_unchanged() {
        assert!(super::super::chapters::parse_chapter_list("Intro 0:00").is_err());
    }

    fn f(ms: i64, t: &str) -> Found {
        Found { ms, title: t.into(), line: 1 }
    }

    #[test]
    fn shift_matches_from_source() {
        let src = [(10.0, "a".to_string()), (700.0, "b".to_string()), (900.0, "c".to_string())];
        let want = super::super::chapters::from_source(&src, 600.0, 1e9);
        let list: Vec<Found> = src.iter().map(|(s, t)| f((s * 1000.0) as i64, t)).collect();
        let (got, dropped) = shift_back(&list, 600.0);
        assert_eq!(dropped, 1);
        assert_eq!(to_manual(&got), want);
    }

    #[test]
    fn checks() {
        let list = vec![f(60_000, "a"), f(30_000, "b"), f(30_000, "c"), f(500_000, "d")];
        let c = check(&list, Some(300.0));
        assert_eq!(c.past_end, vec![4]);
        assert_eq!(c.out_of_order, vec![2]);
        assert_eq!(c.duplicates, vec![3]);
        assert!(c.no_start);
        assert!(check(&list, None).past_end.is_empty());
        let mut s = list.clone();
        sort_by_time(&mut s);
        assert!(check(&s, None).out_of_order.is_empty());
        assert!(add_start(&mut s, "Start"));
        assert!(!add_start(&mut s, "Start"));
        assert!(!check(&s, None).no_start);
        assert!(check(&[f(0, "a"), f(5000, "b")], Some(10.0)).ok());
    }

    #[test]
    fn saving() {
        let list = vec![f(5000, "b"), f(0, ""), f(5000, "dup"), f(99_000, "late")];
        let (ch, dups, past) = to_chapters(&list, Some(60.0));
        assert_eq!((dups, past), (1, 1));
        assert_eq!(ch.len(), 2);
        assert_eq!((ch[0].start_ms, ch[0].end_ms, ch[0].title.as_str()), (0, 5000, "Chapter 1"));
        assert_eq!((ch[1].start_ms, ch[1].end_ms, ch[1].title.as_str()), (5000, 60_000, "b"));
        assert_eq!(to_text_list(&[f(0, "Intro"), f(61_000, "")], false), "00:00:00 Intro\n00:01:01\n");
        assert_eq!(to_text_list(&[f(0, "Intro")], true), "00:00:00 Intro\r\n");
        let (unknown, _, _) = to_chapters(&[f(0, "a")], None);
        assert_eq!(unknown[0].end_ms, 1000);
    }
}

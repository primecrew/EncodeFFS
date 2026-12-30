//! The Chapter wizard's brains: a lenient reader for pasted chapter lists (web pages,
//! video descriptions, notes) plus the small list operations the wizard offers
//! (shift by the trim start, sort, add a first chapter, check, save).
//!
//! Since 1.5.14 the Chapter creator's Import from text uses this same reader, so both
//! accept the same pasted lists. `chapters::parse_chapter_list` stays as the strict
//! "time first" reader for other callers.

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
    /// Which kind of list the text was.
    pub kind: ListKind,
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
        // optional fraction ("." or SRT-style ","), rounded to milliseconds
        let mut frac = 0i64;
        if end + 1 < n && (c[end] == '.' || c[end] == ',') && is_digit(c[end + 1]) {
            let mut k = end + 1;
            let mut digits = String::new();
            while k < n && is_digit(c[k]) {
                digits.push(c[k]);
                k += 1;
            }
            frac = frac_ms(&digits);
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
fn read_line_all(line: &str) -> Option<(i64, String)> {
    let line = clean_spaces(&strip_citations(line));
    let line = strip_list_marker(&line);
    let c: Vec<char> = line.chars().collect();
    let times = find_times_all(&c);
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


// ── Broader list formats (1.5.14) ─────────────────────────────────────────────

/// Which kind of chapter list the pasted text was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ListKind {
    /// Plain lines such as "0:00 Intro", including numbered or column layouts.
    #[default]
    Simple,
    /// OGM / simple chapter format: CHAPTER01=00:00:00.000 and CHAPTER01NAME=Intro.
    Ogm,
    /// Matroska chapter XML (<ChapterAtom> … <ChapterTimeStart> …).
    MatroskaXml,
}

/// Round a fraction of a second (digits after "." or ",") to milliseconds.
fn frac_ms(digits: &str) -> i64 {
    let d: String = digits.chars().take(9).collect();
    let v: f64 = format!("0.{d}").parse().unwrap_or(0.0);
    (v * 1000.0).round() as i64
}

/// "1h02m03s", "1h 2m 3s", "2m3s", "45s": at least one bare unit letter. Returns (end, ms).
fn word_time_at(c: &[char], i: usize) -> Option<(usize, i64)> {
    let n = c.len();
    let mut k = i;
    let mut total = 0f64;
    let mut units = 0;
    let mut last_rank = 0; // h=1, m=2, s=3, must increase
    loop {
        let ds = k;
        while k < n && is_digit(c[k]) {
            k += 1;
        }
        if k == ds || k - ds > 6 {
            break;
        }
        let mut val: f64 = c[ds..k].iter().collect::<String>().parse().ok()?;
        if k + 1 < n && c[k] == '.' && is_digit(c[k + 1]) {
            let fs = k + 1;
            let mut e = fs;
            while e < n && is_digit(c[e]) {
                e += 1;
            }
            val += frac_ms(&c[fs..e].iter().collect::<String>()) as f64 / 1000.0;
            k = e;
        }
        let mut u = k;
        while u < n && c[u] == ' ' {
            u += 1;
        }
        if u >= n {
            break;
        }
        let rank = match c[u].to_ascii_lowercase() {
            'h' => 1,
            'm' => 2,
            's' => 3,
            _ => break,
        };
        // the unit letter must stand alone ("5 men" is not a time)
        if u + 1 < n && c[u + 1].is_alphabetic() {
            break;
        }
        if rank <= last_rank {
            break;
        }
        total += val * match rank {
            1 => 3600.0,
            2 => 60.0,
            _ => 1.0,
        };
        units += 1;
        last_rank = rank;
        k = u + 1;
        let mut p = k;
        while p < n && c[p] == ' ' {
            p += 1;
        }
        if p < n && is_digit(c[p]) && rank < 3 {
            k = p;
            continue;
        }
        break;
    }
    if units == 0 {
        return None;
    }
    Some((k, (total * 1000.0).round() as i64))
}

/// Every time in the line, left to right: colon times and "1h02m03s" style times.
fn find_times_all(c: &[char]) -> Vec<Time> {
    let colon = find_times(c);
    let n = c.len();
    let mut out: Vec<Time> = vec![];
    let mut i = 0;
    while i < n {
        if let Some(t) = colon.iter().find(|t| t.start == i) {
            out.push(Time { start: t.start, end: t.end, ms: t.ms });
            i = t.end;
            continue;
        }
        let prev_ok = i == 0 || !(c[i - 1].is_alphanumeric() || c[i - 1] == ':' || c[i - 1] == '.' || c[i - 1] == ',');
        let in_colon = colon.iter().any(|t| i > t.start && i < t.end);
        if is_digit(c[i]) && prev_ok && !in_colon {
            if let Some((end, ms)) = word_time_at(c, i) {
                out.push(Time { start: i, end, ms });
                i = end;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// SRT-style "00:05:37,086" -> "00:05:37.086".
fn comma_fractions(line: &str) -> String {
    let c: Vec<char> = line.chars().collect();
    let n = c.len();
    let mut out = String::new();
    let mut i = 0;
    while i < n {
        if c[i] == ',' && i > 0 && is_digit(c[i - 1]) && i + 1 < n && is_digit(c[i + 1]) {
            let mut s = i;
            while s > 0 && is_digit(c[s - 1]) {
                s -= 1;
            }
            let colon_before = s > 0 && c[s - 1] == ':' && i - s == 2;
            if colon_before {
                out.push('.');
                i += 1;
                continue;
            }
        }
        out.push(c[i]);
        i += 1;
    }
    out
}


/// Split a CSV line, honouring quotes.
fn split_csv(line: &str, sep: char) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut q = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '"' {
            if q && chars.peek() == Some(&'"') {
                cur.push('"');
                chars.next();
            } else {
                q = !q;
            }
        } else if ch == sep && !q {
            out.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    out.push(cur.trim().to_string());
    out
}

fn split_multi_space(line: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut spaces = 0;
    for ch in line.chars() {
        if ch == ' ' {
            spaces += 1;
            continue;
        }
        if spaces >= 2 && !cur.is_empty() {
            out.push(cur.trim().to_string());
            cur.clear();
        } else if spaces == 1 && !cur.is_empty() {
            cur.push(' ');
        }
        spaces = 0;
        cur.push(ch);
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_string());
    }
    out
}

/// Milliseconds when the whole field is a time (optionally in brackets).
fn field_time(s: &str) -> Option<i64> {
    let t = s.trim().trim_matches(|c| matches!(c, '[' | ']' | '(' | ')'));
    if t.is_empty() {
        return None;
    }
    let t2 = comma_fractions(t);
    let c: Vec<char> = t2.chars().collect();
    let times = find_times_all(&c);
    if times.len() == 1 && times[0].start == 0 && times[0].end == c.len() {
        Some(times[0].ms)
    } else {
        None
    }
}

/// Columns when the line clearly has them: tabs, pipes, CSV commas / semicolons, or
/// runs of 2+ spaces. None for a plain line.
fn split_columns(line: &str) -> Option<Vec<String>> {
    if line.contains('\t') {
        let cols: Vec<String> = line.split('\t').map(|s| s.trim().to_string()).collect();
        if cols.iter().filter(|s| !s.is_empty()).count() >= 2 {
            return Some(cols);
        }
        return None;
    }
    if line.contains('|') {
        let cols: Vec<String> = line.split('|').map(|s| s.trim().to_string()).collect();
        if cols.iter().filter(|s| !s.is_empty()).count() >= 2 && cols.iter().any(|s| field_time(s).is_some()) {
            return Some(cols);
        }
    }
    for sep in [',', ';'] {
        let cols = split_csv(line, sep);
        if cols.len() >= 3 && cols.iter().any(|s| field_time(s).is_some()) {
            return Some(cols);
        }
        if cols.len() == 2 && sep == ';' && cols.iter().any(|s| field_time(s).is_some()) {
            return Some(cols);
        }
    }
    let cols = split_multi_space(line);
    let n_times = cols.iter().filter(|s| field_time(s).is_some()).count();
    if cols.len() >= 2 && n_times >= 1 && n_times < cols.len() {
        return Some(cols);
    }
    None
}

/// A field that is only a row number: "1", "01", "#1", "1.", "1)".
fn field_row_number(s: &str) -> Option<u32> {
    let t = s.trim();
    let t = t.strip_prefix('#').unwrap_or(t);
    let t = t.strip_suffix(['.', ')']).unwrap_or(t);
    if (1..=3).contains(&t.len()) && t.chars().all(is_digit) {
        t.parse().ok()
    } else {
        None
    }
}

/// Remove a leading "Chapter", "Scene", "Ch." or "Ch" word. Returns (rest, found).
fn strip_label_word(s: &str) -> (&str, bool) {
    let lower = s.to_lowercase();
    for w in ["chapter", "scene", "ch.", "ch"] {
        if let Some(rest_l) = lower.strip_prefix(w) {
            let rest = &s[w.len()..];
            let boundary = rest_l.is_empty() || rest_l.starts_with(|c: char| c.is_whitespace() || c.is_ascii_digit());
            if boundary && (w != "ch" || rest_l.starts_with(char::is_whitespace)) {
                let r = rest.trim_start();
                if r.chars().next().map(is_digit).unwrap_or(false) {
                    return (r, true);
                }
            }
        }
    }
    (s, false)
}

/// A field that is only a chapter label: "Chapter 1", "Ch. 02", "Scene 3".
fn field_label_only(s: &str) -> bool {
    let (rest, had) = strip_label_word(s.trim());
    had && field_row_number(rest.trim_end_matches([':', '.', '-'])).is_some()
}

fn strip_wrapping_quotes(s: &str) -> String {
    let t = s.trim();
    let c: Vec<char> = t.chars().collect();
    if c.len() >= 2 {
        let (a, b) = (c[0], c[c.len() - 1]);
        let pair = (a == '"' && b == '"') || (a == '\u{201c}' && b == '\u{201d}') || (a == '\'' && b == '\'');
        if pair && !c[1..c.len() - 1].contains(&a) {
            return c[1..c.len() - 1].iter().collect::<String>().trim().to_string();
        }
    }
    t.to_string()
}

fn clean_title(s: &str) -> String {
    let t = strip_wrapping_quotes(s);
    let t = strip_wrapping_quotes(&trim_separators(&t));
    clean_spaces(&fix_quotes(&trim_separators(&t)))
}

/// Read one column-layout line: (ms, title). None when no column is purely a time.
fn read_columns(cols: &[String]) -> Option<(i64, String)> {
    let times: Vec<usize> = cols.iter().enumerate().filter(|(_, s)| field_time(s).is_some()).map(|(i, _)| i).collect();
    let first = *times.first()?;
    let ms = field_time(&cols[first])?;
    let mut parts: Vec<String> = vec![];
    let mut labels: Vec<String> = vec![];
    for (i, col) in cols.iter().enumerate() {
        if times.contains(&i) || col.is_empty() {
            continue;
        }
        // a row number or "Chapter N" label in front of the title
        if parts.is_empty() && (field_row_number(col).is_some() || field_label_only(col)) {
            labels.push(col.clone());
            continue;
        }
        parts.push(col.clone());
    }
    // nothing but the label: keep it as the title ("Chapter 1")
    let title = if parts.is_empty() { labels.join(" ") } else { parts.join(" ") };
    Some((ms, clean_title(&title)))
}


fn looks_like_ogm(text: &str) -> bool {
    text.lines().any(|l| {
        let l = l.trim().trim_start_matches('\u{feff}').to_ascii_uppercase();
        match l.split_once('=') {
            Some((key, _)) => match key.trim().strip_prefix("CHAPTER") {
                Some(rest) => {
                    let num = rest.strip_suffix("NAME").unwrap_or(rest);
                    !num.is_empty() && num.chars().all(is_digit)
                }
                None => false,
            },
            None => false,
        }
    })
}

fn looks_like_matroska_xml(text: &str) -> bool {
    let l = text.to_ascii_lowercase();
    l.contains("<chapteratom") || l.contains("<chaptertimestart")
}

fn parse_ogm(text: &str) -> Pasted {
    let mut out = Pasted { kind: ListKind::Ogm, ..Default::default() };
    let mut starts: Vec<(u32, i64, usize)> = vec![];
    let mut names: Vec<(u32, String)> = vec![];
    for (i, raw) in text.lines().enumerate() {
        let l = raw.trim().trim_start_matches('\u{feff}');
        if l.is_empty() {
            continue;
        }
        let mut done = false;
        if let Some((key, val)) = l.split_once('=') {
            let k = key.trim().to_ascii_uppercase();
            if let Some(rest) = k.strip_prefix("CHAPTER") {
                if let Some(num) = rest.strip_suffix("NAME") {
                    if let Ok(n) = num.parse::<u32>() {
                        names.push((n, clean_title(val)));
                        done = true;
                    }
                } else if let Ok(n) = rest.parse::<u32>() {
                    if let Some(ms) = field_time(val) {
                        starts.push((n, ms, i + 1));
                        done = true;
                    }
                }
            }
        }
        if !done {
            out.skipped.push((i + 1, l.to_string()));
        }
    }
    for (n, ms, line) in starts {
        let title = names.iter().find(|(m, _)| *m == n).map(|(_, t)| t.clone()).unwrap_or_default();
        out.chapters.push(Found { ms, title, line });
    }
    out
}

fn xml_unescape(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(p) = rest.find('&') {
        out.push_str(&rest[..p]);
        let tail = &rest[p..];
        let Some(semi) = tail.find(';').filter(|e| *e <= 10) else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let ent = &tail[1..semi];
        let decoded = match ent {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "amp" => Some('&'),
            _ => ent
                .strip_prefix("#x")
                .or_else(|| ent.strip_prefix("#X"))
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| ent.strip_prefix('#').and_then(|d| d.parse::<u32>().ok()))
                .and_then(char::from_u32),
        };
        match decoded {
            Some(ch) => out.push(ch),
            None => out.push_str(&tail[..=semi]),
        }
        rest = &tail[semi + 1..];
    }
    out.push_str(rest);
    out
}

/// Text of the first <tag>…</tag> in the string (tag names case-insensitive).
fn xml_tag<'a>(s: &'a str, tag: &str) -> Option<&'a str> {
    let lower = s.to_ascii_lowercase();
    let open = format!("<{tag}");
    let mut from = 0;
    let start = loop {
        let p = lower[from..].find(&open)? + from;
        let after = lower[p + open.len()..].chars().next();
        if matches!(after, Some('>') | Some(' ') | Some('/') | Some('\t') | Some('\n') | Some('\r')) {
            break p;
        }
        from = p + open.len();
    };
    let gt = lower[start..].find('>')? + start;
    if lower[start..gt].ends_with('/') {
        return Some("");
    }
    let close = format!("</{tag}>");
    let end = lower[gt..].find(&close)? + gt;
    Some(&s[gt + 1..end])
}

fn parse_matroska_xml(text: &str) -> Pasted {
    let mut out = Pasted { kind: ListKind::MatroskaXml, ..Default::default() };
    let lower = text.to_ascii_lowercase();
    let mut pos = 0;
    let mut idx = 0;
    while let Some(p) = lower[pos..].find("<chapteratom") {
        let start = pos + p;
        idx += 1;
        let close = lower[start..].find("</chapteratom>").map(|e| start + e);
        let next = lower[start + 12..].find("<chapteratom").map(|e| start + 12 + e);
        let end = match (close, next) {
            (Some(c), Some(n)) => c.min(n),
            (Some(c), None) => c,
            (None, Some(n)) => n,
            (None, None) => text.len(),
        };
        let atom = &text[start..end];
        let line = text[..start].matches('\n').count() + 1;
        match xml_tag(atom, "chaptertimestart").and_then(|t| field_time(t.trim())) {
            Some(ms) => {
                let title = xml_tag(atom, "chapterstring").map(|t| clean_spaces(&xml_unescape(t.trim()))).unwrap_or_default();
                out.chapters.push(Found { ms, title, line });
            }
            None => out.skipped.push((line, format!("Chapter {idx} has no readable start time"))),
        }
        pos = end.max(start + 12);
    }
    out
}


/// Header rows such as "#  Title  Time", "Chapter,Name,Start", "Number Start End Title".
fn is_header_row(line: &str) -> bool {
    let l = line.trim().to_lowercase();
    if l.is_empty() || !find_times_all(&l.chars().collect::<Vec<_>>()).is_empty() {
        return false;
    }
    let words: Vec<String> = l
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '|' | '\t'))
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '#').to_string())
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() || words.len() > 6 {
        return false;
    }
    const HEAD: [&str; 17] = ["#", "no", "no.", "number", "num", "chapter", "chapters", "ch", "title", "name", "start", "end", "time", "duration", "begin", "stop", "length"];
    words.iter().all(|w| HEAD.contains(&w.as_str())) && words.iter().any(|w| ["title", "name", "start", "time", "number"].contains(&w.as_str()))
}

/// Leading bare number of a title ("1 Target"), with the rest.
fn leading_bare_number(title: &str) -> Option<(u32, String)> {
    let digits = title.chars().take_while(|c| is_digit(*c)).count();
    if !(1..=3).contains(&digits) {
        return None;
    }
    let rest: String = title.chars().skip(digits).collect();
    if !rest.starts_with(' ') {
        return None;
    }
    let rest = rest.trim().to_string();
    if rest.is_empty() || !rest.chars().any(|c| c.is_alphabetic()) {
        return None;
    }
    Some((title[..digits].parse().ok()?, rest))
}

/// Strip an explicit label prefix: "#1", "Chapter 1", "Chapter 01:", "Ch. 1 -",
/// "Scene 1", "1 - ". Returns (label, rest) when there is one.
fn strip_explicit_prefix(title: &str) -> Option<(String, String)> {
    let t = title.trim();
    if let Some(r) = t.strip_prefix('#') {
        let d = r.chars().take_while(|c| is_digit(*c)).count();
        if (1..=3).contains(&d) {
            let after = &r[d..];
            let punct = after.starts_with(['.', ')', ':']);
            if punct || after.starts_with(' ') || after.is_empty() {
                let rest = after.trim_start_matches(['.', ')', ':']).trim().to_string();
                return Some((t[..d + 1].to_string(), rest));
            }
        }
        return None;
    }
    let (rest, had) = strip_label_word(t);
    if had {
        let d = rest.chars().take_while(|c| is_digit(*c)).count();
        if (1..=3).contains(&d) {
            let after = &rest[d..];
            let sep_ok = after.is_empty() || after.starts_with(' ') || after.starts_with([':', '.', ')', '-', '\u{2013}', '\u{2014}']);
            if sep_ok {
                let label_len = t.len() - after.len();
                let cleaned = after.trim_start_matches([':', '.', ')', '-', '\u{2013}', '\u{2014}', ' ']).trim().to_string();
                return Some((t[..label_len].trim().to_string(), cleaned));
            }
        }
        return None;
    }
    let d = t.chars().take_while(|c| is_digit(*c)).count();
    if (1..=3).contains(&d) {
        let after = &t[d..];
        let a = after.trim_start();
        if a.len() < after.len() {
            if let Some(first) = a.chars().next() {
                if matches!(first, '-' | '\u{2013}' | '\u{2014}') {
                    let cleaned = a[first.len_utf8()..].trim().to_string();
                    if !cleaned.is_empty() {
                        return Some((t[..d].to_string(), cleaned));
                    }
                }
            }
        }
    }
    None
}

/// Drop a second time that is an end time or duration right after the start time,
/// e.g. "00:05:37 - 00:11:33 Title" or "Title 00:05:37 – 00:11:33".
fn drop_range_end(line: &str) -> String {
    let c: Vec<char> = line.chars().collect();
    let times = find_times_all(c.as_slice());
    if times.len() < 2 {
        return line.to_string();
    }
    let mut remove: Vec<(usize, usize)> = vec![];
    for w in times.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        if remove.iter().any(|(s, _)| *s == a.start) {
            continue;
        }
        let between: String = c[a.end..b.start].iter().collect();
        let bt = between.trim();
        let gap_ok = matches!(bt, "-" | "\u{2013}" | "\u{2014}" | "-->" | "->" | "to" | "");
        let sep_cols = between.contains('\t') || between.contains('|') || bt == "," || bt == ";";
        if gap_ok || sep_cols {
            let mut e = b.end;
            if e < c.len() && matches!(c[e], ']' | ')') && b.start > 0 && matches!(c[b.start - 1], '[' | '(') {
                e += 1;
            }
            remove.push((a.end, e));
        }
    }
    if remove.is_empty() {
        return line.to_string();
    }
    let mut out = String::new();
    let mut i = 0;
    for (s, e) in remove {
        out.extend(&c[i..s]);
        out.push(' ');
        i = e;
    }
    out.extend(&c[i..]);
    out
}

/// Read pasted text leniently. A time may be anywhere in the line (start, end, or in
/// brackets), as h:mm:ss or mm:ss with an optional fraction, with a comma fraction, or
/// as 1h02m03s. Numbered rows, tab / pipe / CSV / spaced columns, start + end columns,
/// OGM chapter lists and Matroska chapter XML are understood. Citation markers,
/// bullets, row numbers and separators are removed. Lines without a time are listed as
/// skipped; blank lines are ignored.
pub fn parse_pasted(text: &str) -> Pasted {
    let text = text.trim_start_matches('\u{feff}');
    if looks_like_ogm(text) {
        return parse_ogm(text);
    }
    if looks_like_matroska_xml(text) {
        return parse_matroska_xml(text);
    }
    let mut out = Pasted::default();
    // (chapter index, leading bare number, rest of title)
    let mut leads: Vec<Option<(u32, String)>> = vec![];
    for (i, raw) in text.lines().enumerate() {
        let raw = raw.trim_end_matches('\r').trim().trim_start_matches('\u{feff}');
        if raw.is_empty() {
            continue;
        }
        if is_header_row(raw) {
            out.skipped.push((i + 1, raw.to_string()));
            continue;
        }
        let line = comma_fractions(raw);
        let cols = split_columns(&line);
        let got = match cols.as_deref().and_then(read_columns) {
            Some(x) => Some(x),
            None => {
                let l = drop_range_end(&line);
                read_line_all(&l)
            }
        };
        match got {
            Some((ms, title)) => {
                let mut title = title;
                // explicit labels ("Chapter 1", "#1", "1 - ") are row labels on their own
                if let Some((label, rest)) = strip_explicit_prefix(&title) {
                    title = if rest.is_empty() { label } else { clean_title(&rest) };
                }
                leads.push(leading_bare_number(&title));
                out.chapters.push(Found { ms, title, line: i + 1 });
            }
            None => out.skipped.push((i + 1, raw.to_string())),
        }
    }
    // Bare leading numbers ("1 Target") are row numbers only when they count up
    // 1, 2, 3 … (or 0, 1, 2 …) down the list, on at least two lines.
    let numbered: Vec<(usize, u32)> = leads.iter().enumerate().filter_map(|(k, l)| l.as_ref().map(|(n, _)| (k, *n))).collect();
    if numbered.len() >= 2 && numbered.len() * 2 >= out.chapters.len() {
        let first = numbered[0].1;
        let sequential = first <= 1 && numbered.iter().enumerate().all(|(j, (_, n))| *n == first + j as u32);
        if sequential {
            for (k, _) in numbered {
                if let Some((_, rest)) = &leads[k] {
                    out.chapters[k].title = clean_title(rest);
                }
            }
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


#[cfg(test)]
mod broader_lists_1514 {
    use super::*;
    use crate::cmd::chapters::{read_chapter_text, ChapterTextFormat};

    const NUMBERED_TAB_LIST: &str = "1\tTarget\t00:00:00.000\n2\tNight's Rest\t00:05:37.086\n3\tHijackers\t00:11:33.693\n4\tStay on the Path\t00:18:31.109\n5\tJust a Customer\t00:20:47.454\n6\tLook for a Book\t00:24:09.865\n7\tCalled to Account\t00:27:45.038\n8\tCursed Be the Ground\t00:31:29.262\n9\tWe're the Future\t00:33:24.210\n10\tNot Talking But Sharing\t00:39:14.560\n11\tWhat Kind of Book?\t00:45:21.927\n12\tI Love This Guy\t00:49:05.734\n13\tWorth the Trouble\t00:54:17.337\n14\tSaving Solara\t00:58:39.432\n15\tProtected Somehow\t01:03:00.151\n16\tVoice in My Head\t01:05:52.073\n17\tGeorge and Martha\t01:11:50.889\n18\tHomewreckers\t01:16:41.388\n19\tJust a Man\t01:20:52.639\n20\tSolara Unbound\t01:26:22.010\n21\tWest Coast\t01:30:27.713\n22\tBook Contents\t01:34:55.815\n23\tA Million Miles Away\t01:41:13.025\n24\tI Kept the Faith\t01:44:47.114\n25\tEnd Titles\t01:48:41.598\n";

    fn rows(text: &str, lenient: bool) -> Vec<(String, String)> {
        let r = read_chapter_text(text, ChapterTextFormat::Auto, lenient);
        assert!(r.error.is_none(), "{:?}", r.error);
        r.chapters.into_iter().map(|c| (c.time, c.title)).collect()
    }

    fn titles(text: &str) -> Vec<String> {
        parse_pasted(text).chapters.into_iter().map(|f| f.title).collect()
    }

    #[test]
    fn numbered_tab_list_both_paths() {
        for lenient in [true, false] {
            let got = rows(NUMBERED_TAB_LIST, lenient);
            assert_eq!(got.len(), 25, "lenient={lenient}");
            assert_eq!(got[0], ("00:00:00".into(), "Target".into()));
            assert_eq!(got[1], ("00:05:37.086".into(), "Night's Rest".into()));
            assert_eq!(got[10], ("00:45:21.927".into(), "What Kind of Book?".into()));
            assert_eq!(got[24], ("01:48:41.598".into(), "End Titles".into()));
            assert!(got.iter().all(|(_, t)| !t.chars().next().unwrap().is_ascii_digit()), "{got:?}");
        }
        // CRLF and BOM too
        let crlf = format!("\u{feff}{}", NUMBERED_TAB_LIST.replace('\n', "\r\n"));
        assert_eq!(rows(&crlf, false).len(), 25);
        assert_eq!(rows(&crlf, false)[3].1, "Stay on the Path");
    }

    #[test]
    fn numbered_rows_with_spaces_dots_and_labels() {
        assert_eq!(titles("1 Target 00:00:00\n2 Night's Rest 00:05:37\n3 Hijackers 00:11:33"), ["Target", "Night's Rest", "Hijackers"]);
        assert_eq!(titles("01. Target 00:00:00\n02. Night 00:05:37"), ["Target", "Night"]);
        assert_eq!(titles("1) Target 00:00:00\n2) Night 00:05:37"), ["Target", "Night"]);
        assert_eq!(titles("1 - Target 00:00:00\n2 – Night 00:05:37"), ["Target", "Night"]);
        assert_eq!(titles("#1 Target 00:00:00\n#2 Night 00:05:37"), ["Target", "Night"]);
        assert_eq!(titles("Chapter 01 - Target 00:05:00\nChapter 02: Night 00:06:00\nCh. 3 Hijackers 00:07:00\nScene 4 Stay 00:08:00"), ["Target", "Night", "Hijackers", "Stay"]);
        // nothing left after the label: keep the label
        assert_eq!(titles("Chapter 1  00:05:00\nChapter 2  00:09:00"), ["Chapter 1", "Chapter 2"]);
        assert_eq!(titles("Chapter 1\t00:05:00\nChapter 2\t00:09:00"), ["Chapter 1", "Chapter 2"]);
        // time first, number second
        assert_eq!(titles("00:00:00\t1\tTarget\n00:05:37\t2\tNight"), ["Target", "Night"]);
        // multiple spaces as columns
        assert_eq!(titles("1  Target        00:00:00.000\n2  Night's Rest  00:05:37.086"), ["Target", "Night's Rest"]);
    }

    #[test]
    fn real_numbers_in_titles_stay() {
        assert_eq!(titles("00:05:00 12 Monkeys\n00:10:00 2001: A Space Odyssey\n00:20:00 Apollo 13 Launch\n00:30:00 300"), ["12 Monkeys", "2001: A Space Odyssey", "Apollo 13 Launch", "300"]);
        assert_eq!(titles("12 Monkeys 00:05:00\n2001: A Space Odyssey 00:10:00"), ["12 Monkeys", "2001: A Space Odyssey"]);
        // a single numbered-looking line is not enough evidence
        assert_eq!(titles("7 Samurai 00:05:00"), ["7 Samurai"]);
        // numbers that do not count 1, 2, 3 stay
        assert_eq!(titles("12 Monkeys 00:05:00\n13 Assassins 00:10:00\n21 Grams 00:20:00"), ["12 Monkeys", "13 Assassins", "21 Grams"]);
        // numbered column in front keeps the real number
        assert_eq!(titles("1\t12 Monkeys\t00:05:00\n2\t2001: A Space Odyssey\t00:10:00"), ["12 Monkeys", "2001: A Space Odyssey"]);
        assert_eq!(titles("1 12 Monkeys 00:05:00\n2 2001: A Space Odyssey 00:10:00"), ["12 Monkeys", "2001: A Space Odyssey"]);
    }

    #[test]
    fn csv_pipes_headers_and_end_columns() {
        let p = parse_pasted("Number,Title,Start\n1,\"Hello, world\",00:00:00.000\n2,\"Say \"\"hi\"\"\",00:05:37.086\n3,Target,00:11:33.693");
        assert_eq!(p.chapters.iter().map(|f| f.title.as_str()).collect::<Vec<_>>(), ["Hello, world", "Say \"hi\"", "Target"]);
        assert_eq!(p.skipped, vec![(1, "Number,Title,Start".to_string())]);
        let p = parse_pasted("#  Title  Time\n1\tTarget\t00:00:00\n2\tNight\t00:05:37");
        assert_eq!(p.chapters.len(), 2);
        assert_eq!(p.skipped.len(), 1);
        let p = parse_pasted("Chapter,Name,Start\n1,Target,00:00:00");
        assert_eq!(p.skipped.len(), 1);
        assert_eq!(p.chapters[0].title, "Target");
        let p = parse_pasted("Number Start End Title\n1 | Target | 00:00:00.000 | 00:05:37.086\n2 | Night's Rest | 00:05:37.086 | 00:11:33.693");
        assert_eq!(p.skipped, vec![(1, "Number Start End Title".to_string())]);
        assert_eq!(p.chapters.iter().map(|f| (f.ms, f.title.as_str())).collect::<Vec<_>>(), [(0, "Target"), (337_086, "Night's Rest")]);
        assert_eq!(titles("1;Target;00:00:00.000\n2;Night's Rest;00:05:37.086"), ["Target", "Night's Rest"]);
        // start and end on one line
        assert_eq!(titles("00:05:37 - 00:11:33 Hijackers\nIntro 00:00:00 - 00:05:37\n00:11:33 – 00:18:31 Stay"), ["Hijackers", "Intro", "Stay"]);
        let p = parse_pasted("00:05:37 - 00:11:33 Hijackers");
        assert_eq!(p.chapters[0].ms, 337_000);
        // start + duration columns
        assert_eq!(titles("Target\t00:00:00\t00:05:37\nNight\t00:05:37\t00:06:00"), ["Target", "Night"]);
    }

    #[test]
    fn ogm_and_matroska_xml() {
        let p = parse_pasted("CHAPTER01=00:00:00.000\r\nCHAPTER01NAME=Intro\r\nCHAPTER02=00:05:37.086\r\nCHAPTER02NAME=Night's Rest\r\n");
        assert_eq!(p.kind, ListKind::Ogm);
        assert_eq!(p.chapters.iter().map(|f| (f.ms, f.title.as_str())).collect::<Vec<_>>(), [(0, "Intro"), (337_086, "Night's Rest")]);
        let xml = "<?xml version=\"1.0\"?>\n<!-- <!DOCTYPE Chapters SYSTEM \"matroskachapters.dtd\"> -->\n<Chapters>\n  <EditionEntry>\n    <ChapterAtom>\n      <ChapterTimeStart>00:00:00.000000000</ChapterTimeStart>\n      <ChapterDisplay>\n        <ChapterString>Intro &amp; more</ChapterString>\n        <ChapterLanguage>eng</ChapterLanguage>\n      </ChapterDisplay>\n    </ChapterAtom>\n    <ChapterAtom>\n      <ChapterTimeStart>00:05:37.086600000</ChapterTimeStart>\n      <ChapterDisplay>\n        <ChapterString>Night's Rest</ChapterString>\n      </ChapterDisplay>\n      <ChapterAtom>\n        <ChapterTimeStart>00:06:00.000000000</ChapterTimeStart>\n        <ChapterDisplay><ChapterString>Nested</ChapterString></ChapterDisplay>\n      </ChapterAtom>\n    </ChapterAtom>\n  </EditionEntry>\n</Chapters>\n";
        let p = parse_pasted(xml);
        assert_eq!(p.kind, ListKind::MatroskaXml);
        assert_eq!(p.chapters.iter().map(|f| (f.ms, f.title.as_str())).collect::<Vec<_>>(), [(0, "Intro & more"), (337_087, "Night's Rest"), (360_000, "Nested")]);
        for lenient in [true, false] {
            let r = read_chapter_text(xml, ChapterTextFormat::Auto, lenient);
            assert_eq!(r.kind, ListKind::MatroskaXml);
            assert_eq!(r.chapters.len(), 3);
        }
    }

    #[test]
    fn more_time_styles() {
        let ms = |s: &str| parse_pasted(s).chapters.first().map(|f| (f.ms, f.title.clone()));
        assert_eq!(ms("00:05:37,086 Hijackers"), Some((337_086, "Hijackers".into())));
        assert_eq!(ms("00:05:37,0866 Hijackers"), Some((337_087, "Hijackers".into())));
        assert_eq!(ms("00:05:37.0866 Hijackers"), Some((337_087, "Hijackers".into())));
        assert_eq!(ms("1h02m03s Later"), Some((3_723_000, "Later".into())));
        assert_eq!(ms("1h 2m 3s Later"), Some((3_723_000, "Later".into())));
        assert_eq!(ms("Later - 2m3s"), Some((123_000, "Later".into())));
        assert_eq!(ms("(5:37) Mid"), Some((337_000, "Mid".into())));
        assert_eq!(ms("[00:05:37] Br"), Some((337_000, "Br".into())));
        assert_eq!(ms("0:00 Intro"), Some((0, "Intro".into())));
        assert_eq!(ms("The movie (2010) notes"), None);
        assert_eq!(ms("5 men walk in"), None);
        assert_eq!(ms("Part 2 of 3"), None);
    }

    #[test]
    fn ffmetadata_still_detected_and_simple_choice_reads_lists() {
        let meta = ";FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=5000\ntitle=Intro\n";
        let r = read_chapter_text(meta, ChapterTextFormat::Auto, false);
        assert!(r.ffmetadata);
        assert_eq!(r.chapters[0].title, "Intro");
        let r = read_chapter_text(NUMBERED_TAB_LIST, ChapterTextFormat::Simple, false);
        assert!(!r.ffmetadata);
        assert_eq!(r.chapters.len(), 25);
        assert_eq!(r.chapters[0].title, "Target");
        // the old strict behaviour: a line without a leading time is now just skipped
        let r = read_chapter_text("00:00:00 a\nnope b\n", ChapterTextFormat::Auto, false);
        assert!(r.error.is_none());
        assert_eq!(r.chapters.len(), 1);
        assert_eq!(r.skipped.len(), 1);
    }
}

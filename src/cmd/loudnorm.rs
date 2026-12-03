//! Two-pass EBU R128 loudness normalisation (`loudnorm`).

use crate::util::fmt_num;

/// Integrated loudness target range accepted by FFmpeg `loudnorm`.
pub const LUFS_MIN: f64 = -70.0;
pub const LUFS_MAX: f64 = -5.0;
/// True-peak range accepted by FFmpeg `loudnorm`.
pub const TP_MIN: f64 = -9.0;
pub const TP_MAX: f64 = 0.0;
/// Loudness-range range accepted by FFmpeg `loudnorm`.
pub const LRA_MIN: f64 = 1.0;
pub const LRA_MAX: f64 = 50.0;

/// Replaced in the encode command after the measure pass.
pub const LOUDNORM_APPLY_TOKEN: &str = "LOUDNORM_APPLY";

/// Quick-pick targets shown next to the loudness checkbox.
pub const LUFS_QUICK_PICKS: &[(f64, &str)] = &[
    (-14.0, "-14 LUFS (streaming)"),
    (-16.0, "-16 LUFS (podcasts)"),
    (-23.0, "-23 LUFS (EBU R128)"),
    (-24.0, "-24 LUFS (ATSC)"),
];

/// Per-preset loudness settings. Off by default so existing encodes stay unchanged.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct LoudnessNorm {
    pub enabled: bool,
    /// Integrated loudness target (LUFS). Default -14 when the user turns this on.
    pub target_lufs: f64,
    /// True-peak ceiling (dBTP).
    pub true_peak: f64,
    /// Allowed loudness range (LU).
    pub lra: f64,
}

impl Default for LoudnessNorm {
    fn default() -> Self {
        LoudnessNorm { enabled: false, target_lufs: -14.0, true_peak: -1.0, lra: 7.0 }
    }
}

impl LoudnessNorm {
    pub fn is_on(&self) -> bool {
        self.enabled
    }

    /// Targets clamped to FFmpeg's limits.
    pub fn clamped(&self) -> (f64, f64, f64) {
        (
            self.target_lufs.clamp(LUFS_MIN, LUFS_MAX),
            self.lra.clamp(LRA_MIN, LRA_MAX),
            self.true_peak.clamp(TP_MIN, TP_MAX),
        )
    }

    /// Non-fatal notes when a value was outside FFmpeg's range and will be clamped.
    pub fn warnings(&self) -> Vec<String> {
        if !self.enabled {
            return vec![];
        }
        let mut w = Vec::new();
        if self.target_lufs < LUFS_MIN || self.target_lufs > LUFS_MAX {
            w.push(format!(
                "Loudness target {} LUFS is outside FFmpeg's range ({:.0}..{:.0}); using {} LUFS.",
                fmt_num(self.target_lufs),
                LUFS_MIN,
                LUFS_MAX,
                fmt_num(self.target_lufs.clamp(LUFS_MIN, LUFS_MAX))
            ));
        }
        if self.true_peak < TP_MIN || self.true_peak > TP_MAX {
            w.push(format!(
                "True peak {} dBTP is outside FFmpeg's range ({:.0}..{:.0}); using {} dBTP.",
                fmt_num(self.true_peak),
                TP_MIN,
                TP_MAX,
                fmt_num(self.true_peak.clamp(TP_MIN, TP_MAX))
            ));
        }
        if self.lra < LRA_MIN || self.lra > LRA_MAX {
            w.push(format!(
                "Loudness range {} LU is outside FFmpeg's range ({:.0}..{:.0}); using {}.",
                fmt_num(self.lra),
                LRA_MIN,
                LRA_MAX,
                fmt_num(self.lra.clamp(LRA_MIN, LRA_MAX))
            ));
        }
        w
    }

    /// First-pass filter: `loudnorm=…:print_format=json`.
    pub fn measure_filter(&self) -> String {
        let (i, lra, tp) = self.clamped();
        format!("loudnorm=I={}:LRA={}:TP={}:print_format=json", fmt_num(i), fmt_num(lra), fmt_num(tp))
    }

    /// Second-pass loudnorm filter after measurements (`aresample` is appended later in the chain).
    pub fn apply_filter(&self, m: &LoudnormMeasured) -> String {
        let (i, lra, tp) = self.clamped();
        format!(
            "loudnorm=I={}:LRA={}:TP={}:measured_I={}:measured_LRA={}:measured_TP={}:measured_thresh={}:offset={}:linear=true",
            fmt_num(i),
            fmt_num(lra),
            fmt_num(tp),
            fmt_num(m.measured_i),
            fmt_num(m.measured_lra),
            fmt_num(m.measured_tp),
            fmt_num(m.measured_thresh),
            fmt_num(m.offset),
        )
    }

    /// What the preview shows in place of the token (measured values filled in at run time).
    pub fn apply_filter_preview(&self) -> String {
        let (i, lra, tp) = self.clamped();
        format!(
            "loudnorm=I={}:LRA={}:TP={}:measured_I=<measured>:measured_LRA=<measured>:measured_TP=<measured>:measured_thresh=<measured>:offset=<measured>:linear=true",
            fmt_num(i),
            fmt_num(lra),
            fmt_num(tp),
        )
    }
}

/// Values parsed from one `loudnorm` `print_format=json` report.
#[derive(Debug, Clone, PartialEq)]
pub struct LoudnormMeasured {
    pub measured_i: f64,
    pub measured_lra: f64,
    pub measured_tp: f64,
    pub measured_thresh: f64,
    pub offset: f64,
}

/// Measure-pass arguments plus the sample rate used when substituting the apply filter.
#[derive(Debug, Clone, PartialEq)]
pub struct LoudnormMeasure {
    pub args: Vec<String>,
    pub sample_rate: u32,
    /// Apply-filter template used only to format substitutions (I/LRA/TP).
    pub target_i: f64,
    pub target_lra: f64,
    pub target_tp: f64,
}

impl LoudnormMeasure {
    pub fn apply_filter(&self, m: &LoudnormMeasured) -> String {
        // Build from stored targets so substitution does not need the original AudioEncode.
        format!(
            "loudnorm=I={}:LRA={}:TP={}:measured_I={}:measured_LRA={}:measured_TP={}:measured_thresh={}:offset={}:linear=true",
            fmt_num(self.target_i),
            fmt_num(self.target_lra),
            fmt_num(self.target_tp),
            fmt_num(m.measured_i),
            fmt_num(m.measured_lra),
            fmt_num(m.measured_tp),
            fmt_num(m.measured_thresh),
            fmt_num(m.offset),
        )
    }
}

pub fn sample_rate_or_default(rate: Option<u32>) -> u32 {
    rate.filter(|r| *r > 0).unwrap_or(48_000)
}

/// Turn the encode argv into a measure pass: same inputs and trims, loudnorm JSON, null output.
pub fn measure_args_from_encode(encode_args: &[String], measure_filter: &str) -> Vec<String> {
    let mut a: Vec<String> = encode_args.iter().map(|s| s.replace(LOUDNORM_APPLY_TOKEN, measure_filter)).collect();
    let has_complex = a.iter().any(|s| s == "-filter_complex" || s == "-lavfi");
    if !a.is_empty() {
        a.pop();
    }
    if !has_complex {
        a.push("-vn".into());
        a.push("-sn".into());
        a.push("-dn".into());
    }
    a.push("-f".into());
    a.push("null".into());
    a.push("-".into());
    a
}

/// Substitute measured values into encode (or CPU-fallback) arguments.
pub fn apply_measurements(args: &mut Vec<String>, plan: &LoudnormMeasure, measured: &[LoudnormMeasured]) -> Result<(), String> {
    if measured.is_empty() {
        return Err("Loudness measure pass did not report any results.".into());
    }
    let token_count: usize = args.iter().map(|s| s.matches(LOUDNORM_APPLY_TOKEN).count()).sum();
    if token_count == 0 {
        return Err("Internal error: loudness filter placeholder is missing from the encode command.".into());
    }
    if token_count == 1 && measured.len() > 1 {
        return expand_shared_audio_filter(args, plan, measured);
    }
    if measured.len() != token_count && measured.len() != 1 {
        return Err(format!(
            "Loudness measure reported {} result(s), but the encode has {token_count} audio filter(s).",
            measured.len()
        ));
    }
    let mut i = 0usize;
    for s in args.iter_mut() {
        while s.contains(LOUDNORM_APPLY_TOKEN) {
            let m = if measured.len() == 1 { &measured[0] } else { &measured[i] };
            *s = s.replacen(LOUDNORM_APPLY_TOKEN, &plan.apply_filter(m), 1);
            i += 1;
        }
    }
    Ok(())
}

fn expand_shared_audio_filter(args: &mut Vec<String>, plan: &LoudnormMeasure, measured: &[LoudnormMeasured]) -> Result<(), String> {
    let mut found = None;
    for (i, s) in args.iter().enumerate() {
        if s == "-filter:a" || s == "-af" {
            found = Some(i);
            break;
        }
    }
    let i = found.ok_or_else(|| "Loudness measure produced several results, but the encode has no shared -filter:a to split.".to_string())?;
    if i + 1 >= args.len() {
        return Err("Internal error: -filter:a is missing its filter string.".into());
    }
    let template = args[i + 1].clone();
    let mut insert = Vec::with_capacity(measured.len() * 2);
    for (n, m) in measured.iter().enumerate() {
        insert.push(format!("-filter:a:{n}"));
        insert.push(template.replace(LOUDNORM_APPLY_TOKEN, &plan.apply_filter(m)));
    }
    args.splice(i..i + 2, insert);
    Ok(())
}

/// Parse every `loudnorm` JSON object in FFmpeg stderr (one per measured stream).
pub fn parse_loudnorm_reports(text: &str) -> Result<Vec<LoudnormMeasured>, String> {
    let mut out = Vec::new();
    let mut start = None;
    let mut depth = 0i32;
    for (i, c) in text.char_indices() {
        match c {
            '{' => {
                if depth == 0 {
                    start = Some(i);
                }
                depth += 1;
            }
            '}' => {
                if depth > 0 {
                    depth -= 1;
                    if depth == 0 {
                        if let Some(s) = start {
                            let end = i + c.len_utf8();
                            let block = &text[s..end];
                            if block.contains("input_i") {
                                out.push(parse_one_report(block)?);
                            }
                        }
                        start = None;
                    }
                }
            }
            _ => {}
        }
    }
    if out.is_empty() {
        Err("Could not read loudness measurements from FFmpeg (no loudnorm JSON).".into())
    } else {
        Ok(out)
    }
}

fn parse_one_report(block: &str) -> Result<LoudnormMeasured, String> {
    let v: serde_json::Value = serde_json::from_str(block).map_err(|e| format!("Could not parse loudnorm JSON: {e}"))?;
    let num = |key: &str, required: bool| -> Result<Option<f64>, String> {
        match v.get(key) {
            None if required => Err(format!("loudnorm JSON is missing {key}.")),
            None => Ok(None),
            Some(x) => json_f64(x, key).map(Some),
        }
    };
    Ok(LoudnormMeasured {
        measured_i: num("input_i", true)?.unwrap(),
        measured_lra: num("input_lra", true)?.unwrap(),
        measured_tp: num("input_tp", true)?.unwrap(),
        measured_thresh: num("input_thresh", true)?.unwrap(),
        offset: num("target_offset", false)?.unwrap_or(0.0),
    })
}

fn json_f64(v: &serde_json::Value, key: &str) -> Result<f64, String> {
    let n = match v {
        serde_json::Value::Number(n) => n.as_f64(),
        serde_json::Value::String(s) => {
            let t = s.trim();
            if t.eq_ignore_ascii_case("-inf") || t.eq_ignore_ascii_case("inf") || t.eq_ignore_ascii_case("nan") {
                return Err(format!("Loudness measure returned {t} for {key}; the audio may be silent."));
            }
            t.parse().ok()
        }
        _ => None,
    };
    n.ok_or_else(|| format!("loudnorm JSON has a bad {key} value."))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
[Parsed_loudnorm_0 @ 0x1] 
{
	"input_i" : "-27.16",
	"input_tp" : "-4.99",
	"input_lra" : "18.30",
	"input_thresh" : "-37.29",
	"output_i" : "-13.99",
	"output_tp" : "-1.00",
	"output_lra" : "8.20",
	"output_thresh" : "-24.11",
	"normalization_type" : "dynamic",
	"target_offset" : "0.01"
}
"#;

    const TWO: &str = r#"
{
	"input_i" : "-20.00",
	"input_tp" : "-3.00",
	"input_lra" : "10.00",
	"input_thresh" : "-30.00",
	"target_offset" : "0.50"
}
[Parsed_loudnorm_1 @ 0x2]
{
	"input_i" : "-18.00",
	"input_tp" : "-2.50",
	"input_lra" : "7.00",
	"input_thresh" : "-28.00",
	"target_offset" : "0.25"
}
"#;

    #[test]
    fn parse_one_json_block() {
        let v = parse_loudnorm_reports(SAMPLE).unwrap();
        assert_eq!(v.len(), 1);
        assert!((v[0].measured_i - -27.16).abs() < 1e-9);
        assert!((v[0].measured_tp - -4.99).abs() < 1e-9);
        assert!((v[0].measured_lra - 18.30).abs() < 1e-9);
        assert!((v[0].measured_thresh - -37.29).abs() < 1e-9);
        assert!((v[0].offset - 0.01).abs() < 1e-9);
    }

    #[test]
    fn parse_two_json_blocks() {
        let v = parse_loudnorm_reports(TWO).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].measured_i, -20.0);
        assert_eq!(v[1].measured_i, -18.0);
    }

    #[test]
    fn parse_missing_is_err() {
        assert!(parse_loudnorm_reports("no json here").is_err());
    }

    #[test]
    fn measure_and_apply_filters() {
        let l = LoudnessNorm { enabled: true, target_lufs: -14.0, true_peak: -1.0, lra: 7.0 };
        assert_eq!(l.measure_filter(), "loudnorm=I=-14:LRA=7:TP=-1:print_format=json");
        let m = LoudnormMeasured { measured_i: -27.16, measured_lra: 18.3, measured_tp: -4.99, measured_thresh: -37.29, offset: 0.01 };
        assert_eq!(
            l.apply_filter(&m),
            "loudnorm=I=-14:LRA=7:TP=-1:measured_I=-27.16:measured_LRA=18.3:measured_TP=-4.99:measured_thresh=-37.29:offset=0.01:linear=true"
        );
        assert_eq!(
            l.apply_filter_preview(),
            "loudnorm=I=-14:LRA=7:TP=-1:measured_I=<measured>:measured_LRA=<measured>:measured_TP=<measured>:measured_thresh=<measured>:offset=<measured>:linear=true"
        );
    }

    #[test]
    fn clamp_lufs() {
        let l = LoudnessNorm { enabled: true, target_lufs: -3.0, ..Default::default() };
        let w = l.warnings();
        assert!(w.iter().any(|s| s.contains("-5")), "{w:?}");
        assert_eq!(l.clamped().0, -5.0);
        let quiet = LoudnessNorm { enabled: true, target_lufs: -80.0, ..Default::default() };
        assert_eq!(quiet.clamped().0, -70.0);
    }

    #[test]
    fn measure_args_drop_output_and_video() {
        let enc = vec![
            "-y".into(),
            "-i".into(),
            "in.mkv".into(),
            "-filter:a".into(),
            format!("acompressor=x,{LOUDNORM_APPLY_TOKEN}"),
            "-c:v".into(),
            "libx264".into(),
            "out.mp4".into(),
        ];
        let a = measure_args_from_encode(&enc, "loudnorm=I=-14:LRA=7:TP=-1:print_format=json");
        assert!(!a.iter().any(|s| s.contains("out.mp4")), "{a:?}");
        assert!(a.ends_with(&["-f".into(), "null".into(), "-".into()]));
        assert!(a.contains(&"-vn".into()));
        assert!(a.iter().any(|s| s.contains("print_format=json")));
        assert!(!a.iter().any(|s| s.contains(LOUDNORM_APPLY_TOKEN)));
    }

    #[test]
    fn substitute_single_and_expand_multi() {
        let plan = LoudnormMeasure {
            args: vec![],
            sample_rate: 48000,
            target_i: -14.0,
            target_lra: 7.0,
            target_tp: -1.0,
        };
        let m = LoudnormMeasured { measured_i: -20.0, measured_lra: 8.0, measured_tp: -3.0, measured_thresh: -30.0, offset: 0.0 };
        let mut args = vec!["-filter:a".into(), format!("vol,{LOUDNORM_APPLY_TOKEN}"), "out.mp4".into()];
        apply_measurements(&mut args, &plan, &[m.clone()]).unwrap();
        assert_eq!(args[0], "-filter:a");
        assert!(args[1].contains("measured_I=-20") && args[1].contains("linear=true"), "{}", args[1]);
        assert!(!args[1].contains("aresample="), "{}", args[1]);
        assert!(!args[1].contains(LOUDNORM_APPLY_TOKEN));

        let m2 = LoudnormMeasured { measured_i: -18.0, ..m.clone() };
        let mut args = vec!["-filter:a".into(), format!("vol,{LOUDNORM_APPLY_TOKEN}"), "out.mp4".into()];
        apply_measurements(&mut args, &plan, &[m, m2]).unwrap();
        assert_eq!(args[0], "-filter:a:0");
        assert_eq!(args[2], "-filter:a:1");
        assert!(args[1].contains("measured_I=-20"));
        assert!(args[3].contains("measured_I=-18"));
        assert_eq!(args[4], "out.mp4");
    }
}

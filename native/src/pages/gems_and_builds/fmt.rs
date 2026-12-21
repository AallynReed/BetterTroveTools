//! The web view's number formatting, en-US: `toLocaleString`, `toFixed`, `String(n)` and
//! `Math.round`, checked against Node in the tests.

/// The shortest round-trip digits of `v` and where the point goes: `v = 0.DIGITS * 10^point`.
fn shortest(v: f64) -> (Vec<u8>, i32) {
    let s = format!("{:e}", v.abs());
    let (mantissa, exp) = s.split_once('e').unwrap_or((&s, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let digits: Vec<u8> = mantissa.bytes().filter(u8::is_ascii_digit).map(|b| b - b'0').collect();
    if digits.iter().all(|d| *d == 0) {
        return (vec![0], 1);
    }
    (digits, exp + 1)
}

/// The exact binary value's decimal digits, enough for `toFixed`'s rounding decision.
fn exact(v: f64) -> (Vec<u8>, i32) {
    let s = format!("{:.80}", v.abs());
    let (int, frac) = s.split_once('.').unwrap_or((&s, ""));
    let int = int.trim_start_matches('0');
    let digits: Vec<u8> = int.bytes().chain(frac.bytes()).map(|b| b - b'0').collect();
    (digits, int.len() as i32)
}

/// Rounds `0.DIGITS * 10^point` half away from zero to `frac` decimals: `(integer, fraction)`.
fn round(digits: &[u8], point: i32, frac: usize) -> (Vec<u8>, Vec<u8>) {
    let at = |i: i32| -> u8 { if i < 0 || i as usize >= digits.len() { 0 } else { digits[i as usize] } };
    let int_len = point.max(0);
    let keep = int_len + frac as i32;
    let mut out: Vec<u8> = (0..keep).map(|i| at(i + point - int_len)).collect();
    if at(keep + point - int_len) >= 5 {
        let mut i = out.len();
        loop {
            if i == 0 {
                out.insert(0, 1);
                break;
            }
            i -= 1;
            if out[i] == 9 {
                out[i] = 0;
            } else {
                out[i] += 1;
                break;
            }
        }
    }
    let split = out.len() - frac;
    let mut int: Vec<u8> = out[..split].to_vec();
    while int.len() > 1 && int[0] == 0 {
        int.remove(0);
    }
    if int.is_empty() {
        int.push(0);
    }
    (int, out[split..].to_vec())
}

fn join(negative: bool, int: &[u8], frac: &[u8], grouping: bool) -> String {
    let mut s = String::new();
    if negative {
        s.push('-');
    }
    for (i, d) in int.iter().enumerate() {
        if grouping && i > 0 && (int.len() - i) % 3 == 0 {
            s.push(',');
        }
        s.push((b'0' + d) as char);
    }
    if !frac.is_empty() {
        s.push('.');
        s.extend(frac.iter().map(|d| (b'0' + d) as char));
    }
    s
}

/// `v.toLocaleString('en-US', {minimumFractionDigits, maximumFractionDigits, useGrouping})`.
pub fn locale(v: f64, min_frac: usize, max_frac: usize, grouping: bool) -> String {
    let v = if v.is_finite() { v } else { 0.0 };
    let (digits, point) = shortest(v);
    let (int, mut frac) = round(&digits, point, max_frac);
    while frac.len() > min_frac && frac.last() == Some(&0) {
        frac.pop();
    }
    join(v.is_sign_negative(), &int, &frac, grouping)
}

/// `fmtNum`: grouped, at most 3 decimals, or 8 with high precision.
pub fn num(v: f64, hp: bool) -> String {
    locale(v, 0, if hp { 8 } else { 3 }, true)
}

/// `fmtInt`: a rounded whole number, or `fmtNum` with high precision.
pub fn int(v: f64, hp: bool) -> String {
    if hp {
        num(v, true)
    } else {
        locale(js_round(v), 0, 0, true)
    }
}

/// `fmtDec`: exactly `digits` decimals without grouping, or up to 8 with high precision.
pub fn dec(v: f64, digits: usize, hp: bool) -> String {
    if hp {
        locale(v, 0, 8, false)
    } else {
        locale(v, digits, digits, false)
    }
}

/// `v.toFixed(digits)`.
pub fn fixed(v: f64, digits: usize) -> String {
    let (d, point) = exact(v);
    let (int, frac) = round(&d, point, digits);
    join(v < 0.0, &int, &frac, false)
}

/// `Math.round(v)`.
pub fn js_round(v: f64) -> f64 {
    let f = v.floor();
    let r = if v - f >= 0.5 { f + 1.0 } else { f };
    if r == 0.0 && v.is_sign_negative() {
        -0.0
    } else {
        r
    }
}

/// `String(v)`.
pub fn js(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    let (digits, n) = shortest(v);
    let k = digits.len() as i32;
    let ds: String = digits.iter().map(|d| (b'0' + d) as char).collect();
    let sign = if v < 0.0 { "-" } else { "" };
    let body = if k <= n && n <= 21 {
        format!("{ds}{}", "0".repeat((n - k) as usize))
    } else if 0 < n && n <= 21 {
        format!("{}.{}", &ds[..n as usize], &ds[n as usize..])
    } else if -6 < n && n <= 0 {
        format!("0.{}{ds}", "0".repeat((-n) as usize))
    } else {
        let e = n - 1;
        let mant = if k > 1 { format!("{}.{}", &ds[..1], &ds[1..]) } else { ds.clone() };
        format!("{mant}e{}{}", if e < 0 { "-" } else { "+" }, e.abs())
    };
    format!("{sign}{body}")
}

/// A number as `JSON.stringify` writes it: whole numbers without a fraction.
pub fn json(v: f64) -> serde_json::Value {
    if v.fract() == 0.0 && v.abs() < 9e15 {
        serde_json::json!(v as i64)
    } else {
        serde_json::json!(v)
    }
}

/// `Number(s)` for an input's text: blank is 0, junk is NaN.
pub fn number(s: &str) -> f64 {
    let s = s.trim();
    if s.is_empty() {
        0.0
    } else {
        s.parse().unwrap_or(f64::NAN)
    }
}

/// `(Math.round(v * 100) / 100).toLocaleString()`, the simulator's stat readout.
pub fn stat(v: f64) -> String {
    locale(js_round(v * 100.0) / 100.0, 0, 3, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn gems_fmt_matches_node() {
        let cases: Vec<Value> = serde_json::from_str(include_str!("testdata/fmt.json")).unwrap();
        assert!(cases.len() > 100);
        for c in &cases {
            let v = c["v"].as_f64().unwrap();
            let s = |k: &str| c[k].as_str().unwrap().to_string();
            assert_eq!(num(v, false), s("num3"), "num3 {v}");
            assert_eq!(num(v, true), s("num8"), "num8 {v}");
            assert_eq!(int(v, false), s("int"), "int {v}");
            assert_eq!(dec(v, 1, false), s("dec1"), "dec1 {v}");
            assert_eq!(dec(v, 2, false), s("dec2"), "dec2 {v}");
            assert_eq!(dec(v, 3, false), s("dec3"), "dec3 {v}");
            assert_eq!(dec(v, 1, true), s("dec8"), "dec8 {v}");
            assert_eq!(fixed(v, 0), s("fix0"), "fix0 {v}");
            assert_eq!(fixed(v, 1), s("fix1"), "fix1 {v}");
            assert_eq!(fixed(v, 2), s("fix2"), "fix2 {v}");
            assert_eq!(js(v), s("str"), "str {v}");
            assert_eq!(stat(v), s("stat"), "stat {v}");
            assert_eq!(js_round(v), c["round"].as_f64().unwrap(), "round {v}");
        }
    }
}

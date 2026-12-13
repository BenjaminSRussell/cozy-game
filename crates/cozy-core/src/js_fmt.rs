//! JS-compatible number formatting for ids built with template strings (`${x}`).
/// Mirrors `String(n)` for ordinary magnitudes: integers have no decimal point, `-0` prints `0`.
pub fn num(n: f64) -> String {
    if n.is_nan() {
        return "NaN".into();
    }
    if n.is_infinite() {
        return if n > 0.0 {
            "Infinity".into()
        } else {
            "-Infinity".into()
        };
    }
    if n == 0.0 {
        return "0".into();
    }
    format!("{n}")
}

/// `n.toString(36).substr(2, 9)` for `n` in `[0, 1)` (V8's DoubleToRadixCString fraction algorithm).
pub fn random_base36_suffix(value: f64) -> String {
    const CHARS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let radix = 36.0_f64;
    if !(0.0..1.0).contains(&value) {
        return String::new();
    }
    let next_up = |v: f64| -> f64 {
        if v == 0.0 {
            f64::from_bits(1)
        } else {
            f64::from_bits(v.to_bits() + 1)
        }
    };
    let mut fraction = value;
    let mut delta = 0.5 * (next_up(value) - value);
    delta = delta.max(f64::from_bits(1));
    let mut digits: Vec<u8> = Vec::new();
    let mut integer = 0.0_f64;
    if fraction >= delta {
        loop {
            fraction *= radix;
            delta *= radix;
            let digit = fraction as usize;
            digits.push(CHARS[digit]);
            fraction -= digit as f64;
            if (fraction > 0.5 || (fraction == 0.5 && (digit & 1) == 1)) && fraction + delta > 1.0 {
                // round up, propagating the carry
                loop {
                    match digits.pop() {
                        None => {
                            integer += 1.0;
                            break;
                        }
                        Some(c) => {
                            let d = if c > b'9' {
                                usize::from(c - b'a') + 10
                            } else {
                                usize::from(c - b'0')
                            };
                            if d + 1 < 36 {
                                digits.push(CHARS[d + 1]);
                                break;
                            }
                        }
                    }
                }
                break;
            }
            if fraction < delta {
                break;
            }
        }
    }
    let int_str = if integer == 0.0 {
        "0".to_string()
    } else {
        "1".to_string()
    };
    let mut full = int_str;
    if !digits.is_empty() {
        full.push('.');
        full.push_str(std::str::from_utf8(&digits).unwrap());
    }
    full.chars().skip(2).take(9).collect()
}

/// JS `Math.round`: ties round toward +infinity (so -0.5 -> -0, 2.5 -> 3).
pub fn round(x: f64) -> f64 {
    if !x.is_finite() {
        return x;
    }
    let f = x.floor();
    if x - f >= 0.5 { f + 1.0 } else { f }
}

#[cfg(test)]
mod tests {
    #[test]
    fn base36_suffix() {
        assert_eq!(super::random_base36_suffix(0.5), "i");
        assert_eq!(super::random_base36_suffix(0.0), "");
        assert_eq!(super::random_base36_suffix(0.123456789).len(), 9);
    }

    #[test]
    fn round_matches_js() {
        assert_eq!(super::round(2.5), 3.0);
        assert_eq!(super::round(-2.5), -2.0);
        assert_eq!(super::round(0.49999999999999994), 0.0);
        assert_eq!(super::round(1.4), 1.0);
    }

    #[test]
    fn formats_like_js() {
        assert_eq!(super::num(4.0), "4");
        assert_eq!(super::num(-0.0), "0");
        assert_eq!(super::num(1.5), "1.5");
        assert_eq!(super::num(-3.0), "-3");
    }
}

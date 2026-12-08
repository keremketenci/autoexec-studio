//! Crosshair share codes, as the game's "Share / Import" crosshair buttons use them.
//!
//! - CS2 codes: `CS` + 44 characters, 32 bytes (`cs2-v1`).
//! - Older codes: `CSGO-xxxxx-xxxxx-xxxxx-xxxxx-xxxxx`, 18 bytes (v3 / v4 can be imported; v1
//!   used convars that CS2 no longer has).
//!
//! The text is a big number in base 57, least significant character first. Byte 0 is a checksum
//! (sum of the other bytes mod 256), byte 1 the version. Layout and convar mapping follow
//! akiver/csgo-sharecode (MIT); its test vectors are the tests below.

const DICTIONARY: &[u8; 57] = b"ABCDEFGHJKLMNOPQRSTUVWXYZabcdefhijkmnopqrstuvwxyz23456789";
const CS2_BYTES: usize = 32;
const CS2_CHARS: usize = 44;
const LEGACY_BYTES: usize = 18;
const LEGACY_CHARS: usize = 25;

fn chars_to_bytes(chars: &str, len: usize) -> Option<Vec<u8>> {
    let mut big = vec![0u8; len];
    for c in chars.bytes().rev() {
        let digit = DICTIONARY.iter().position(|&d| d == c)? as u32;
        // big = big * 57 + digit, big-endian
        let mut carry = digit;
        for b in big.iter_mut().rev() {
            let v = *b as u32 * 57 + carry;
            *b = (v & 0xff) as u8;
            carry = v >> 8;
        }
        if carry != 0 {
            return None;
        }
    }
    Some(big)
}

fn bytes_to_chars(bytes: &[u8], count: usize) -> String {
    let mut big = bytes.to_vec();
    let mut out = String::with_capacity(count);
    for _ in 0..count {
        // big /= 57, remainder is the next character
        let mut rem = 0u32;
        for b in big.iter_mut() {
            let v = (rem << 8) | *b as u32;
            *b = (v / 57) as u8;
            rem = v % 57;
        }
        out.push(DICTIONARY[rem as usize] as char);
    }
    out
}

fn checksum(bytes: &[u8]) -> u8 {
    bytes[1..].iter().fold(0u8, |a, b| a.wrapping_add(*b))
}

/// Number as the game writes it: no trailing zeros.
fn num(v: f64) -> String {
    let s = format!("{:.4}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

fn bit(b: bool) -> String {
    if b { "1".into() } else { "0".into() }
}

/// Convars of a share code. Older codes do not carry every value; those are left out.
pub fn decode(code: &str) -> Result<Vec<(String, String)>, String> {
    let code = code.trim();
    let invalid = || "Not a valid crosshair share code.".to_owned();
    let pairs = |list: Vec<(&str, String)>| {
        list.into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect::<Vec<_>>()
    };
    if let Some(body) = code.strip_prefix("CSGO") {
        let chars: String = body.chars().filter(|c| *c != '-').collect();
        if chars.len() != LEGACY_CHARS {
            return Err(invalid());
        }
        let b = chars_to_bytes(&chars, LEGACY_BYTES).ok_or_else(invalid)?;
        if b[0] != checksum(&b) {
            return Err(invalid());
        }
        let version = b[1];
        if version != 3 && version != 4 {
            return Err(format!(
                "This is a CS:GO crosshair code (version {version}); CS2 cannot use it."
            ));
        }
        let bits = u32::from_le_bytes([b[10], b[11], b[12], b[13]]);
        let style = (b[2] & 0xf).min(if version == 3 { 7 } else { 8 });
        let outline = if version == 4 {
            ((b[13] >> 4) & 3).to_string()
        } else {
            bit(b[2] & 0x20 != 0)
        };
        return Ok(pairs(vec![
            ("cl_crosshair_drawoutline", outline),
            (
                "cl_crosshair_dynamic_maxdist_splitratio",
                num(((bits >> 16) & 0x7f) as f64 / 100.0),
            ),
            (
                "cl_crosshair_dynamic_splitalpha_innermod",
                num(((bits >> 7) & 0x1f) as f64 / 20.0),
            ),
            (
                "cl_crosshair_dynamic_splitalpha_outermod",
                num((((bits >> 12) & 0xf) + 6) as f64 / 20.0),
            ),
            ("cl_crosshair_dynamic_splitdist", (bits & 0x7f).to_string()),
            ("cl_crosshair_dynamic_spread_limit", b[9].to_string()),
            ("cl_crosshair_gap", b[7].to_string()),
            ("cl_crosshair_length", b[8].to_string()),
            ("cl_crosshair_recoil", bit(b[2] & 0x10 != 0)),
            (
                "cl_crosshair_screen_height",
                u16::from_le_bytes([b[14], b[15]]).to_string(),
            ),
            ("cl_crosshair_t", bit(b[2] & 0x80 != 0)),
            ("cl_crosshair_thickness", ((bits >> 23) & 0x1f).to_string()),
            ("cl_crosshaircolor_a", b[6].to_string()),
            ("cl_crosshaircolor_b", b[5].to_string()),
            ("cl_crosshaircolor_g", b[4].to_string()),
            ("cl_crosshaircolor_r", b[3].to_string()),
            ("cl_crosshairdot", bit(b[2] & 0x40 != 0)),
            ("cl_crosshairstyle", style.to_string()),
        ]));
    }
    let body = code.strip_prefix("CS").ok_or_else(invalid)?;
    if body.len() != CS2_CHARS {
        return Err(invalid());
    }
    let b = chars_to_bytes(body, CS2_BYTES).ok_or_else(invalid)?;
    if b[0] != checksum(&b) || b[1] != 1 {
        return Err(invalid());
    }
    let height = u16::from_le_bytes([b[2], b[3]]);
    if height == 0 {
        return Err(invalid());
    }
    let gap = i16::from_le_bytes([b[14], b[15]]).clamp(-3840, 3840);
    let bits = u32::from_le_bytes([b[18], b[19], b[20], b[21]]);
    Ok(pairs(vec![
        ("cl_crosshair_drawoutline", (b[13] >> 6).min(2).to_string()),
        (
            "cl_crosshair_dynamic_maxdist_splitratio",
            num(((bits >> 21) & 0x7f).min(100) as f64 / 100.0),
        ),
        (
            "cl_crosshair_dynamic_splitalpha_innermod",
            num(((bits >> 7) & 0x7f).min(100) as f64 / 100.0),
        ),
        (
            "cl_crosshair_dynamic_splitalpha_outermod",
            num((((bits >> 14) & 0x7f).min(70) + 30) as f64 / 100.0),
        ),
        ("cl_crosshair_dynamic_splitdist", (bits & 0x7f).to_string()),
        ("cl_crosshair_dynamic_spread_limit", b[17].to_string()),
        ("cl_crosshair_gap", gap.to_string()),
        ("cl_crosshair_length", b[16].to_string()),
        ("cl_crosshair_recoil", bit(b[4] & 0x20 != 0)),
        ("cl_crosshair_screen_height", height.max(240).to_string()),
        ("cl_crosshair_t", bit(b[4] & 0x80 != 0)),
        ("cl_crosshair_thickness", (b[13] & 0x3f).min(32).to_string()),
        ("cl_crosshaircolor_a", b[8].to_string()),
        ("cl_crosshaircolor_b", b[7].to_string()),
        ("cl_crosshaircolor_g", b[6].to_string()),
        ("cl_crosshaircolor_r", b[5].to_string()),
        ("cl_crosshairdot", bit(b[4] & 0x40 != 0)),
        ("cl_crosshairoutline_a", b[12].to_string()),
        ("cl_crosshairoutline_b", b[11].to_string()),
        ("cl_crosshairoutline_g", b[10].to_string()),
        ("cl_crosshairoutline_r", b[9].to_string()),
        ("cl_crosshairstyle", (b[4] & 0x1f).min(9).to_string()),
        (
            "cl_ironsight_dot_scale",
            num((((b[22] as f64) + 10.0) / 100.0).min(2.0)),
        ),
        ("cl_ironsight_usecrosshaircolor", bit((bits >> 28) & 1 == 1)),
    ]))
}

/// CS2 share code for the given convar values (missing ones count as 0, screen height 1080).
pub fn encode(get: impl Fn(&str) -> Option<String>) -> String {
    let f = |name: &str| -> f64 {
        get(name)
            .map(|v| match v.trim().to_ascii_lowercase().as_str() {
                "true" => 1.0,
                "false" => 0.0,
                s => s.parse().unwrap_or(0.0),
            })
            .unwrap_or(0.0)
    };
    let byte = |name: &str| f(name).round().clamp(0.0, 255.0) as u8;
    let flag = |name: &str| f(name) != 0.0;
    let pct = |name: &str, lo: f64, hi: f64| (f(name).clamp(lo, hi) * 100.0).round() as u32;

    let mut b = [0u8; CS2_BYTES];
    b[1] = 1;
    let height = match f("cl_crosshair_screen_height") {
        h if h > 0.0 => h.round().min(u16::MAX as f64) as u16,
        _ => 1080,
    };
    b[2..4].copy_from_slice(&height.to_le_bytes());
    b[4] = (f("cl_crosshairstyle").round().clamp(0.0, 9.0) as u8)
        | ((flag("cl_crosshair_recoil") as u8) << 5)
        | ((flag("cl_crosshairdot") as u8) << 6)
        | ((flag("cl_crosshair_t") as u8) << 7);
    b[5] = byte("cl_crosshaircolor_r");
    b[6] = byte("cl_crosshaircolor_g");
    b[7] = byte("cl_crosshaircolor_b");
    b[8] = byte("cl_crosshaircolor_a");
    b[9] = byte("cl_crosshairoutline_r");
    b[10] = byte("cl_crosshairoutline_g");
    b[11] = byte("cl_crosshairoutline_b");
    b[12] = byte("cl_crosshairoutline_a");
    b[13] = (f("cl_crosshair_thickness").round().clamp(0.0, 32.0) as u8)
        | ((f("cl_crosshair_drawoutline").round().clamp(0.0, 2.0) as u8) << 6);
    let gap = f("cl_crosshair_gap").round().clamp(-3840.0, 3840.0) as i16;
    b[14..16].copy_from_slice(&gap.to_le_bytes());
    b[16] = byte("cl_crosshair_length");
    b[17] = byte("cl_crosshair_dynamic_spread_limit");
    let bits = (f("cl_crosshair_dynamic_splitdist")
        .round()
        .clamp(0.0, 127.0) as u32)
        | (pct("cl_crosshair_dynamic_splitalpha_innermod", 0.0, 1.0) << 7)
        | ((pct("cl_crosshair_dynamic_splitalpha_outermod", 0.3, 1.0) - 30) << 14)
        | (pct("cl_crosshair_dynamic_maxdist_splitratio", 0.0, 1.0) << 21)
        | ((flag("cl_ironsight_usecrosshaircolor") as u32) << 28);
    b[18..22].copy_from_slice(&bits.to_le_bytes());
    let scale = get("cl_ironsight_dot_scale")
        .map(|_| f("cl_ironsight_dot_scale"))
        .unwrap_or(1.0);
    b[22] = ((scale.clamp(0.1, 2.0) * 100.0).round() as u8).saturating_sub(10);
    b[0] = checksum(&b);
    format!("CS{}", bytes_to_chars(&b, CS2_CHARS))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn map(pairs: &[(String, String)]) -> HashMap<String, String> {
        pairs.iter().cloned().collect()
    }

    fn check(code: &str, expected: &[(&str, &str)]) -> HashMap<String, String> {
        let m = map(&decode(code).unwrap());
        for (k, v) in expected {
            assert_eq!(m.get(*k).map(String::as_str), Some(*v), "{code}: {k}");
        }
        m
    }

    #[test]
    fn decodes_and_encodes_cs2_codes() {
        let a = "CSvbPubOq37zTGqtsPTP5QTrp5CB4xFXiKRLfzJsm49ZRe";
        let m = check(
            a,
            &[
                ("cl_crosshairstyle", "2"),
                ("cl_crosshair_recoil", "0"),
                ("cl_crosshairdot", "1"),
                ("cl_crosshair_t", "0"),
                ("cl_crosshair_drawoutline", "0"),
                ("cl_crosshaircolor_r", "255"),
                ("cl_crosshaircolor_g", "0"),
                ("cl_crosshaircolor_b", "0"),
                ("cl_crosshaircolor_a", "255"),
                ("cl_crosshairoutline_a", "255"),
                ("cl_crosshair_gap", "0"),
                ("cl_crosshair_length", "5"),
                ("cl_crosshair_thickness", "1"),
                ("cl_crosshair_dynamic_spread_limit", "181"),
                ("cl_crosshair_dynamic_splitdist", "3"),
                ("cl_crosshair_dynamic_splitalpha_innermod", "1"),
                ("cl_crosshair_dynamic_splitalpha_outermod", "0.35"),
                ("cl_crosshair_dynamic_maxdist_splitratio", "0"),
                ("cl_crosshair_screen_height", "768"),
                ("cl_ironsight_dot_scale", "1"),
                ("cl_ironsight_usecrosshaircolor", "0"),
            ],
        );
        assert_eq!(encode(|k| m.get(k).cloned()), a);

        let b = "CSAB6Oby2JUDOrBRy4jRcsR6JOQdhbszKF9GuKQGhKVwAc";
        let m = check(
            b,
            &[
                ("cl_crosshairstyle", "9"),
                ("cl_crosshair_recoil", "1"),
                ("cl_crosshairdot", "0"),
                ("cl_crosshair_t", "1"),
                ("cl_crosshair_drawoutline", "2"),
                ("cl_crosshaircolor_r", "10"),
                ("cl_crosshaircolor_g", "20"),
                ("cl_crosshaircolor_b", "30"),
                ("cl_crosshaircolor_a", "200"),
                ("cl_crosshairoutline_r", "40"),
                ("cl_crosshairoutline_g", "50"),
                ("cl_crosshairoutline_b", "60"),
                ("cl_crosshairoutline_a", "128"),
                ("cl_crosshair_gap", "-7"),
                ("cl_crosshair_length", "255"),
                ("cl_crosshair_thickness", "12"),
                ("cl_crosshair_dynamic_spread_limit", "64"),
                ("cl_crosshair_dynamic_splitdist", "127"),
                ("cl_crosshair_dynamic_splitalpha_innermod", "0.29"),
                ("cl_crosshair_dynamic_splitalpha_outermod", "0.97"),
                ("cl_crosshair_dynamic_maxdist_splitratio", "0.63"),
                ("cl_crosshair_screen_height", "1440"),
                ("cl_ironsight_dot_scale", "2"),
                ("cl_ironsight_usecrosshaircolor", "1"),
            ],
        );
        assert_eq!(encode(|k| m.get(k).cloned()), b);

        check(
            "CS7uw3wMkJBJ4rMDLEaYbyfTJFFPvkLAhOmBFi8zOM6H2d",
            &[
                ("cl_crosshair_gap", "-3840"),
                ("cl_crosshair_thickness", "32"),
                ("cl_crosshair_screen_height", "240"),
                ("cl_ironsight_dot_scale", "2"),
            ],
        );
    }

    #[test]
    fn decodes_legacy_codes() {
        check(
            "CSGO-MnUCC-89iG7-2cVar-wy7Yn-amCpF",
            &[
                ("cl_crosshairstyle", "6"),
                ("cl_crosshair_recoil", "0"),
                ("cl_crosshair_drawoutline", "1"),
                ("cl_crosshairdot", "1"),
                ("cl_crosshair_t", "0"),
                ("cl_crosshaircolor_r", "252"),
                ("cl_crosshaircolor_g", "15"),
                ("cl_crosshaircolor_b", "192"),
                ("cl_crosshaircolor_a", "255"),
                ("cl_crosshair_gap", "4"),
                ("cl_crosshair_length", "8"),
                ("cl_crosshair_thickness", "3"),
                ("cl_crosshair_dynamic_spread_limit", "255"),
                ("cl_crosshair_dynamic_splitdist", "7"),
                ("cl_crosshair_dynamic_splitalpha_innermod", "1"),
                ("cl_crosshair_dynamic_splitalpha_outermod", "0.45"),
                ("cl_crosshair_dynamic_maxdist_splitratio", "0.3"),
                ("cl_crosshair_screen_height", "1080"),
            ],
        );
        let old = decode("CSGO-LibdP-VCVEd-ESayK-rSivi-2UBtG").unwrap_err();
        assert!(old.contains("version 1"), "{old}");
        assert!(decode("CSGO-LibdP-VCVEd-ESayK-rSivi-2UBtH").is_err());
        assert!(decode("hello").is_err());
    }
}

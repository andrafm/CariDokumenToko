//! The Rust port of `core/pemetaan.py`.
//!
//! `BarisPemetaan`, `load_pemetaan` dan `pemilik_path` tetap di Python untuk tahap ini
//! (memakai class dataclass); ditulis ulang di app Rust.

#![forbid(unsafe_code)]

const AWALAN_SINGKAT: &str = "G:\\...\\Store Development SBY\\";
const SAMBUNGAN_RUSAK: &str = "legalitas10. PBB\\";

/// Python `str.isspace()`: Rust's `char::is_whitespace` plus U+001C..U+001F.
fn py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// Python `str.strip()` tanpa argumen.
fn py_strip(s: &str) -> &str {
    s.trim_matches(py_space)
}

/// Python `str.lower()`.
fn py_lower(s: &str) -> String {
    s.to_lowercase()
}

/// Port of `normalisasi_sumber` (`core/pemetaan.py:37`).
pub fn normalisasi_sumber(raw: String, basis_g: String) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let basis = format!("{}\\", basis_g.trim_end_matches('\\'));
    let basis_lower = py_lower(&basis);
    let basis_len = basis.chars().count();
    for (i, bagian) in raw.split(" | ").enumerate() {
        let mut p: String = py_strip(bagian).to_string();
        if p.is_empty() || p.starts_with('(') || p == "-" {
            continue;
        }
        if let Some(ix) = p.find(SAMBUNGAN_RUSAK) {
            p = p[ix + "legalitas".len()..].to_string();
        }
        if let Some(sisa) = p.strip_prefix(AWALAN_SINGKAT) {
            p = sisa.to_string();
        } else if py_lower(&p).starts_with(&basis_lower) {
            // Python memotong `p` dengan panjang `basis` (code point), bukan versi huruf kecilnya.
            p = p.chars().skip(basis_len).collect();
        } else if p.chars().count() > 2 && p.chars().nth(1) == Some(':') {
            continue; // path drive lain: abaikan
        }
        if i > 0 && !p.starts_with("3. PSM") {
            p = format!("3. PSM\\{p}");
        }
        out.push(p.trim_matches('\\').to_string());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(raw: &str, basis: &str) -> Vec<String> {
        normalisasi_sumber(raw.into(), basis.into()).unwrap()
    }

    #[test]
    fn basis_dan_psm() {
        let b = "G:\\Shared drives\\Store Development SBY";
        assert_eq!(
            n("G:\\Shared drives\\Store Development SBY\\A\\B | x.pdf", b),
            vec!["A\\B", "3. PSM\\x.pdf"]
        );
    }

    #[test]
    fn awalan_singkat_dan_drive_lain() {
        assert_eq!(n("G:\\...\\Store Development SBY\\A\\", "G:\\X"), vec!["A"]);
        assert!(n("D:\\lain\\file.pdf", "G:\\X").is_empty());
        assert!(n("(kosong) | - |  ", "G:\\X").is_empty());
    }

    #[test]
    fn sambungan_rusak() {
        assert_eq!(
            n("x\\legalitas10. PBB\\PBB 2025", "G:\\X"),
            vec!["10. PBB\\PBB 2025"]
        );
    }

    #[test]
    fn strip_unit_separator() {
        assert_eq!(n("\u{1f}A\u{1c}", "G:\\X"), vec!["A"]);
    }
}

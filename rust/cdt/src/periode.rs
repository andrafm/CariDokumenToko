//! Port `core/periode.py`: tentukan JENIS dan TAHUN periode dari isi file (BACA SAJA).
//! Teks PDF diambil lewat `PdfTeks` (lihat ADR-002 di rust/DECISIONS.md).

use crate::g_index::GIndex;
use crate::pyutil::{json_python, plen, strip, tulis_atomik};
use calamine::{Data, Reader, open_workbook_auto};
use fancy_regex::Regex as FRegex;
use indexmap::IndexMap;
use regex::Regex;
use serde_json::{Map, Value};
use std::sync::LazyLock;

pub static LEWATI_FILE: LazyLock<FRegex> =
    LazyLock::new(|| FRegex::new(r"(?i)master|database|data ?base|summary").expect("regex"));
pub static RENOV_FILE: LazyLock<FRegex> = LazyLock::new(|| {
    FRegex::new(r"(?i)(?<![a-z])(rab|tp|bq|layout|lay out|denah|renov\w*)(?![a-z])").expect("regex")
});
static RENOV_TEKS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?im)^\s*(rencana anggaran biaya|layout\s+(sebelum|sesudah)\s+renovasi|denah\s+(sebelum|sesudah)\s+renovasi|foto project)\b",
    )
    .expect("regex")
});
pub static LUAR_TEKS: LazyLock<FRegex> = LazyLock::new(|| {
    FRegex::new(
        r"(?im)^\s*(?:lokasi|alamat)\s*:.*?(?<![a-z])(samarinda|balikpapan|bontang|tenggarong|kalimantan timur|kaltim)(?![a-z])",
    )
    .expect("regex")
});
static TGL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(\d{1,2})\s*[-/ ]\s*([a-z]{3,9}|\d{1,2})\s*[-/ ]\s*(\d{4}|\d{2})\b|(20\d\d)-(\d\d)-(\d\d)").expect("regex")
});
static SD_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\bs\s*/?\s*d\b|\bsampai\b|\bhingga\b").expect("regex"));
static TAHUN_KATA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(20\d\d)\b").expect("regex"));
static TAHUN_POLOS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(20\d\d)").expect("regex"));
static SPASI_TAB: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t]+").expect("regex"));
static JUDUL_JENIS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)simulasi bisnis\s*-\s*(retermin|rekontrak|rentermin|replace|toko baru|new store)",
    )
    .expect("regex")
});
static RAB_PROJECT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)RAB Project\s*:\s*Rp\s*[\d.,]+\s*ADA").expect("regex"));
static BARIS_BERGUNA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)sewa|periode|proposal|renov|rab project|simulasi bisnis|start|anggaran|layout|denah|foto project|lokasi|alamat")
        .expect("regex")
});

pub const MAKS_HALAMAN: usize = 12;
pub const MAKS_UKURAN: u64 = 15 * 1024 * 1024;
pub const VERSI_CACHE: &str = "v3";

fn bulan_no(s: &str) -> bool {
    matches!(
        s,
        "jan"
            | "januari"
            | "feb"
            | "februari"
            | "febuari"
            | "pebruari"
            | "mar"
            | "maret"
            | "apr"
            | "april"
            | "mei"
            | "may"
            | "jun"
            | "juni"
            | "jul"
            | "juli"
            | "agu"
            | "agt"
            | "agustus"
            | "aug"
            | "ags"
            | "sep"
            | "sept"
            | "september"
            | "okt"
            | "oct"
            | "oktober"
            | "nov"
            | "nop"
            | "november"
            | "des"
            | "dec"
            | "desember"
    )
}

fn jenis_kata(s: &str) -> &'static str {
    match s {
        "retermin" | "rentermin" => "RETERMIN",
        "rekontrak" => "REKONTRAK",
        "replace" => "REPLACE",
        "toko baru" | "new store" => "TOKO BARU",
        _ => "",
    }
}

/// Python `str.splitlines()`.
pub fn splitlines(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut awal = 0;
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if matches!(
            c,
            '\n' | '\r'
                | '\u{0b}'
                | '\u{0c}'
                | '\u{1c}'
                | '\u{1d}'
                | '\u{1e}'
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}'
        ) {
            out.push(&s[awal..i]);
            let mut lanjut = i + c.len_utf8();
            if c == '\r'
                && let Some((j, '\n')) = it.peek().copied()
            {
                it.next();
                lanjut = j + 1;
            }
            awal = lanjut;
        }
    }
    if awal < s.len() {
        out.push(&s[awal..]);
    }
    out
}

/// `s[i:]` dengan i indeks code point.
fn dari(s: &str, i: usize) -> &str {
    match s.char_indices().nth(i) {
        Some((b, _)) => &s[b..],
        None => "",
    }
}

/// `s.find(sub)` -> indeks code point.
fn cari(s: &str, sub: &str) -> Option<usize> {
    s.find(sub).map(|b| s[..b].chars().count())
}

fn tahun_dari_tgl(s: &str) -> Option<i32> {
    let Some(m) = TGL_RE.captures(s) else {
        return TAHUN_KATA.captures(s).and_then(|c| c[1].parse().ok());
    };
    if let Some(y) = m.get(4) {
        return y.as_str().parse().ok();
    }
    let bln = m[2].to_lowercase();
    let digit = bln.chars().all(|c| c.is_ascii_digit());
    let tiga: String = bln.chars().take(3).collect();
    if !digit && !bulan_no(&bln) && !bulan_no(&tiga) {
        return None;
    }
    let y: i32 = m[3].parse().ok()?;
    Some(if y < 100 { y + 2000 } else { y })
}

fn mulai_rentang(teks: &str) -> Option<i32> {
    match SD_RE.find(teks) {
        Some(m) => {
            let kiri = &teks[..m.start()];
            let kiri = kiri.rsplit('(').next().unwrap_or(kiri);
            let kiri = kiri.rsplit(':').next().unwrap_or(kiri);
            tahun_dari_tgl(kiri)
        }
        None => tahun_dari_tgl(teks),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bukti {
    pub tahun: i32,
    pub bobot: i32,
    pub sumber: String,
}

#[derive(Clone, Debug, Default)]
pub struct HasilPeriode {
    pub tahun: String,
    pub jenis: String,
    pub renovasi: bool,
    pub yakin: bool,
    pub dasar: Vec<String>,
    pub cek: Vec<String>,
    pub scan: Vec<String>,
    pub luar: String,
}

impl HasilPeriode {
    pub fn nama(&self, tp25: bool) -> String {
        let j = if self.jenis.is_empty() {
            "CEK JENIS"
        } else {
            &self.jenis
        };
        let mut n = if self.tahun.is_empty() {
            j.to_string()
        } else {
            strip(&format!("{} {j}", self.tahun)).to_string()
        };
        if self.renovasi && j != "RENOVASI" {
            n.push_str(" + RENOVASI");
        }
        if tp25 {
            n.push_str(" (TP25)");
        }
        n
    }
}

/// -> (bukti tahun, jenis dari judul, ada RAB project)
pub fn bukti_dari_teks(teks: &str, nama: &str, project: bool) -> (Vec<Bukti>, String, bool) {
    let mut bukti = Vec::new();
    let flat = SPASI_TAB.replace_all(teks, " ").into_owned();
    for line in splitlines(&flat) {
        let low = line.to_lowercase();
        if project {
            for kunci in [
                "start renovasi",
                "tanggal proposal",
                "tgl proposal",
                "start project",
            ] {
                if let Some(i) = cari(&low, kunci)
                    && let Some(y) = tahun_dari_tgl(dari(line, i + plen(kunci)))
                {
                    bukti.push(Bukti {
                        tahun: y,
                        bobot: 3,
                        sumber: format!("{nama}: {kunci}"),
                    });
                }
            }
            continue;
        }
        if let Some(i) = cari(&low, "masa sewa")
            && SD_RE.is_match(dari(line, i))
            && let Some(y) = mulai_rentang(dari(line, i + 9))
        {
            bukti.push(Bukti {
                tahun: y,
                bobot: 5,
                sumber: format!("{nama}: Masa Sewa"),
            });
            continue;
        }
        for kunci in ["jangka sewa", "periode :", "periode sewa"] {
            if let Some(i) = cari(&low, kunci)
                && SD_RE.is_match(dari(line, i))
            {
                if let Some(y) = mulai_rentang(dari(line, i + plen(kunci))) {
                    bukti.push(Bukti {
                        tahun: y,
                        bobot: 2,
                        sumber: format!("{nama}: {kunci}"),
                    });
                }
                break;
            }
        }
        let nospace = low.replace(' ', "");
        if let Some(i) = cari(&nospace, "habissewaditgl") {
            let potong: String = nospace.chars().skip(i).take(40).collect();
            if let Some(c) = TAHUN_POLOS.captures(&potong) {
                bukti.push(Bukti {
                    tahun: c[1].parse().unwrap_or(0),
                    bobot: 3,
                    sumber: format!("{nama}: habis sewa lama"),
                });
            }
        }
    }
    let jenis = JUDUL_JENIS
        .captures(&flat)
        .map(|c| jenis_kata(&c[1].to_lowercase()).to_string())
        .unwrap_or_default();
    let rab = RAB_PROJECT.is_match(&flat) || RENOV_TEKS.is_match(&flat);
    (bukti, jenis, rab)
}

/// `str(float)` Python.
pub fn py_float(f: f64) -> String {
    if f.is_nan() {
        return "nan".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "inf" } else { "-inf" }.into();
    }
    if f == 0.0 {
        return if f.is_sign_negative() { "-0.0" } else { "0.0" }.into();
    }
    let e = format!("{f:e}");
    let (mant, exp) = e.split_once('e').unwrap_or((&e, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    if !(-4..16).contains(&exp) {
        return format!("{mant}e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs());
    }
    let s = format!("{f}");
    if s.contains('.') { s } else { format!("{s}.0") }
}

/// Teks xlsx: 3 sheet pertama, maks 150 baris, sel kosong dilewati (seperti openpyxl data_only).
pub fn teks_xlsx(path: &str) -> Result<String, String> {
    let tmp = std::env::temp_dir().join(format!(
        "cdt_{}_{}.{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap_or(0),
        path.rsplit('.').next().unwrap_or("xlsx")
    ));
    std::fs::copy(path, &tmp).map_err(|e| format!("OSError: {e}"))?;
    let hasil = (|| -> Result<String, String> {
        let mut wb = open_workbook_auto(&tmp).map_err(|e| format!("BadZipFile: {e}"))?;
        let mut baris = Vec::new();
        for nama in wb.sheet_names().into_iter().take(3) {
            let Ok(ws) = wb.worksheet_range(&nama) else {
                continue;
            };
            let Some((r_akhir, c_akhir)) = ws.end() else {
                continue;
            };
            for r in 0..=r_akhir.min(149) {
                let mut vals = Vec::new();
                for c in 0..=c_akhir {
                    let v = ws.get_value((r, c)).unwrap_or(&Data::Empty);
                    let s = match v {
                        Data::Empty => continue,
                        Data::DateTime(x) if x.is_datetime() => match x.as_datetime() {
                            Some(t) => t.format("%d %b %Y").to_string(),
                            None => continue,
                        },
                        Data::Int(i) => i.to_string(),
                        Data::Float(f) if f.fract() == 0.0 && f.abs() < 1e15 => {
                            format!("{}", *f as i64)
                        }
                        Data::Float(f) => py_float(*f),
                        Data::String(s) => s.clone(),
                        Data::Bool(b) => if *b { "True" } else { "False" }.into(),
                        Data::Error(e) => e.to_string(),
                        Data::DateTime(x) => py_float(x.as_f64()),
                        Data::DateTimeIso(s) | Data::DurationIso(s) => s.clone(),
                    };
                    if strip(&s).is_empty() {
                        continue;
                    }
                    vals.push(s);
                }
                if !vals.is_empty() {
                    baris.push(vals.join(" "));
                }
            }
        }
        Ok(baris.join("\n"))
    })();
    let _ = std::fs::remove_file(&tmp);
    hasil
}

/// Pembaca teks PDF (maks 12 halaman).
pub type PdfTeks = Box<dyn Fn(&str) -> Result<String, String> + Send + Sync>;

pub struct PenentuPeriode {
    pub cache_path: Option<String>,
    pub cache: Map<String, Value>,
    pub pdf: PdfTeks,
}

fn mtime_detik(m: &std::fs::Metadata) -> i64 {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl PenentuPeriode {
    pub fn new(cache_path: Option<&str>, pdf: PdfTeks) -> Self {
        let mut cache = Map::new();
        if let Some(p) = cache_path
            && let Ok(t) = std::fs::read_to_string(p)
            && let Ok(Value::Object(m)) = serde_json::from_str(&t)
        {
            cache = m;
        }
        PenentuPeriode {
            cache_path: cache_path.map(String::from),
            cache,
            pdf,
        }
    }

    pub fn simpan_cache(&self) {
        if let Some(p) = &self.cache_path {
            let _ = tulis_atomik(p, &json_python(&Value::Object(self.cache.clone()), None));
        }
    }

    /// -> (teks atau None bila scan/gagal, catatan). Di-cache per (rel, ukuran, mtime).
    pub fn teks_file(&mut self, g: &GIndex, rel: &str) -> (Option<String>, String) {
        let full = g.full(rel);
        let stt = match std::fs::metadata(&full) {
            Ok(m) => m,
            Err(e) => return (None, format!("tidak bisa dibuka: {e}")),
        };
        let sig = format!("{VERSI_CACHE}:{}:{}", stt.len(), mtime_detik(&stt));
        if let Some(Value::Object(c)) = self.cache.get(rel)
            && c.get("sig").and_then(Value::as_str) == Some(sig.as_str())
        {
            let teks = c.get("teks").and_then(Value::as_str).map(String::from);
            let cat = c
                .get("cat")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            return (teks, cat);
        }
        let (mut teks, mut cat): (Option<String>, String) = (None, String::new());
        if stt.len() > MAKS_UKURAN {
            cat = "file terlalu besar".into();
        } else {
            let r = if rel.to_lowercase().ends_with(".pdf") {
                (self.pdf)(&full)
            } else {
                teks_xlsx(&full)
            };
            match r {
                Ok(t) if rel.to_lowercase().ends_with(".pdf") && plen(strip(&t)) < 30 => {
                    cat = "scan".into()
                }
                Ok(t) => teks = Some(t),
                Err(e) => {
                    let jenis = e.split(':').next().unwrap_or("Exception");
                    cat = format!("gagal dibaca: {jenis}");
                }
            }
        }
        if let Some(t) = &teks
            && !t.is_empty()
        {
            teks = Some(
                splitlines(t)
                    .into_iter()
                    .filter(|ln| BARIS_BERGUNA.is_match(ln))
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
        }
        let mut c = Map::new();
        c.insert("sig".into(), Value::String(sig));
        c.insert(
            "teks".into(),
            teks.clone().map(Value::String).unwrap_or(Value::Null),
        );
        c.insert("cat".into(), Value::String(cat.clone()));
        self.cache.insert(rel.to_string(), Value::Object(c));
        (teks, cat)
    }

    pub fn tentukan(
        &mut self,
        g: &GIndex,
        rel_folder: &str,
        sumber: &str,
        tahun_folder: &str,
        jenis_awal: &str,
        dasar_jenis: &str,
    ) -> HasilPeriode {
        let mut h = HasilPeriode::default();
        let files = g.files_recursive(rel_folder);
        let nama: Vec<String> = files
            .iter()
            .map(|f| f.rsplit('\\').next().unwrap_or(f).to_string())
            .collect();
        let project = sumber == "RENOVASI";

        let renov_files: Vec<&String> = nama
            .iter()
            .filter(|n| {
                let stem = match n.rfind('.') {
                    Some(i) if i > 0 && !n[..i].ends_with(['\\', '/']) => &n[..i],
                    _ => n.as_str(),
                };
                crate::finder::fcari(&RENOV_FILE, stem) && !crate::finder::fcari(&LEWATI_FILE, n)
            })
            .collect();
        if !renov_files.is_empty() && !project {
            h.renovasi = true;
            let v: Vec<&str> = renov_files.iter().take(3).map(|s| s.as_str()).collect();
            h.dasar
                .push(format!("+ RENOVASI: ada file {}", v.join(", ")));
        }

        let mut bukti: Vec<Bukti> = Vec::new();
        let mut jenis_teks: IndexMap<String, usize> = IndexMap::new();
        let mut rab = String::new();
        for (rel, n) in files.iter().zip(nama.iter()) {
            let low = n.to_lowercase();
            if !(low.ends_with(".pdf") || low.ends_with(".xlsx") || low.ends_with(".xlsm"))
                || crate::finder::fcari(&LEWATI_FILE, n)
            {
                continue;
            }
            let (teks, cat) = self.teks_file(g, rel);
            let Some(teks) = teks else {
                if cat == "scan" && (low.contains("simbis") || low.contains("_-_")) {
                    h.scan.push(n.clone());
                }
                continue;
            };
            if h.luar.is_empty()
                && let Ok(Some(m)) = LUAR_TEKS.captures(&teks)
            {
                h.luar = format!(
                    "{} (isi {n})",
                    m.get(1).map(|x| x.as_str()).unwrap_or("").to_uppercase()
                );
            }
            let (b, j, r) = bukti_dari_teks(&teks, n, project);
            bukti.extend(b);
            if !j.is_empty() {
                *jenis_teks.entry(j).or_insert(0) += 1;
            }
            if r && rab.is_empty() {
                rab = n.clone();
            }
        }
        if !rab.is_empty() && !project {
            if !h.renovasi {
                h.renovasi = true;
                h.dasar
                    .push(format!("+ RENOVASI: isi {rab} ada RAB / layout renovasi"));
            } else {
                h.dasar
                    .push(format!("  (isi {rab} juga ada RAB / layout renovasi)"));
            }
        }

        if !bukti.is_empty() {
            let mut skor: IndexMap<i32, i32> = IndexMap::new();
            for b in &bukti {
                *skor.entry(b.tahun).or_insert(0) += b.bobot;
            }
            let (tahun, nilai) = most_common(&skor);
            h.tahun = tahun.to_string();
            let contoh: Vec<&str> = bukti
                .iter()
                .filter(|b| b.tahun == tahun)
                .take(2)
                .map(|b| b.sumber.as_str())
                .collect();
            h.dasar
                .push(format!("tahun {tahun} dari {}", contoh.join("; ")));
            let mut lain: Vec<i32> = skor.keys().copied().filter(|y| *y != tahun).collect();
            let maks_lain = lain.iter().map(|y| skor[y]).max().unwrap_or(0);
            h.yakin = lain.is_empty() || nilai >= 2 * maks_lain;
            if !lain.is_empty() {
                lain.sort();
                let v: Vec<String> = lain.iter().map(|y| y.to_string()).collect();
                h.cek.push(format!("bukti tahun lain: {}", v.join(", ")));
            }
            if !tahun_folder.is_empty() && tahun.to_string() != tahun_folder {
                h.cek
                    .push(format!("tahun beda dengan folder ({tahun_folder})"));
            }
        } else {
            h.tahun = tahun_folder.to_string();
            h.cek.push(if tahun_folder.is_empty() {
                "tahun belum diketahui".into()
            } else {
                "tahun dari folder (isi file tidak terbaca)".into()
            });
        }

        let judul = if jenis_teks.is_empty() {
            String::new()
        } else {
            most_common(&jenis_teks).0
        };
        if dasar_jenis == "file _-_" || project || sumber == "NEW STORE" || sumber == "CLOSING" {
            h.jenis = jenis_awal.into();
        } else if !jenis_awal.is_empty() {
            h.jenis = jenis_awal.into();
            if judul == jenis_awal {
                h.dasar.push(format!(
                    "jenis {jenis_awal} dari {dasar_jenis}, cocok dengan judul SIMULASI BISNIS"
                ));
            } else {
                let tambah = if judul.is_empty() {
                    String::new()
                } else {
                    format!(" (judul SIMULASI BISNIS: {judul})")
                };
                h.cek.push(format!("jenis dari {dasar_jenis}{tambah}"));
            }
        } else if !judul.is_empty() {
            h.dasar
                .push(format!("jenis {judul} dari judul SIMULASI BISNIS"));
            h.jenis = judul;
        } else {
            h.cek.push("jenis belum diketahui".into());
        }
        if !h.scan.is_empty() {
            let v: Vec<&str> = h.scan.iter().take(2).map(|s| s.as_str()).collect();
            h.cek
                .push(format!("PDF scan (buka manual): {}", v.join(", ")));
        }
        h.yakin = h.yakin
            && !h.jenis.is_empty()
            && !h
                .cek
                .iter()
                .any(|c| c.starts_with("jenis") || c.starts_with("tahun beda"));
        h
    }
}

/// `Counter.most_common(1)[0]`: nilai terbesar, yang pertama disisipkan bila sama.
fn most_common<K: Clone, V: Copy + Ord>(m: &IndexMap<K, V>) -> (K, V) {
    let mut best: Option<(&K, V)> = None;
    for (k, v) in m {
        if best.is_none_or(|(_, b)| *v > b) {
            best = Some((k, *v));
        }
    }
    best.map(|(k, v)| (k.clone(), v)).expect("tidak kosong")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rentang() {
        assert_eq!(
            mulai_rentang(" : 2 Tahun+ 15hr (31 Jul 2026 s/d 15 Aug 2028 )"),
            Some(2026)
        );
        let (b, j, r) = bukti_dari_teks(
            "SIMULASI BISNIS - RETERMIN\nMasa Sewa : 2 Th (1 Jan 2025 s/d 1 Jan 2027)",
            "x.pdf",
            false,
        );
        assert_eq!(
            b,
            vec![Bukti {
                tahun: 2025,
                bobot: 5,
                sumber: "x.pdf: Masa Sewa".into()
            }]
        );
        assert_eq!(j, "RETERMIN");
        assert!(!r);
    }

    #[test]
    fn float_python() {
        assert_eq!(py_float(1.5), "1.5");
        assert_eq!(py_float(1e-5), "1e-05");
        assert_eq!(py_float(1e16), "1e+16");
    }
}

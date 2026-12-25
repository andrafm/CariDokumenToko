//! Port `core/matcher.py`: pencocokan nama folder/file G dengan toko di Excel.

use crate::excel_reader::Store;
use crate::pyutil::{awal, plen, split_ws, strip};
use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

pub const BULAN: [&str; 32] = [
    "januari",
    "jan",
    "februari",
    "febuari",
    "feb",
    "pebruari",
    "maret",
    "mar",
    "april",
    "apr",
    "mei",
    "juni",
    "jun",
    "juli",
    "jul",
    "agustus",
    "agu",
    "agt",
    "aug",
    "ags",
    "september",
    "sept",
    "sep",
    "oktober",
    "okt",
    "oct",
    "november",
    "nov",
    "nop",
    "desember",
    "des",
    "dec",
];

const STOP_LAIN: &[&str] = &[
    "pb",
    "planet",
    "ban",
    "jalan",
    "jl",
    "jln",
    "raya",
    "ry",
    "toko",
    "store",
    "kota",
    "kab",
    "kabupaten",
    "sby",
    "smd",
    "simbis",
    "done",
    "rekontrak",
    "retermin",
    "rentermin",
    "renewal",
    "replace",
    "rplc",
    "rplace",
    "closed",
    "close",
    "closing",
    "tutup",
    "psm",
    "add",
    "addendum",
    "adendum",
    "amandemen",
    "proporsional",
    "plan",
    "nego",
    "pemilik",
    "pertimbangkan",
    "rab",
    "belum",
    "keluar",
    "sim",
    "project",
    "proyek",
    "percepatan",
    "renovasi",
    "renov",
    "go",
    "rev",
    "revisi",
    "opsi",
    "lain",
    "tidak",
    "pakai",
    "new",
    "folder",
    "copy",
    "dan",
    "and",
    "pbb",
    "pembayaran",
    "berkas",
    "tagihan",
    "sppt",
    "legalitas",
    "shm",
    "ktp",
    "npwp",
    "ok",
    "acc",
    "fix",
    "final",
    "scan",
    "foto",
    "doc",
    "dokumen",
    "pdf",
    "tahap",
    "update",
    "data",
    "file",
    "lama",
    "baru2",
    "the",
    "of",
    "pr",
    "tp",
    "bq",
    "layout",
    "denah",
    "mpb",
    "planetban",
    "re",
    "ra",
    "bln",
    "bulan",
    "non",
    "ada",
    "pending",
    "pelebaran",
    "layang",
];

static STOP: LazyLock<HashSet<&'static str>> =
    LazyLock::new(|| BULAN.iter().chain(STOP_LAIN.iter()).copied().collect());

static ALIAS: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    HashMap::from([
        ("gatsu", "gatot subroto"),
        ("gastu", "gatot subroto"),
        ("pangsud", "panglima sudirman"),
        ("soehat", "soekarno hatta"),
        ("suhat", "soekarno hatta"),
        ("sukarno", "soekarno"),
        ("ayani", "yani"),
        ("bwi", "banyuwangi"),
        ("lmg", "lamongan"),
        ("stb", "situbondo"),
        ("gkb", "gresik"),
        ("sda", "sidoarjo"),
        ("mlg", "malang"),
        ("pbl", "probolinggo"),
        ("tga", "tulungagung"),
        ("mjk", "mojokerto"),
        ("bjn", "bojonegoro"),
    ])
});

static EXT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\.(pdf|jpe?g|png|heic|xlsx?|xlsm|docx?|pptx?|zip|rar|txt|csv)(\n?)\z")
        .expect("regex")
});
static PREFIX_RE: LazyLock<FRegex> =
    LazyLock::new(|| FRegex::new(r"^[\s\d.,\-_()]+(?=[A-Za-z])").expect("regex"));
static HURUF_ANGKA: LazyLock<FRegex> =
    LazyLock::new(|| FRegex::new(r"(?<=[a-z])(?=\d)|(?<=\d)(?=[a-z])").expect("regex"));
static BUKAN_AZ09: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^a-z0-9]+").expect("regex"));
static PLANET_BAN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^\s*planet\s*ban\s*-\s*").expect("regex"));
static TAHUN4: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(19|20)\d\d").expect("regex"));

/// `re.sub` dengan pola fancy (pola ini tidak bisa gagal saat cocok pada teks biasa).
pub fn fsub(re: &FRegex, t: &str, ganti: &str) -> String {
    re.replace_all(t, ganti).into_owned()
}

/// -> (kata, angka kecil). Awalan nomor urut dibuang. Angka 4 digit (tahun) dibuang.
pub fn tokens(text: &str) -> (Vec<String>, Vec<String>) {
    // EXT_RE: '$' Python juga cocok sebelum '\n' terakhir; '\n' itu dipertahankan.
    let t = EXT_RE.replace(strip(text), "$2").into_owned();
    let t = PREFIX_RE.replace(&t, "").into_owned();
    let t = t.to_lowercase();
    let t = fsub(&HURUF_ANGKA, &t, " ");
    let t = BUKAN_AZ09.replace_all(&t, " ").into_owned();
    let gabung: Vec<&str> = split_ws(&t)
        .into_iter()
        .map(|x| ALIAS.get(x).copied().unwrap_or(x))
        .collect();
    let gabung = gabung.join(" ");
    let (mut kata, mut angka) = (Vec::new(), Vec::new());
    for w in split_ws(&gabung) {
        if w.chars().all(|c| c.is_ascii_digit()) {
            if w.len() <= 3 {
                let s = w.trim_start_matches('0');
                angka.push(if s.is_empty() {
                    "0".to_string()
                } else {
                    s.to_string()
                });
            }
            continue;
        }
        if STOP.contains(w) || plen(w) < 2 {
            continue;
        }
        kata.push(w.to_string());
    }
    (kata, angka)
}

pub fn tokens_path(segments: &[String]) -> (Vec<String>, Vec<String>) {
    let (mut kata, mut angka): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    for s in segments {
        let (k, a) = tokens(s);
        let baru: Vec<String> = k.into_iter().filter(|x| !kata.contains(x)).collect();
        kata.extend(baru);
        angka.extend(a);
    }
    (kata, angka)
}

#[derive(Clone, Debug, Default)]
pub struct FiturToko {
    pub kode: String,
    pub nama_toks: Vec<Vec<String>>,
    pub semua: HashSet<String>,
    pub gabung: Vec<String>,
    pub angka: HashSet<String>,
    pub kode_lama: String,
    pub prefix: HashSet<String>,
    pub tahun_tutup: i32,
    pub tahun_go: i32,
}

impl FiturToko {
    pub fn mungkin_tahun(&self, tahun: &str) -> bool {
        if tahun.is_empty() {
            return true;
        }
        let t: i32 = tahun.parse().unwrap_or(0);
        !(self.tahun_tutup != 0 && t > self.tahun_tutup)
    }
}

pub fn fitur_toko(store: &Store) -> FiturToko {
    let (mut nama_toks, mut gabung, mut angka): (Vec<Vec<String>>, Vec<String>, HashSet<String>) =
        (Vec::new(), Vec::new(), HashSet::new());
    for n in [&store.nama_baru, &store.nama_lama] {
        let (k, a) = tokens(&PLANET_BAN.replace(n, ""));
        if !k.is_empty() && !nama_toks.contains(&k) {
            gabung.push(k.concat());
            nama_toks.push(k);
        }
        angka.extend(a);
    }
    let mut lokasi = Vec::new();
    for n in [&store.kota, &store.kecamatan] {
        let (k, _) = tokens(n);
        if !k.is_empty() {
            gabung.push(k.concat());
        }
        lokasi.extend(k);
    }
    let semua: HashSet<String> = nama_toks.iter().flatten().cloned().chain(lokasi).collect();
    let tutup = match (store.aktif(), store.tanggal_tutup) {
        (false, Some(d)) => chrono::Datelike::year(&d),
        _ => 0,
    };
    let go = TAHUN4
        .find(&store.tahun_go)
        .map(|m| m.as_str().parse().unwrap_or(0))
        .unwrap_or(0);
    FiturToko {
        kode: store.kode.clone(),
        nama_toks,
        prefix: semua
            .iter()
            .filter(|t| plen(t) >= 3)
            .map(|t| awal(t, 3))
            .collect(),
        semua,
        gabung,
        angka,
        kode_lama: strip(&store.kode_lama).to_lowercase(),
        tahun_tutup: tutup,
        tahun_go: go,
    }
}

/// `difflib.SequenceMatcher(None, a, b).ratio()` (tanpa junk; autojunk hanya untuk b >= 200).
pub fn ratio(a: &str, b: &str) -> f64 {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let (la, lb) = (a.len(), b.len());
    let mut b2j: HashMap<char, Vec<usize>> = HashMap::new();
    for (j, c) in b.iter().enumerate() {
        b2j.entry(*c).or_default().push(j);
    }
    if lb >= 200 {
        let ntest = lb / 100 + 1;
        b2j.retain(|_, v| v.len() <= ntest);
    }
    let longest = |alo: usize, ahi: usize, blo: usize, bhi: usize| -> (usize, usize, usize) {
        let (mut besti, mut bestj, mut bestsize) = (alo, blo, 0usize);
        let mut j2len: HashMap<usize, usize> = HashMap::new();
        for (i, ai) in a.iter().enumerate().take(ahi).skip(alo) {
            let mut baru: HashMap<usize, usize> = HashMap::new();
            if let Some(js) = b2j.get(ai) {
                for &j in js {
                    if j < blo {
                        continue;
                    }
                    if j >= bhi {
                        break;
                    }
                    let k = j
                        .checked_sub(1)
                        .and_then(|p| j2len.get(&p))
                        .copied()
                        .unwrap_or(0)
                        + 1;
                    baru.insert(j, k);
                    if k > bestsize {
                        besti = i + 1 - k;
                        bestj = j + 1 - k;
                        bestsize = k;
                    }
                }
            }
            j2len = baru;
        }
        while besti > alo && bestj > blo && a[besti - 1] == b[bestj - 1] {
            besti -= 1;
            bestj -= 1;
            bestsize += 1;
        }
        while besti + bestsize < ahi
            && bestj + bestsize < bhi
            && a[besti + bestsize] == b[bestj + bestsize]
        {
            bestsize += 1;
        }
        (besti, bestj, bestsize)
    };
    let mut queue = vec![(0, la, 0, lb)];
    let mut matches = 0usize;
    while let Some((alo, ahi, blo, bhi)) = queue.pop() {
        let (i, j, k) = longest(alo, ahi, blo, bhi);
        if k > 0 {
            matches += k;
            if alo < i && blo < j {
                queue.push((alo, i, blo, j));
            }
            if i + k < ahi && j + k < bhi {
                queue.push((i + k, ahi, j + k, bhi));
            }
        }
    }
    let total = la + lb;
    if total > 0 {
        2.0 * matches as f64 / total as f64
    } else {
        1.0
    }
}

fn cocok_kata(t: &str, f: &FiturToko) -> f64 {
    if f.semua.contains(t) {
        return 1.0;
    }
    let lt = plen(t);
    if lt >= 4 && f.gabung.iter().any(|g| g.contains(t)) {
        return 1.0;
    }
    if lt >= 5 {
        let mut best: f64 = 0.0;
        let t0 = t.chars().next();
        for s in &f.semua {
            if plen(s) >= 4 && s.chars().next() == t0 {
                if t.contains(s.as_str()) {
                    best = best.max(0.6);
                }
                if ratio(t, s) >= 0.8 {
                    best = best.max(0.9);
                }
            }
        }
        return best;
    }
    0.0
}

pub fn skor(kata: &[String], angka: &[String], f: &FiturToko) -> f64 {
    if kata.is_empty() {
        return 0.0;
    }
    let mut nilai: Vec<f64> = kata.iter().map(|t| cocok_kata(t, f)).collect();
    for i in 0..kata.len().saturating_sub(1) {
        if nilai[i] < 1.0 || nilai[i + 1] < 1.0 {
            let bi = format!("{}{}", kata[i], kata[i + 1]);
            if f.semua.contains(&bi) || f.gabung.iter().any(|g| g.contains(&bi)) {
                nilai[i] = 1.0;
                nilai[i + 1] = 1.0;
            }
        }
    }
    let presisi = nilai.iter().sum::<f64>() / kata.len() as f64;
    if presisi == 0.0 {
        return 0.0;
    }
    let gab = kata.concat();
    let mut recall: f64 = 0.0;
    for nt in &f.nama_toks {
        if !nt.is_empty() {
            let hit = nt
                .iter()
                .filter(|t| kata.contains(t) || (plen(t) >= 4 && gab.contains(t.as_str())))
                .count();
            recall = recall.max(hit as f64 / nt.len() as f64);
        }
    }
    let mut s = 0.7 * presisi + 0.3 * recall;
    let a: HashSet<&String> = angka.iter().collect();
    let irisan = a.iter().any(|x| f.angka.contains(*x));
    if irisan {
        s += 0.05;
    } else if !f.angka.is_empty() {
        s -= 0.05;
    }
    if !f.kode_lama.is_empty() && a.contains(&f.kode_lama) {
        s += 0.05;
    }
    s.clamp(0.0, 1.0)
}

pub fn bisa_cocok(kata: &[String], f: &FiturToko) -> bool {
    kata.iter().any(|t| {
        f.prefix.contains(&awal(t, 3))
            || (plen(t) >= 4 && f.gabung.iter().any(|g| g.contains(t.as_str())))
    })
}

/// Python `round(x, 3)` (pembulatan nilai desimal persis).
pub fn round3(x: f64) -> f64 {
    format!("{x:.3}").parse().unwrap_or(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token() {
        let (k, a) = tokens("3.14 PB Raya Manukan Wetan 2 2024.pdf");
        assert_eq!(k, vec!["manukan", "wetan"]);
        assert_eq!(a, vec!["2"]);
        assert_eq!(
            tokens("Gatsu12"),
            (
                vec!["gatot".to_string(), "subroto".to_string()],
                vec!["12".to_string()]
            )
        );
    }

    #[test]
    fn difflib() {
        assert!((ratio("gedek", "gedeg") - 0.8).abs() < 1e-12);
        assert!((ratio("abcd", "bcda") - 0.75).abs() < 1e-12);
        assert_eq!(ratio("", ""), 1.0);
    }
}

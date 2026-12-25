//! Port `core/pemetaan.py` + `core/ingatan.py` (CSV pemetaan + ingatan otomatis).
//! `normalisasi_sumber` dan `baca` sama dengan crate yang lulus gate (pemetaan-rs, ingatan-rs).

use crate::pyutil::{DictRow, baca_utf8_sig, csv_append, dict_reader, plen, strip};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;

const AWALAN_SINGKAT: &str = "G:\\...\\Store Development SBY\\";
const SAMBUNGAN_RUSAK: &str = "legalitas10. PBB\\";
pub const KOLOM_INGATAN: [&str; 7] = [
    "waktu", "kode", "toko", "bagian", "kind", "sumber", "tujuan",
];
pub const HASIL_DIINGAT: [&str; 3] = ["copied", "replaced", "skip (sudah ada)"];

#[derive(Clone, Debug, Default)]
pub struct BarisPemetaan {
    pub kode: String,
    pub toko: String,
    pub bagian: String,
    pub sumber_raw: String,
    pub sumber: Vec<String>,
    pub dasar: String,
    pub status: String,
    pub catatan: String,
    pub copy: bool,
    pub tujuan: String,
    pub baris: usize,
    pub asal: String,
}

impl BarisPemetaan {
    pub fn lepas(&self) -> bool {
        self.bagian.to_lowercase().contains("file lepas")
    }
}

/// kode -> baris, urutan kode seperti dict Python (urutan sisip).
pub type Pemetaan = indexmap::IndexMap<String, Vec<BarisPemetaan>>;

pub fn normalisasi_sumber(raw: &str, basis_g: &str) -> Vec<String> {
    let mut out = Vec::new();
    let basis = format!("{}\\", basis_g.trim_end_matches('\\'));
    let basis_lower = basis.to_lowercase();
    let basis_len = plen(&basis);
    for (i, bagian) in raw.split(" | ").enumerate() {
        let mut p = strip(bagian).to_string();
        if p.is_empty() || p.starts_with('(') || p == "-" {
            continue;
        }
        if let Some(ix) = p.find(SAMBUNGAN_RUSAK) {
            p = p[ix + "legalitas".len()..].to_string();
        }
        if let Some(sisa) = p.strip_prefix(AWALAN_SINGKAT) {
            p = sisa.to_string();
        } else if p.to_lowercase().starts_with(&basis_lower) {
            p = p.chars().skip(basis_len).collect();
        } else if plen(&p) > 2 && p.chars().nth(1) == Some(':') {
            continue;
        }
        if i > 0 && !p.starts_with("3. PSM") {
            p = format!("3. PSM\\{p}");
        }
        out.push(p.trim_matches('\\').to_string());
    }
    out
}

fn ambil<'a>(r: &'a DictRow, k: &str) -> &'a str {
    r.get(k).map(String::as_str).unwrap_or("")
}

pub fn load_pemetaan(path: &str, basis_g: &str) -> Result<Pemetaan, String> {
    let mut hasil = Pemetaan::new();
    if path.is_empty() || !Path::new(path).is_file() {
        return Ok(hasil);
    }
    let teks = baca_utf8_sig(path)?;
    for (i, r) in dict_reader(&teks)?.iter().enumerate() {
        let kode = strip(ambil(r, "Kode")).to_string();
        if kode.is_empty() {
            continue;
        }
        let raw = ambil(r, "Sumber di Drive G (copy utuh)");
        let b = BarisPemetaan {
            kode: kode.clone(),
            toko: strip(ambil(r, "Nama folder toko (tujuan)")).into(),
            bagian: strip(ambil(r, "Bagian / folder dalam toko")).into(),
            sumber_raw: raw.into(),
            sumber: normalisasi_sumber(raw, basis_g),
            dasar: strip(ambil(r, "Dasar jenis/tahun")).into(),
            status: strip(ambil(r, "Status")).into(),
            catatan: strip(ambil(r, "Catatan")).into(),
            copy: strip(ambil(r, "Copy?")).to_uppercase() == "YA",
            tujuan: strip(ambil(r, "Nama folder tujuan (final)")).into(),
            baris: i + 2,
            asal: "CSV".into(),
        };
        hasil.entry(kode).or_default().push(b);
    }
    Ok(hasil)
}

/// (path huruf kecil, lepas) -> kode toko yang memakai path itu (baris Copy?=YA).
pub fn pemilik_path(p: &Pemetaan) -> HashMap<(String, bool), BTreeSet<String>> {
    let mut out: HashMap<(String, bool), BTreeSet<String>> = HashMap::new();
    for (kode, rows) in p {
        for b in rows.iter().filter(|b| b.copy) {
            for s in &b.sumber {
                out.entry((s.to_lowercase(), b.lepas()))
                    .or_default()
                    .insert(kode.clone());
            }
        }
    }
    out
}

// ------------------------------------------------------------------ ingatan

/// kode -> baris terbaru per (sumber, kind).
pub fn baca_ingatan(path: &str) -> Result<indexmap::IndexMap<String, Vec<DictRow>>, String> {
    let mut out: indexmap::IndexMap<String, Vec<DictRow>> = indexmap::IndexMap::new();
    if path.is_empty() || !Path::new(path).is_file() {
        return Ok(out);
    }
    let teks = baca_utf8_sig(path)?;
    let mut akhir: indexmap::IndexMap<(String, String, String), DictRow> =
        indexmap::IndexMap::new();
    for mut r in dict_reader(&teks)? {
        let kode = strip(ambil(&r, "kode")).to_string();
        let src = strip(ambil(&r, "sumber")).trim_matches('\\').to_string();
        if kode.is_empty() || src.is_empty() || strip(ambil(&r, "tujuan")).is_empty() {
            continue;
        }
        let kind = strip(ambil(&r, "kind")).to_string();
        let kunci = (kode, src.to_lowercase(), kind);
        r.insert("sumber".into(), src);
        akhir.insert(kunci, r);
    }
    for ((kode, _, _), r) in akhir {
        out.entry(kode).or_default().push(r);
    }
    Ok(out)
}

pub fn ke_pemetaan(rows: indexmap::IndexMap<String, Vec<DictRow>>) -> Pemetaan {
    let mut out = Pemetaan::new();
    for (kode, lst) in rows {
        for r in lst {
            let lepas = ambil(&r, "kind") == "lepas";
            let sumber = ambil(&r, "sumber").to_string();
            out.entry(kode.clone()).or_default().push(BarisPemetaan {
                kode: kode.clone(),
                toko: ambil(&r, "toko").into(),
                bagian: format!(
                    "{}{}",
                    ambil(&r, "bagian"),
                    if lepas { " (file lepas)" } else { "" }
                ),
                sumber_raw: sumber.clone(),
                sumber: vec![sumber],
                status: "OK".into(),
                catatan: strip(&format!("dicopy {}", ambil(&r, "waktu"))).to_string(),
                copy: true,
                tujuan: strip(ambil(&r, "tujuan")).into(),
                asal: "INGATAN".into(),
                ..Default::default()
            });
        }
    }
    out
}

/// Ingatan menang atas CSV untuk sumber yang sama.
pub fn gabung(pem: Pemetaan, ingat: Pemetaan) -> Pemetaan {
    let mut hasil = pem;
    for (kode, rows) in ingat {
        let kunci: std::collections::HashSet<(String, bool)> = rows
            .iter()
            .flat_map(|b| b.sumber.iter().map(move |s| (s.to_lowercase(), b.lepas())))
            .collect();
        let mut lama = Vec::new();
        for b in hasil.get(&kode).cloned().unwrap_or_default() {
            let sisa: Vec<String> = b
                .sumber
                .iter()
                .filter(|s| !kunci.contains(&(s.to_lowercase(), b.lepas())))
                .cloned()
                .collect();
            if !b.sumber.is_empty() && sisa.is_empty() {
                continue;
            }
            let mut b = b;
            b.sumber = sisa;
            lama.push(b);
        }
        lama.extend(rows);
        hasil.insert(kode, lama);
    }
    hasil
}

pub fn muat_pengetahuan(
    csv_path: &str,
    ingatan_path: &str,
    basis_g: &str,
) -> Result<Pemetaan, String> {
    Ok(gabung(
        load_pemetaan(csv_path, basis_g)?,
        ke_pemetaan(baca_ingatan(ingatan_path)?),
    ))
}

/// Tambah baris {kode, toko, bagian, kind, sumber, tujuan}. -> jumlah yang ditulis.
pub fn catat(path: &str, baris: &[[String; 6]]) -> std::io::Result<usize> {
    if baris.is_empty() {
        return Ok(0);
    }
    if let Some(d) = Path::new(path).parent() {
        std::fs::create_dir_all(d)?;
    }
    let waktu = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
    let rows: Vec<Vec<String>> = baris
        .iter()
        .map(|b| {
            std::iter::once(waktu.clone())
                .chain(b.iter().cloned())
                .collect()
        })
        .collect();
    let header: Vec<String> = KOLOM_INGATAN.iter().map(|s| s.to_string()).collect();
    csv_append(path, Some(&header), &rows)?;
    Ok(baris.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalisasi() {
        let b = "G:\\Shared drives\\Store Development SBY";
        assert_eq!(
            normalisasi_sumber("G:\\Shared drives\\Store Development SBY\\A\\B | x.pdf", b),
            vec!["A\\B", "3. PSM\\x.pdf"]
        );
        assert_eq!(
            normalisasi_sumber("x\\legalitas10. PBB\\PBB 2025", "G:\\X"),
            vec!["10. PBB\\PBB 2025"]
        );
        assert!(normalisasi_sumber("D:\\lain\\file.pdf", "G:\\X").is_empty());
    }
}

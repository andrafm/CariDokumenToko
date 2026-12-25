//! Port `core/sinkron.py`: MODE SINKRON - hanya laporan, TIDAK copy apa pun.

use crate::finder::{Finder, LEPAS_RE, LUAR_CABANG, fcari, file_legalitas};
use crate::pyutil::{basename, join, json_python, tulis_atomik};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

const ABAIKAN: [&str; 2] = ["desktop.ini", "thumbs.db"];
pub const KOLOM: [&str; 12] = [
    "status",
    "baru_di_g",
    "kode",
    "toko",
    "bagian",
    "jumlah_file",
    "belum_di_d",
    "versi_beda",
    "yakin",
    "usulan_tujuan",
    "sumber",
    "catatan",
];
pub const PERLU: [&str; 5] = [
    "BELUM DI D",
    "SEBAGIAN DI D",
    "ADA VERSI BEDA",
    "FOLDER TOKO BELUM ADA",
    "TANPA TOKO",
];
static KODE_DIR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d{7})[.\s]").expect("regex"));

fn urut(s: &str) -> usize {
    PERLU
        .iter()
        .chain(["SUDAH DI D", "LUAR CABANG", "KOSONG"].iter())
        .position(|x| *x == s)
        .unwrap_or(99)
}

#[derive(Clone, Debug, Default)]
pub struct BarisSinkron {
    pub status: String,
    pub kode: String,
    pub toko: String,
    pub bagian: String,
    pub rel: String,
    pub kind: String,
    pub usulan_tujuan: String,
    pub jumlah_file: usize,
    pub belum_di_d: usize,
    pub versi_beda: usize,
    pub baru_di_g: usize,
    pub yakin: String,
    pub catatan: Vec<String>,
}

impl BarisSinkron {
    pub fn perlu_tindakan(&self) -> bool {
        PERLU.contains(&self.status.as_str()) || self.baru_di_g > 0
    }
    pub fn row(&self) -> Vec<String> {
        vec![
            self.status.clone(),
            self.baru_di_g.to_string(),
            self.kode.clone(),
            self.toko.clone(),
            self.bagian.clone(),
            self.jumlah_file.to_string(),
            self.belum_di_d.to_string(),
            self.versi_beda.to_string(),
            self.yakin.clone(),
            self.usulan_tujuan.clone(),
            self.rel.clone(),
            self.catatan.join(" | "),
        ]
    }
}

#[derive(Clone, Debug, Default)]
pub struct HasilSinkron {
    pub baris: Vec<BarisSinkron>,
    pub waktu: chrono::NaiveDateTime,
    pub snapshot_lama: Option<String>,
    pub files: HashSet<String>,
    pub path_csv: String,
}

impl HasilSinkron {
    pub fn file_g(&self) -> usize {
        self.files.len()
    }
    pub fn ringkas(&self) -> indexmap::IndexMap<String, usize> {
        let mut out = indexmap::IndexMap::new();
        for b in &self.baris {
            *out.entry(b.status.clone()).or_insert(0) += 1;
        }
        out.insert(
            "BARU DI G (unit)".into(),
            self.baris.iter().filter(|b| b.baru_di_g > 0).count(),
        );
        out
    }
}

/// Isi folder toko di tujuan (D), dibaca sekali per toko. Hanya membaca.
struct FolderTujuan {
    folder: HashMap<String, String>,
    isi: HashMap<String, HashMap<String, HashSet<u64>>>,
}

impl FolderTujuan {
    fn new(root: &str) -> Self {
        let mut folder = HashMap::new();
        if let Ok(it) = std::fs::read_dir(root) {
            for e in it.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if let Some(m) = KODE_DIR.captures(&n)
                    && e.path().is_dir()
                {
                    folder
                        .entry(m[1].to_string())
                        .or_insert_with(|| e.path().to_string_lossy().into_owned());
                }
            }
        }
        FolderTujuan {
            folder,
            isi: HashMap::new(),
        }
    }

    fn isi(&mut self, kode: &str) -> Option<&HashMap<String, HashSet<u64>>> {
        let p = self.folder.get(kode)?.clone();
        if !self.isi.contains_key(kode) {
            let mut d: HashMap<String, HashSet<u64>> = HashMap::new();
            let mut stack = vec![std::path::PathBuf::from(&p)];
            while let Some(dir) = stack.pop() {
                let Ok(it) = std::fs::read_dir(&dir) else {
                    continue;
                };
                for e in it.flatten() {
                    let path = e.path();
                    if path.is_dir() {
                        stack.push(path);
                        continue;
                    }
                    let f = e.file_name().to_string_lossy().into_owned();
                    if ABAIKAN.contains(&f.to_lowercase().as_str()) || f.ends_with(".cdt_partial") {
                        continue;
                    }
                    let set = d.entry(f.to_lowercase()).or_default();
                    if let Ok(m) = std::fs::metadata(&path) {
                        set.insert(m.len());
                    }
                }
            }
            self.isi.insert(kode.to_string(), d);
        }
        self.isi.get(kode)
    }
}

fn file_unit(f: &Finder, rel: &str, kind: &str) -> Vec<String> {
    match kind {
        "file" => vec![rel.to_string()],
        "lepas" => match f.g.get(rel) {
            Some(n) => n
                .files
                .iter()
                .filter(|x| fcari(&LEPAS_RE, x))
                .map(|x| format!("{}\\{x}", n.rel))
                .collect(),
            None => Vec::new(),
        },
        _ => file_legalitas(&f.g, rel),
    }
}

/// (kode toko, yakin, catatan).
fn pemilik(f: &mut Finder, i: usize, rel: &str, kind: &str) -> (Vec<String>, String, Vec<String>) {
    if let Some(own) = f.pemilik.get(&(rel.to_lowercase(), kind == "lepas"))
        && !own.is_empty()
    {
        return (own.iter().cloned().collect(), "CSV".into(), Vec::new());
    }
    let min_skor = f.min_skor;
    let sc = &f.hitung_skor()[i];
    if sc.is_empty() {
        return (Vec::new(), String::new(), Vec::new());
    }
    let best = sc.values().copied().fold(f64::MIN, f64::max);
    if best < min_skor {
        return (
            Vec::new(),
            String::new(),
            vec![format!("skor tertinggi {best:.2} terlalu rendah")],
        );
    }
    let mut top: Vec<(String, f64)> = sc
        .iter()
        .filter(|(_, v)| **v >= best - 0.02)
        .map(|(k, v)| (k.clone(), *v))
        .collect();
    top.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let top: Vec<String> = top.into_iter().map(|x| x.0).collect();
    if top.len() == 1 && best >= 0.9 {
        return (top, format!("YAKIN {best:.2}"), Vec::new());
    }
    let mut cat = vec![format!("RAGU skor {best:.2}")];
    if top.len() > 1 {
        cat.push(format!("kembar: {}", top.join(", ")));
    }
    (
        top.into_iter().take(1).collect(),
        format!("RAGU {best:.2}"),
        cat,
    )
}

pub fn baca_snapshot(path: &str) -> (Option<HashSet<String>>, Option<String>) {
    let Ok(t) = std::fs::read_to_string(path) else {
        return (None, None);
    };
    let Ok(d) = serde_json::from_str::<serde_json::Value>(&t) else {
        return (None, None);
    };
    let Some(files) = d.get("files").and_then(|f| f.as_array()) else {
        return (None, None);
    };
    let set = files
        .iter()
        .filter_map(|x| x.as_str().map(String::from))
        .collect();
    (
        Some(set),
        d.get("waktu").and_then(|w| w.as_str()).map(String::from),
    )
}

pub fn simpan_snapshot(
    path: &str,
    files: &HashSet<String>,
    waktu: &chrono::NaiveDateTime,
) -> std::io::Result<()> {
    let mut v: Vec<&String> = files.iter().collect();
    v.sort();
    let data =
        serde_json::json!({"waktu": waktu.format("%Y-%m-%dT%H:%M:%S").to_string(), "files": v});
    tulis_atomik(path, &json_python(&data, None))
}

/// Bandingkan G dengan folder tujuan. Tidak menulis apa pun.
pub fn sinkron(
    finder: &mut Finder,
    tujuan_root: &str,
    snapshot_path: Option<&str>,
    cek_ukuran: bool,
    progress: &mut dyn FnMut(usize, usize),
) -> HasilSinkron {
    let waktu = chrono::Local::now().naive_local();
    let (lama, waktu_lama) = match snapshot_path {
        Some(p) => baca_snapshot(p),
        None => (None, None),
    };
    let mut tujuan = FolderTujuan::new(tujuan_root);
    let units = finder.units().to_vec();
    let mut semua_file: HashSet<String> = HashSet::new();
    let mut out: Vec<BarisSinkron> = Vec::new();
    for (i, u) in units.iter().enumerate() {
        if i % 50 == 0 {
            progress(i, units.len());
        }
        let files: Vec<String> = file_unit(finder, &u.rel, &u.kind)
            .into_iter()
            .filter(|f| !ABAIKAN.contains(&basename(f).to_lowercase().as_str()))
            .collect();
        semua_file.extend(files.iter().map(|f| f.to_lowercase()));
        let baru = match &lama {
            Some(l) => files
                .iter()
                .filter(|f| !l.contains(&f.to_lowercase()))
                .count(),
            None => 0,
        };
        if !u.luar.is_empty() {
            out.push(BarisSinkron {
                status: "LUAR CABANG".into(),
                bagian: u.bagian.clone(),
                rel: u.rel.clone(),
                kind: u.kind.clone(),
                usulan_tujuan: u.tujuan.clone(),
                jumlah_file: files.len(),
                baru_di_g: baru,
                catatan: vec![format!("kata {} di nama", u.luar)],
                ..Default::default()
            });
            continue;
        }
        let (kode, yakin, mut cat) = pemilik(finder, i, &u.rel, &u.kind);
        cat.extend(u.cek.iter().cloned());
        if files.is_empty() {
            out.push(BarisSinkron {
                status: "KOSONG".into(),
                kode: kode.first().cloned().unwrap_or_default(),
                bagian: u.bagian.clone(),
                rel: u.rel.clone(),
                kind: u.kind.clone(),
                usulan_tujuan: u.tujuan.clone(),
                yakin,
                catatan: cat,
                ..Default::default()
            });
            continue;
        }
        let daftar = if kode.is_empty() {
            vec![String::new()]
        } else {
            kode
        };
        for kd in daftar {
            let toko = finder
                .stores
                .get(&kd)
                .map(|s| s.nama_folder())
                .unwrap_or_default();
            let mut b = BarisSinkron {
                kode: kd.clone(),
                toko,
                bagian: u.bagian.clone(),
                rel: u.rel.clone(),
                kind: u.kind.clone(),
                usulan_tujuan: u.tujuan.clone(),
                jumlah_file: files.len(),
                baru_di_g: baru,
                yakin: yakin.clone(),
                catatan: cat.clone(),
                ..Default::default()
            };
            if u.sumber == "CLOSING" {
                b.catatan.insert(0, "folder Closing".into());
            }
            if kd.is_empty() {
                b.status = "TANPA TOKO".into();
                b.belum_di_d = files.len();
            } else {
                match tujuan.isi(&kd) {
                    None => {
                        b.status = "FOLDER TOKO BELUM ADA".into();
                        b.belum_di_d = files.len();
                    }
                    Some(isi) => {
                        for f in &files {
                            match isi.get(&basename(f).to_lowercase()) {
                                None => b.belum_di_d += 1,
                                Some(uk) if cek_ukuran => {
                                    if let Ok(m) = std::fs::metadata(finder.g.full(f))
                                        && !uk.contains(&m.len())
                                    {
                                        b.versi_beda += 1;
                                    }
                                }
                                _ => {}
                            }
                        }
                        b.status = if b.belum_di_d == files.len() {
                            "BELUM DI D"
                        } else if b.belum_di_d > 0 {
                            "SEBAGIAN DI D"
                        } else if b.versi_beda > 0 {
                            "ADA VERSI BEDA"
                        } else {
                            "SUDAH DI D"
                        }
                        .into();
                        if b.versi_beda > 0 && b.status != "ADA VERSI BEDA" {
                            b.catatan
                                .insert(0, format!("{} file versi beda", b.versi_beda));
                        }
                    }
                }
            }
            out.push(b);
        }
    }
    let mut out = rapikan(out);
    out.sort_by(|a, b| {
        let ka = (
            !a.perlu_tindakan(),
            urut(&a.status),
            if a.kode.is_empty() {
                "9999999"
            } else {
                &a.kode
            },
            &a.bagian,
            &a.rel,
        );
        let kb = (
            !b.perlu_tindakan(),
            urut(&b.status),
            if b.kode.is_empty() {
                "9999999"
            } else {
                &b.kode
            },
            &b.bagian,
            &b.rel,
        );
        ka.cmp(&kb)
    });
    HasilSinkron {
        baris: out,
        waktu,
        snapshot_lama: waktu_lama,
        files: semua_file,
        path_csv: String::new(),
    }
}

/// Wilayah luar cabang ditandai; file lepas TANPA TOKO satu folder digabung 1 baris.
fn rapikan(rows: Vec<BarisSinkron>) -> Vec<BarisSinkron> {
    let mut out: Vec<BarisSinkron> = Vec::new();
    let mut grup: indexmap::IndexMap<String, usize> = indexmap::IndexMap::new();
    for mut b in rows {
        if b.rel.split('\\').any(|s| LUAR_CABANG.is_match(s)) {
            b.status = "LUAR CABANG".into();
            out.push(b);
        } else if b.status == "TANPA TOKO" && b.kind == "file" {
            let folder = b
                .rel
                .rsplit_once('\\')
                .map(|x| x.0.to_string())
                .unwrap_or_else(|| b.rel.clone());
            let ix = match grup.get(&folder) {
                Some(i) => *i,
                None => {
                    out.push(BarisSinkron {
                        status: "TANPA TOKO".into(),
                        bagian: b.bagian.clone(),
                        rel: folder.clone(),
                        kind: "folder".into(),
                        usulan_tujuan: b.usulan_tujuan.clone(),
                        catatan: vec!["file lepas tanpa toko di folder ini".into()],
                        ..Default::default()
                    });
                    grup.insert(folder, out.len() - 1);
                    out.len() - 1
                }
            };
            let g = &mut out[ix];
            g.jumlah_file += b.jumlah_file;
            g.belum_di_d += b.belum_di_d;
            g.baru_di_g += b.baru_di_g;
        } else {
            out.push(b);
        }
    }
    for ix in grup.values() {
        let g = &mut out[*ix];
        if g.jumlah_file > 1 {
            g.catatan[0] = format!("{} file lepas tanpa toko di folder ini", g.jumlah_file);
        }
    }
    out
}

pub fn tulis_laporan(h: &mut HasilSinkron, log_dir: &str) -> std::io::Result<String> {
    std::fs::create_dir_all(log_dir)?;
    let p = join(
        log_dir,
        &format!("sinkron_{}.csv", h.waktu.format("%Y-%m-%d_%H%M")),
    );
    let mut s = String::from("\u{feff}");
    s.push_str(&crate::pyutil::csv_line(
        &KOLOM.iter().map(|x| x.to_string()).collect::<Vec<_>>(),
    ));
    for b in h.baris.iter().filter(|b| b.status != "KOSONG") {
        s.push_str(&crate::pyutil::csv_line(&b.row()));
    }
    std::fs::write(&p, s)?;
    h.path_csv = p.clone();
    Ok(p)
}

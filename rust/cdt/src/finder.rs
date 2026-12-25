//! Port `core/finder.py`: mesin cari dokumen toko di G (BACA SAJA).

use crate::excel_reader::Store;
use crate::g_index::{GIndex, Node, join};
use crate::matcher::{BULAN, FiturToko, bisa_cocok, fitur_toko, round3, skor, tokens_path};
use crate::pemetaan::{Pemetaan, pemilik_path};
use crate::periode::{LEWATI_FILE, PenentuPeriode, RENOV_FILE};
use crate::pyutil::{rapikan_spasi, strip};
use fancy_regex::Regex as FRegex;
use indexmap::IndexMap;
use regex::Regex;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::LazyLock;

pub const SIMBIS: &str = "4. SIMBIS\\SIMBIS";
pub fn akar_simbis() -> [(String, &'static str, &'static str); 4] {
    [
        (
            format!("{SIMBIS}\\2. Rekontrak&Rentermin\\Surabaya"),
            "REKONTRAK",
            "",
        ),
        (format!("{SIMBIS}\\1. New Store"), "NEW STORE", "TOKO BARU"),
        (
            format!("{SIMBIS}\\3. Closing\\Surabaya"),
            "CLOSING",
            "CLOSING",
        ),
        (
            format!("{SIMBIS}\\4. Project - Renovasi"),
            "RENOVASI",
            "RENOVASI",
        ),
    ]
}
pub fn akar_tp() -> String {
    format!("{SIMBIS}\\5. Project Tax planing\\Tax Planing\\Tahap 2")
}
pub const AKAR_PSM: &str = "3. PSM";
pub const AKAR_SHM: &str = "8. SHM";
pub const AKAR_PBB: &str = "10. PBB";
pub const TEMPLATE_CEK: &str =
    "TEMPLATE: hanya Excel, tidak ada PDF = belum approve (tidak dicentang)";

fn re(p: &str) -> Regex {
    Regex::new(p).expect("regex")
}
fn fre(p: &str) -> FRegex {
    FRegex::new(p).expect("regex")
}

static PBB_BUKTI_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)tagihan|bukti|kwitansi|kuitansi|validasi"));
static PBB_RENTANG_RE: LazyLock<FRegex> =
    LazyLock::new(|| fre(r"(?<!\d)(20\d\d)\s*[-–]\s*(20\d\d)(?!\d)"));
static PBB_TAHUN_RE: LazyLock<FRegex> = LazyLock::new(|| fre(r"(?<!\d)(20\d\d)(?!\d)"));
static PBB_RENTANG_NAMA_RE: LazyLock<Regex> = LazyLock::new(|| re(r"PBB 20\d\d-20\d\d"));
pub static LEPAS_RE: LazyLock<FRegex> = LazyLock::new(|| {
    fre(r"(?i)(?<![a-z])(KTP|NPWP|REK|Rekening|SHM|IMB|KSK|Akta|KK|Doc PB|Legalitas)(?![a-z])")
});
static LEGAL_DIR_RE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)legalitas|^legal\b"));
pub static SIMBIS_DIR_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)simbis|renewal|rekontrak|retermin|rentermin"));
static TAHUN_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^(20\d\d)(\s*-\s*\d{1,2})?$"));
static BULAN_RE: LazyLock<Regex> = LazyLock::new(|| {
    let mut b: Vec<&str> = BULAN.to_vec();
    b.sort_by_key(|s| std::cmp::Reverse(s.len()));
    re(&format!(
        r"(?i)^(\d{{1,2}}\s*[.\-]?\s*)?({})\.?(\s+20\d\d)?$",
        b.join("|")
    ))
});
static WADAH_LAIN: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)^(simbis done|surabaya|sby|berkas pembayaran pbb.*|proyek percepatan.*|pending)$")
});
pub static LUAR_CABANG: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)^(kaltim|kalimantan|samarinda|smd|balikpapan)$"));
static LUAR_CABANG_KATA: LazyLock<FRegex> = LazyLock::new(|| {
    fre(
        r"(?i)(?<![a-z])(kaltim|samarinda|smd|balikpapan|bontang|tenggarong|teluk\s*l[aeu]r[ou]ng)(?![a-z])",
    )
});
pub static NAMA_TIDAK_VALID: LazyLock<Regex> = LazyLock::new(|| re(r#"[<>:"/\\|?*]"#));
static PSM_KOTA_ANGKA: LazyLock<Regex> = LazyLock::new(|| re(r"^\d+\."));
static TAHUN_DI_NAMA: LazyLock<Regex> = LazyLock::new(|| re(r"(20\d\d)"));
static TAHUN_SEG_REL: LazyLock<Regex> = LazyLock::new(|| re(r"\\(20\d\d)(?:-\d\d)?\\"));
static PBB_SRC_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^10\. PBB\\PBB (20\d\d)\\"));
static PBB_GANTI_RE: LazyLock<Regex> = LazyLock::new(|| re(r"PBB 20\d\d(-20\d\d)?"));
const JENIS_KATA: [(&str, &str); 7] = [
    ("retermin", "RETERMIN"),
    ("rentermin", "RETERMIN"),
    ("rekontrak", "REKONTRAK"),
    ("replace", "REPLACE"),
    ("rplc", "REPLACE"),
    ("toko baru", "TOKO BARU"),
    ("new store", "TOKO BARU"),
];

pub fn fcari(re: &FRegex, t: &str) -> bool {
    re.is_match(t).unwrap_or(false)
}

fn jenis_seg(nama: &str) -> Option<&'static str> {
    match nama {
        "rekontrak" => Some("REKONTRAK"),
        "retermin" | "rentermin" => Some("RETERMIN"),
        "replace" => Some("REPLACE"),
        _ => None,
    }
}

fn urut_bagian(b: &str) -> u8 {
    match b {
        "LEGALITAS" => 0,
        "PSM" => 1,
        "SIMBIS" => 2,
        "PBB" => 3,
        _ => 9,
    }
}

/// '2026' atau rentang '2018-2026' dari nama file tagihan/bukti bayar + tahun folder PBB <tahun>.
pub fn tahun_pbb(files: &[String], tahun_bayar: &str) -> String {
    let akhir: i32 = tahun_bayar.parse().unwrap_or(0);
    let mut th: BTreeSet<i32> = BTreeSet::from([akhir]);
    for f in files {
        let nama = f.rsplit('\\').next().unwrap_or(f);
        if !PBB_BUKTI_RE.is_match(nama) {
            continue;
        }
        for c in PBB_RENTANG_RE.captures_iter(nama).flatten() {
            let g = |i: usize| {
                c.get(i)
                    .map(|x| x.as_str())
                    .unwrap_or("")
                    .parse::<i32>()
                    .unwrap_or(0)
            };
            let (a, b) = (g(1), g(2));
            th.extend(a..=b);
        }
        for c in PBB_TAHUN_RE.captures_iter(nama).flatten() {
            th.insert(
                c.get(1)
                    .map(|x| x.as_str())
                    .unwrap_or("")
                    .parse()
                    .unwrap_or(0),
            );
        }
    }
    let min = th
        .into_iter()
        .filter(|y| (2000..=akhir).contains(y))
        .min()
        .unwrap_or(akhir);
    if min == akhir {
        akhir.to_string()
    } else {
        format!("{min}-{akhir}")
    }
}

/// Kata luar cabang di path, '' bila tidak ada.
pub fn luar_cabang(rel: &str) -> String {
    match LUAR_CABANG_KATA.captures(rel) {
        Ok(Some(c)) => c.get(1).map(|x| x.as_str()).unwrap_or("").to_uppercase(),
        _ => String::new(),
    }
}

pub fn wadah(nama: &str) -> bool {
    let n = strip(nama);
    TAHUN_RE.is_match(n)
        || BULAN_RE.is_match(n)
        || jenis_seg(&n.to_lowercase()).is_some()
        || WADAH_LAIN.is_match(n)
}

/// (kata, angka, nama) unit: skor sama untuk unit yang namanya sama.
type KunciSkor = (Vec<String>, Vec<String>, String);

#[derive(Clone, Debug, Default)]
pub struct Unit {
    pub rel: String,
    pub kind: String,
    pub bagian: String,
    pub sumber: String,
    pub segs: Vec<String>,
    pub tahun: String,
    pub jenis: String,
    pub tujuan: String,
    pub cek: Vec<String>,
    pub jumlah_file: usize,
    pub dasar_jenis: String,
    pub template: bool,
    pub luar: String,
}

/// File folder LEGALITAS (folder di 8. SHM: subfolder SIMBIS tidak ikut).
pub fn file_legalitas(g: &GIndex, rel: &str) -> Vec<String> {
    if !rel
        .to_lowercase()
        .starts_with(&format!("{}\\", AKAR_SHM.to_lowercase()))
    {
        return g.files_recursive(rel);
    }
    let Some(n) = g.get(rel) else {
        return Vec::new();
    };
    let mut out: Vec<String> = n.files.iter().map(|f| join(&n.rel, f)).collect();
    for c in g.children(&n.rel) {
        if !SIMBIS_DIR_RE.is_match(c.name()) {
            out.extend(g.files_recursive(&c.rel));
        }
    }
    out
}

pub fn tanpa_pdf(files: &[String]) -> bool {
    let nyata: Vec<&String> = files
        .iter()
        .filter(|f| {
            !matches!(
                f.rsplit('\\').next().unwrap_or(f).to_lowercase().as_str(),
                "desktop.ini" | "thumbs.db"
            )
        })
        .collect();
    !nyata.is_empty() && !nyata.iter().any(|f| f.to_lowercase().ends_with(".pdf"))
}

#[derive(Clone, Debug, Default)]
pub struct Kandidat {
    pub bagian: String,
    pub sumber: String,
    pub rel: String,
    pub kind: String,
    pub tujuan: String,
    pub tahun: String,
    pub jenis: String,
    pub skor: f64,
    pub yakin: bool,
    pub centang: bool,
    pub catatan: Vec<String>,
    pub toko_lain: Vec<(String, f64)>,
    pub dari_csv: bool,
    pub status_csv: String,
    pub ada: bool,
    pub jumlah_file: usize,
    pub cek_nama: bool,
    pub dasar: Vec<String>,
    pub template: bool,
    pub asal_csv: String,
}

impl Kandidat {
    pub fn kunci(&self) -> (String, bool) {
        (self.rel.to_lowercase(), self.kind == "lepas")
    }
}

#[derive(Clone, Debug, Default)]
pub struct HasilCari {
    pub kode: String,
    pub store: Option<Store>,
    pub kandidat: Vec<Kandidat>,
    pub info: Vec<String>,
}

fn jenis_dari_file(files: &[String]) -> (String, String) {
    for f in files {
        if let Some(ix) = f.find("_-_") {
            let kiri = f[..ix].to_lowercase();
            for (w, j) in JENIS_KATA {
                if kiri.contains(w) {
                    return (j.into(), "file _-_".into());
                }
            }
        }
    }
    let mut hit: IndexMap<&str, usize> = IndexMap::new();
    for f in files {
        let low = f.to_lowercase();
        let ada: BTreeSet<&str> = JENIS_KATA
            .iter()
            .filter(|(w, _)| low.contains(w))
            .map(|(_, j)| *j)
            .collect();
        if ada.len() == 1
            && let Some(j) = ada.into_iter().next()
        {
            *hit.entry(j).or_insert(0) += 1;
        }
    }
    // max(hit, key=hit.get): yang pertama di antara nilai sama
    let mut best: Option<(&str, usize)> = None;
    for (j, n) in &hit {
        if best.is_none_or(|(_, b)| *n > b) {
            best = Some((j, *n));
        }
    }
    match best {
        Some((j, _)) => (j.into(), "nama file (tanpa _-_)".into()),
        None => (String::new(), String::new()),
    }
}

fn sumber_dari_rel(rel: &str) -> (String, String) {
    let low = rel.to_lowercase();
    let mut sumber = "REKONTRAK";
    if low.starts_with(&akar_tp().to_lowercase()) {
        sumber = "TP";
    } else {
        for (akar, s, _) in akar_simbis() {
            let a = akar.to_lowercase();
            let a = a
                .rsplit_once("\\surabaya")
                .map(|x| x.0.to_string())
                .unwrap_or(a);
            if low.starts_with(&a) {
                sumber = s;
            }
        }
    }
    let tahun = TAHUN_SEG_REL
        .captures(rel)
        .map(|c| c[1].to_string())
        .unwrap_or_default();
    (sumber.into(), tahun)
}

pub struct Finder {
    pub g: GIndex,
    pub min_skor: f64,
    pub pemetaan: Pemetaan,
    pub pemilik: HashMap<(String, bool), BTreeSet<String>>,
    pub stores: IndexMap<String, Store>,
    fitur: Vec<FiturToko>,
    units_cache: Option<Vec<Unit>>,
    skor_cache: Option<Vec<IndexMap<String, f64>>>,
}

impl Finder {
    pub fn new(g: GIndex, stores: &[Store], pemetaan: Pemetaan) -> Self {
        let pemilik = pemilik_path(&pemetaan);
        let mut f = Finder {
            g,
            min_skor: 0.6,
            pemetaan,
            pemilik,
            stores: IndexMap::new(),
            fitur: Vec::new(),
            units_cache: None,
            skor_cache: None,
        };
        f.set_stores(stores);
        f
    }

    /// Pengetahuan (CSV + ingatan) baru; unit dan skor tidak bergantung padanya.
    pub fn set_pemetaan(&mut self, pemetaan: Pemetaan) {
        self.pemilik = pemilik_path(&pemetaan);
        self.pemetaan = pemetaan;
    }

    pub fn set_stores(&mut self, stores: &[Store]) {
        self.stores = stores.iter().map(|s| (s.kode.clone(), s.clone())).collect();
        self.fitur = self.stores.values().map(fitur_toko).collect();
        self.skor_cache = None;
    }

    // ------------------------------------------------------------ unit sumber
    pub fn units(&mut self) -> &[Unit] {
        if self.units_cache.is_none() {
            let mut u = Vec::new();
            u.extend(self.units_psm());
            u.extend(self.units_shm());
            u.extend(self.units_pbb());
            for (akar, sumber, jenis) in akar_simbis() {
                for y in self.g.children(&akar) {
                    let nama = strip(y.name());
                    if TAHUN_RE.is_match(nama) {
                        let tahun: String = nama.chars().take(4).collect();
                        self.turun(y, sumber, &tahun, jenis, "", &mut u);
                    }
                }
            }
            u.extend(self.units_tp());
            for x in u.iter_mut() {
                x.luar = luar_cabang(&x.rel);
                if x.luar.is_empty()
                    && (x.kind == "folder" || x.kind == "lepas")
                    && let Some(n) = self.g.get(&x.rel)
                {
                    for f in &n.files {
                        if !fcari(&LEWATI_FILE, f) && !luar_cabang(f).is_empty() {
                            x.luar = format!("{} (nama file {f})", luar_cabang(f));
                            break;
                        }
                    }
                }
            }
            self.units_cache = Some(u);
        }
        self.units_cache.as_deref().unwrap_or(&[])
    }

    fn units_psm(&self) -> Vec<Unit> {
        let mut out = Vec::new();
        for kota in self.g.children(AKAR_PSM) {
            if PSM_KOTA_ANGKA.is_match(kota.name()) || kota.name().to_lowercase().contains("claude")
            {
                continue;
            }
            for rel in self.g.files_recursive(&kota.rel) {
                let nama = rel.rsplit('\\').next().unwrap_or(&rel).to_string();
                let tahun = TAHUN_DI_NAMA
                    .captures(&nama)
                    .map(|c| c[1].to_string())
                    .unwrap_or_default();
                out.push(Unit {
                    segs: vec![kota.name().into(), nama],
                    rel,
                    kind: "file".into(),
                    bagian: "PSM".into(),
                    sumber: "PSM".into(),
                    tahun,
                    tujuan: "2. PSM".into(),
                    jumlah_file: 1,
                    ..Default::default()
                });
            }
        }
        out
    }

    fn units_shm(&self) -> Vec<Unit> {
        let mut out = Vec::new();
        for kota in self.g.children(AKAR_SHM) {
            for c in self.g.children(&kota.rel) {
                let sub = self.g.children(&c.rel);
                let simbis: Vec<&Node> = sub
                    .iter()
                    .copied()
                    .filter(|s| SIMBIS_DIR_RE.is_match(s.name()))
                    .collect();
                let mut cek = vec!["cek isi (SHM)".to_string()];
                if simbis.len() < sub.len() {
                    cek.push("isi subfolder digabung rata ke 1. LEGALITAS".into());
                }
                if !simbis.is_empty() {
                    let nama: Vec<&str> = simbis.iter().map(|s| s.name()).collect();
                    cek.push(format!(
                        "folder SIMBIS di dalamnya dipisah: {}",
                        nama.join(", ")
                    ));
                }
                let n = file_legalitas(&self.g, &c.rel).len();
                if n > 0 {
                    out.push(Unit {
                        rel: c.rel.clone(),
                        kind: "folder".into(),
                        bagian: "LEGALITAS".into(),
                        sumber: "SHM".into(),
                        segs: vec![kota.name().into(), c.name().into()],
                        tujuan: "1. LEGALITAS".into(),
                        cek,
                        jumlah_file: n,
                        ..Default::default()
                    });
                }
                for s in simbis {
                    let n_s = self.g.files_recursive(&s.rel).len();
                    if n_s > 0 {
                        out.push(Unit {
                            rel: s.rel.clone(),
                            kind: "folder".into(),
                            bagian: "SIMBIS".into(),
                            sumber: "SHM".into(),
                            segs: vec![kota.name().into(), c.name().into()],
                            tujuan: rapikan_spasi(s.name()).to_uppercase(),
                            cek: vec![
                                "folder SIMBIS dari dalam folder SHM (di luar 1. LEGALITAS)".into(),
                            ],
                            jumlah_file: n_s,
                            ..Default::default()
                        });
                    }
                }
            }
            for f in &kota.files {
                out.push(Unit {
                    rel: join(&kota.rel, f),
                    kind: "file".into(),
                    bagian: "LEGALITAS".into(),
                    sumber: "SHM".into(),
                    segs: vec![kota.name().into(), f.clone()],
                    tujuan: "1. LEGALITAS".into(),
                    cek: vec!["cek isi (SHM)".into()],
                    jumlah_file: 1,
                    ..Default::default()
                });
            }
        }
        out
    }

    fn units_pbb(&self) -> Vec<Unit> {
        let mut out = Vec::new();
        for y in self.g.children(AKAR_PBB) {
            let Some(c) = TAHUN_DI_NAMA.captures(y.name()) else {
                continue;
            };
            let tahun = c[1].to_string();
            let unit = |rel: String, kind: &str, nama: &str, n: usize| -> Unit {
                let files = if kind == "folder" {
                    self.g.files_recursive(&rel)
                } else {
                    vec![rel.clone()]
                };
                let prop = if nama.to_lowercase().contains("proporsional") {
                    " PROPORSIONAL"
                } else {
                    ""
                };
                Unit {
                    tujuan: format!("PEMBAYARAN PBB {}{prop}", tahun_pbb(&files, &tahun)),
                    rel,
                    kind: kind.into(),
                    bagian: "PBB".into(),
                    sumber: "PBB".into(),
                    segs: vec![nama.into()],
                    tahun: tahun.clone(),
                    jumlah_file: n,
                    ..Default::default()
                }
            };
            let mut stack = vec![y];
            while let Some(w) = stack.pop() {
                for c in self.g.children(&w.rel) {
                    if wadah(c.name()) {
                        stack.push(c);
                    } else {
                        out.push(unit(
                            c.rel.clone(),
                            "folder",
                            c.name(),
                            self.g.files_recursive(&c.rel).len(),
                        ));
                    }
                }
                if !std::ptr::eq(w, y) {
                    for f in &w.files {
                        out.push(unit(join(&w.rel, f), "file", f, 1));
                    }
                }
            }
        }
        out
    }

    fn units_tp(&self) -> Vec<Unit> {
        let mut out = Vec::new();
        let tp = akar_tp();
        let mut stack: Vec<&Node> = self.g.get(&tp).into_iter().collect();
        while let Some(w) = stack.pop() {
            for c in self.g.children(&w.rel) {
                if wadah(c.name()) {
                    stack.push(c);
                } else {
                    self.unit_folder(c, "TP", "", "", vec![c.name().into()], &mut out);
                }
            }
        }
        out
    }

    fn turun(
        &self,
        node: &Node,
        sumber: &str,
        tahun: &str,
        jenis: &str,
        hint: &str,
        out: &mut Vec<Unit>,
    ) {
        for c in self.g.children(&node.rel) {
            let nama = strip(c.name());
            if LUAR_CABANG.is_match(nama) {
                continue;
            }
            if wadah(c.name()) {
                let h = jenis_seg(&nama.to_lowercase()).unwrap_or(hint);
                self.turun(c, sumber, tahun, jenis, h, out);
            } else {
                let j = if jenis.is_empty() { hint } else { jenis };
                self.unit_folder(c, sumber, tahun, j, vec![c.name().into()], out);
            }
        }
    }

    fn unit_folder(
        &self,
        node: &Node,
        sumber: &str,
        tahun: &str,
        jenis: &str,
        segs: Vec<String>,
        out: &mut Vec<Unit>,
    ) {
        let semua_file = self.g.files_recursive(&node.rel);
        if semua_file.is_empty() {
            return;
        }
        let nama_file: Vec<String> = if node.files.is_empty() {
            semua_file
                .iter()
                .map(|f| f.rsplit('\\').next().unwrap_or(f).to_string())
                .collect()
        } else {
            node.files.clone()
        };
        let mut cek = Vec::new();
        if node.files.is_empty() {
            cek.push("file ada di subfolder".to_string());
        }
        let mut jenis = jenis.to_string();
        let mut dasar = String::new();
        let rekontrak_tp = sumber == "REKONTRAK" || sumber == "TP";
        if rekontrak_tp {
            let (j_file, d) = jenis_dari_file(&nama_file);
            dasar = d;
            if !j_file.is_empty() && (jenis.is_empty() || dasar == "file _-_") {
                jenis = j_file;
            } else if !jenis.is_empty() {
                dasar = "nama folder (Rekontrak/Retermin)".into();
            }
            if jenis.is_empty() {
                cek.push("jenis belum diketahui".into());
            } else if dasar != "file _-_" {
                cek.push(format!("jenis dari {dasar}"));
            }
        }
        let mut renov = String::new();
        if rekontrak_tp && jenis != "RENOVASI" {
            for f in &semua_file {
                let n = f.rsplit('\\').next().unwrap_or(f);
                let stem = n.rsplit_once('.').map(|x| x.0).unwrap_or(n);
                if fcari(&RENOV_FILE, stem) && !fcari(&LEWATI_FILE, n) {
                    renov = n.to_string();
                    break;
                }
            }
        }
        let plus = if renov.is_empty() { "" } else { " + RENOVASI" };
        if !renov.is_empty() {
            cek.push(format!("+ RENOVASI dari nama file: {renov}"));
        }
        let tujuan = if sumber == "TP" {
            cek.push("tahun belum pasti (baca PDF)".into());
            if !jenis.is_empty() {
                format!("{jenis}{plus} (TP25)")
            } else {
                strip(&format!("{} (TP25)", plus.trim_matches([' ', '+']))).to_string()
            }
        } else {
            cek.push("tahun dari folder, belum cek PDF".into());
            format!(
                "{tahun} {}{plus}",
                if jenis.is_empty() {
                    "CEK JENIS"
                } else {
                    &jenis
                }
            )
        };
        let template = rekontrak_tp && tanpa_pdf(&semua_file);
        if template {
            cek.insert(0, TEMPLATE_CEK.into());
        }
        out.push(Unit {
            rel: node.rel.clone(),
            kind: "folder".into(),
            bagian: "SIMBIS".into(),
            sumber: sumber.into(),
            segs: segs.clone(),
            tahun: tahun.into(),
            jenis: jenis.clone(),
            tujuan,
            cek,
            jumlah_file: semua_file.len(),
            dasar_jenis: dasar,
            template,
            luar: String::new(),
        });
        let legal: Vec<&String> = node.files.iter().filter(|f| fcari(&LEPAS_RE, f)).collect();
        if !legal.is_empty() {
            let nama: Vec<&str> = legal.iter().take(4).map(|s| s.as_str()).collect();
            out.push(Unit {
                rel: node.rel.clone(),
                kind: "lepas".into(),
                bagian: "LEGALITAS".into(),
                sumber: sumber.into(),
                segs: segs.clone(),
                tahun: tahun.into(),
                jenis: jenis.clone(),
                tujuan: "1. LEGALITAS".into(),
                cek: vec![format!(
                    "hanya file legalitas lepas: {}{}",
                    nama.join(", "),
                    if legal.len() > 4 { " ..." } else { "" }
                )],
                jumlah_file: legal.len(),
                ..Default::default()
            });
        }
        let mut stack: Vec<&Node> = self.g.children(&node.rel);
        while let Some(c) = stack.pop() {
            if LEGAL_DIR_RE.is_match(c.name()) {
                let mut s2 = segs.clone();
                s2.push(c.name().into());
                out.push(Unit {
                    rel: c.rel.clone(),
                    kind: "folder".into(),
                    bagian: "LEGALITAS".into(),
                    sumber: sumber.into(),
                    segs: s2,
                    tahun: tahun.into(),
                    jenis: jenis.clone(),
                    tujuan: "1. LEGALITAS".into(),
                    cek: vec!["subfolder legalitas".into()],
                    jumlah_file: self.g.files_recursive(&c.rel).len(),
                    ..Default::default()
                });
            } else {
                stack.extend(self.g.children(&c.rel));
            }
        }
    }

    // ------------------------------------------------------------ skor
    pub fn hitung_skor(&mut self) -> &[IndexMap<String, f64>] {
        if self.skor_cache.is_none() {
            self.units();
            let units = self.units_cache.as_deref().unwrap_or(&[]);
            let mut cache: HashMap<KunciSkor, IndexMap<String, f64>> = HashMap::new();
            let mut out = Vec::with_capacity(units.len());
            for u in units {
                let (kata, angka) = tokens_path(&u.segs);
                let key = (kata, angka, u.tahun.clone());
                if !cache.contains_key(&key) {
                    let mut sc = IndexMap::new();
                    if !key.0.is_empty() {
                        for f in &self.fitur {
                            if bisa_cocok(&key.0, f) && f.mungkin_tahun(&u.tahun) {
                                let s = skor(&key.0, &key.1, f);
                                if s >= 0.4 {
                                    sc.insert(f.kode.clone(), round3(s));
                                }
                            }
                        }
                    }
                    cache.insert(key.clone(), sc);
                }
                out.push(cache[&key].clone());
            }
            self.skor_cache = Some(out);
        }
        self.skor_cache.as_deref().unwrap_or(&[])
    }

    // ------------------------------------------------------------ cari
    pub fn cari(&mut self, kode: &str, pakai_csv: bool) -> HasilCari {
        let kode = strip(kode).to_string();
        let store = self.stores.get(&kode).cloned();
        let mut hasil = HasilCari {
            kode: kode.clone(),
            store: store.clone(),
            ..Default::default()
        };
        if store.is_none() {
            hasil.info.push(format!("Kode {kode} tidak ada di Excel."));
        }
        let mut kand: IndexMap<(String, bool), Kandidat> = IndexMap::new();
        self.hitung_skor();
        let units = self.units_cache.as_deref().unwrap_or(&[]);
        let skor_all = self.skor_cache.as_deref().unwrap_or(&[]);
        for (u, sc) in units.iter().zip(skor_all) {
            let Some(&s) = sc.get(&kode) else { continue };
            if !u.luar.is_empty() {
                continue;
            }
            let best = sc.values().copied().fold(f64::MIN, f64::max);
            if s < best - 0.1 || s < self.min_skor {
                continue;
            }
            let mut lain: Vec<(String, f64)> = sc
                .iter()
                .filter(|(k, v)| **k != kode && **v >= s - 0.1)
                .map(|(k, v)| (k.clone(), *v))
                .collect();
            lain.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
            let mut catatan = u.cek.clone();
            let sama: Vec<&str> = lain
                .iter()
                .filter(|(_, v)| *v >= s - 0.02)
                .map(|(k, _)| k.as_str())
                .collect();
            let mut yakin = s >= 0.9 && sama.is_empty();
            if s < 0.9 {
                catatan.insert(0, format!("RAGU: skor {s:.2} < 0.9"));
            }
            if !sama.is_empty() {
                catatan.insert(
                    0,
                    format!("RAGU: skor sama/dekat dengan {}", sama.join(", ")),
                );
            } else if s < best {
                catatan.insert(0, "RAGU: toko lain skor lebih tinggi".into());
            }
            let mut centang = yakin;
            if u.sumber == "CLOSING" {
                catatan.insert(0, "folder Closing: cek isi dulu".into());
                centang = false;
            }
            if u.template {
                yakin = false;
                centang = false;
            }
            lain.truncate(5);
            let k = Kandidat {
                bagian: u.bagian.clone(),
                sumber: u.sumber.clone(),
                rel: u.rel.clone(),
                kind: u.kind.clone(),
                tujuan: u.tujuan.clone(),
                tahun: u.tahun.clone(),
                jenis: u.jenis.clone(),
                skor: s,
                yakin,
                centang,
                catatan,
                toko_lain: lain,
                ada: true,
                jumlah_file: u.jumlah_file,
                template: u.template,
                ..Default::default()
            };
            kand.insert(k.kunci(), k);
        }
        if pakai_csv {
            self.gabung_csv(&kode, &mut kand, &mut hasil);
        }
        for k in kand.values_mut() {
            if NAMA_TIDAK_VALID.is_match(&k.tujuan) {
                k.catatan
                    .insert(0, "nama folder tujuan tidak valid, edit dulu".into());
                k.centang = false;
            }
        }
        let mut v: Vec<Kandidat> = kand.into_values().collect();
        v.sort_by(|a, b| {
            (urut_bagian(&a.bagian), &a.tujuan, a.rel.to_lowercase()).cmp(&(
                urut_bagian(&b.bagian),
                &b.tujuan,
                b.rel.to_lowercase(),
            ))
        });
        hasil.kandidat = v;
        hasil
    }

    fn gabung_csv(
        &self,
        kode: &str,
        kand: &mut IndexMap<(String, bool), Kandidat>,
        hasil: &mut HasilCari,
    ) {
        let rows = self.pemetaan.get(kode).cloned().unwrap_or_default();
        let mut di_csv: HashSet<(String, bool)> = HashSet::new();
        let akar0 = akar_simbis()[0].0.to_lowercase();
        let tp = akar_tp().to_lowercase();
        for b in &rows {
            if b.sumber.is_empty() {
                if !b.copy && !b.status.is_empty() {
                    hasil
                        .info
                        .push(format!("CSV: {}: {} - {}", b.bagian, b.status, b.catatan));
                }
                continue;
            }
            for src in &b.sumber {
                let key = (src.to_lowercase(), b.lepas());
                let lc = luar_cabang(src);
                if !lc.is_empty() {
                    hasil.info.push(format!(
                        "CSV: sumber luar cabang ({lc}) dibuang: {}",
                        src.rsplit('\\').next().unwrap_or(src)
                    ));
                    continue;
                }
                di_csv.insert(key.clone());
                if !kand.contains_key(&key) {
                    let jenis = self.g.jenis(src);
                    let kind = if b.lepas() {
                        "lepas"
                    } else if jenis == Some("file") {
                        "file"
                    } else {
                        "folder"
                    };
                    let t = b.tujuan.to_uppercase();
                    let bagian = if t.starts_with("1. LEGALITAS") {
                        "LEGALITAS"
                    } else if t.starts_with("2. PSM") {
                        "PSM"
                    } else if t.contains("PBB") {
                        "PBB"
                    } else {
                        "SIMBIS"
                    };
                    let mut k = Kandidat {
                        bagian: bagian.into(),
                        sumber: "CSV".into(),
                        rel: src.clone(),
                        kind: kind.into(),
                        tujuan: b.tujuan.clone(),
                        skor: 1.0,
                        ada: jenis.is_some(),
                        jumlah_file: match jenis {
                            Some("dir") => self.g.files_recursive(src).len(),
                            Some(_) => 1,
                            None => 0,
                        },
                        ..Default::default()
                    };
                    if jenis.is_none() {
                        k.catatan.push("sumber di CSV tidak ada di G".into());
                    }
                    if let (true, true, Some(m), Some(j)) = (
                        bagian == "PBB",
                        b.asal == "CSV",
                        PBB_SRC_RE.captures(src),
                        jenis,
                    ) {
                        let files = if j == "dir" {
                            self.g.files_recursive(src)
                        } else {
                            vec![src.clone()]
                        };
                        let th = tahun_pbb(&files, &m[1]);
                        if th.contains('-') {
                            k.tujuan = PBB_GANTI_RE
                                .replacen(&b.tujuan, 1, regex::NoExpand(&format!("PBB {th}")))
                                .into_owned();
                            k.catatan.push(format!(
                                "nama CSV {} diganti rentang tahun dari tagihan/bukti bayar",
                                b.tujuan
                            ));
                        }
                    }
                    kand.insert(key.clone(), k);
                } else if let Some(k) = kand.get_mut(&key) {
                    k.catatan.retain(|c| !c.starts_with("RAGU"));
                    if b.asal == "CSV"
                        && k.bagian == "PBB"
                        && PBB_RENTANG_NAMA_RE.is_match(&k.tujuan)
                        && b.tujuan.to_uppercase() != k.tujuan.to_uppercase()
                    {
                        k.catatan.push(format!(
                            "nama CSV {} diganti rentang tahun dari tagihan/bukti bayar",
                            b.tujuan
                        ));
                    } else if !b.tujuan.is_empty() && b.status.to_uppercase() == "OK" {
                        k.tujuan = b.tujuan.clone();
                    } else if !b.tujuan.is_empty()
                        && b.tujuan.to_uppercase() != k.tujuan.to_uppercase()
                    {
                        k.catatan.push(format!(
                            "CSV usul nama: {} (status {}, belum pasti)",
                            b.tujuan, b.status
                        ));
                    }
                }
                let Some(k) = kand.get_mut(&key) else {
                    continue;
                };
                k.dari_csv = true;
                k.status_csv = b.status.clone();
                k.asal_csv = b.asal.clone();
                k.yakin = b.copy && k.ada;
                k.centang = b.copy && k.ada;
                let low = src.to_lowercase();
                let renewal = low.starts_with(&akar0) || low.starts_with(&tp);
                if renewal
                    && k.kind == "folder"
                    && !k.template
                    && tanpa_pdf(&self.g.files_recursive(src))
                {
                    k.template = true;
                    k.catatan.push(TEMPLATE_CEK.into());
                }
                if k.template && b.status.to_uppercase() != "OK" {
                    k.yakin = false;
                    k.centang = false;
                }
                let mut info = if b.asal != "CSV" {
                    format!("{}: {}", b.asal, b.catatan)
                } else if !b.catatan.is_empty() && b.status != "OK" {
                    format!("CSV: {} - {}", b.status, b.catatan)
                } else {
                    format!("CSV: {}", b.status)
                };
                if !b.copy {
                    info.push_str(" (Copy?=TIDAK)");
                }
                k.catatan.insert(0, info);
            }
        }
        for (key, k) in kand.iter_mut() {
            if di_csv.contains(key) {
                continue;
            }
            match self.pemilik.get(key) {
                Some(p) if !p.is_empty() && !p.contains(kode) => {
                    k.yakin = false;
                    k.centang = false;
                    let v: Vec<&str> = p.iter().map(String::as_str).collect();
                    k.catatan
                        .insert(0, format!("CSV: dipakai toko {}", v.join(", ")));
                }
                Some(p) if !p.is_empty() => {
                    if !rows.is_empty() {
                        k.catatan
                            .insert(0, "BARU: belum ada di CSV / ingatan".into());
                    }
                }
                _ if !rows.is_empty() => k
                    .catatan
                    .insert(0, "BARU: belum ada di CSV / ingatan".into()),
                _ => {}
            }
        }
    }

    // ------------------------------------------------------------ tahap 3
    /// Baca isi file folder SIMBIS: tahun mulai sewa, jenis, + RENOVASI.
    pub fn lengkapi_periode(
        &mut self,
        hasil: &mut HasilCari,
        penentu: &mut PenentuPeriode,
        progress: &mut dyn FnMut(usize, usize, &str),
    ) {
        self.units();
        let unit_map: HashMap<(String, String), Unit> = self
            .units_cache
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .map(|u| ((u.rel.to_lowercase(), u.kind.clone()), u.clone()))
            .collect();
        let target: Vec<usize> = hasil
            .kandidat
            .iter()
            .enumerate()
            .filter(|(_, k)| {
                k.bagian == "SIMBIS" && k.kind == "folder" && k.ada && k.sumber != "SHM"
            })
            .map(|(i, _)| i)
            .collect();
        let n = target.len();
        for (i, ix) in target.into_iter().enumerate() {
            let k = &mut hasil.kandidat[ix];
            progress(i, n, &k.rel);
            let u = unit_map.get(&(k.rel.to_lowercase(), "folder".into()));
            let (sumber, tahun_f) = match u {
                Some(u) => (u.sumber.clone(), u.tahun.clone()),
                None => sumber_dari_rel(&k.rel),
            };
            let (mut jenis0, dasar0) = match u {
                Some(u) => (u.jenis.clone(), u.dasar_jenis.clone()),
                None => (String::new(), String::new()),
            };
            if u.is_none() {
                match sumber.as_str() {
                    "NEW STORE" => jenis0 = "TOKO BARU".into(),
                    "RENOVASI" => jenis0 = "RENOVASI".into(),
                    "CLOSING" => jenis0 = "CLOSING".into(),
                    _ => {}
                }
            }
            let h = penentu.tentukan(&self.g, &k.rel, &sumber, &tahun_f, &jenis0, &dasar0);
            let saran = h.nama(sumber == "TP");
            k.dasar = h.dasar.clone();
            if !h.luar.is_empty() {
                k.yakin = false;
                k.centang = false;
                k.catatan.insert(
                    0,
                    format!("LUAR CABANG dari isi file: {}. Jangan dimasukkan", h.luar),
                );
            }
            if k.dari_csv && k.status_csv.to_uppercase() == "OK" {
                if saran.to_uppercase() != k.tujuan.to_uppercase() {
                    k.catatan
                        .push(format!("baca isi file: {saran} (beda dengan CSV)"));
                }
                continue;
            }
            if k.dari_csv && (h.jenis.is_empty() || h.tahun.is_empty()) {
                k.catatan.push(format!(
                    "baca isi file: {saran} (kurang lengkap, nama CSV dipakai)"
                ));
                k.cek_nama = true;
                continue;
            }
            if k.dari_csv && saran.to_uppercase() != k.tujuan.to_uppercase() {
                k.catatan.push(format!(
                    "nama CSV {} (status {}) diganti hasil baca isi file",
                    k.tujuan, k.status_csv
                ));
            }
            k.tujuan = saran;
            k.tahun = h.tahun.clone();
            k.jenis = h.jenis.clone();
            k.catatan
                .retain(|c| !c.starts_with("tahun ") && !c.starts_with("jenis "));
            k.catatan.extend(h.cek.iter().cloned());
            k.cek_nama = !h.yakin;
            if k.cek_nama {
                k.catatan.insert(
                    0,
                    "CEK NAMA: tahun/jenis belum pasti, periksa sebelum copy".into(),
                );
            }
        }
        penentu.simpan_cache();
    }
}

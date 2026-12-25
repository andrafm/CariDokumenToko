//! Port `core/excel_reader.py`: pembaca "List Data Toko Cabang Surabaya.xlsx" (calamine ganti openpyxl).

use crate::pyutil::{split_ws, strip};
use calamine::{Data, Reader, open_workbook_auto};
use chrono::{Duration, NaiveDate};
use regex::Regex;
use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::SystemTime;

static KODE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{7}$").expect("regex"));
static BAD_CHARS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"[<>:"/\\|?*]"#).expect("regex"));
static PLANET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^PLANET BAN\s*-\s*").expect("regex"));
static ANGKA_TITIK_NOL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\d+\.0+$").expect("regex"));
static SERIAL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{4,6}(\.0+)?$").expect("regex"));
const HEADER_SCAN_ROWS: usize = 30;
const MAX_BARIS_KOSONG: usize = 300;
const MAX_BARIS: usize = 200_000;

const HEADERS: [(&str, &str); 12] = [
    ("kode toko baru", "kode"),
    ("kode toko lama", "kode_lama"),
    ("nama toko baru", "nama_baru"),
    ("nama toko lama", "nama_lama"),
    ("rh", "rh"),
    ("ac", "ac"),
    ("tahun go", "tahun_go"),
    ("kota/kabupaten", "kota"),
    ("kecamatan", "kecamatan"),
    ("jenis toko", "jenis"),
    ("tanggal tutup toko", "tanggal_tutup"),
    ("alamat toko", "alamat"),
];

fn epoch() -> NaiveDate {
    NaiveDate::from_ymd_opt(1899, 12, 30).unwrap_or_default()
}

#[derive(Clone, Debug, Default)]
pub struct Store {
    pub kode: String,
    pub kode_lama: String,
    pub nama_baru: String,
    pub nama_lama: String,
    pub rh: String,
    pub ac: String,
    pub tahun_go: String,
    pub kota: String,
    pub kecamatan: String,
    pub jenis: String,
    pub alamat: String,
    pub tutup_ada: bool,
    pub tanggal_tutup: Option<NaiveDate>,
    pub tutup_raw: String,
    pub baris: usize,
}

impl Store {
    pub fn frc(&self) -> bool {
        self.kode.starts_with("3032")
    }
    pub fn aktif(&self) -> bool {
        if !self.tutup_ada {
            return true;
        }
        matches!(self.tanggal_tutup, Some(t) if t > chrono::Local::now().date_naive())
    }
    pub fn status(&self) -> String {
        if self.aktif() {
            return match self.tanggal_tutup {
                Some(t) => format!("AKTIF (rencana tutup {})", t.format("%d-%m-%Y")),
                None => "AKTIF".into(),
            };
        }
        match self.tanggal_tutup {
            Some(t) => format!("TUTUP {}", t.format("%d-%m-%Y")),
            None => format!("TUTUP {}", self.tutup_raw),
        }
    }
    /// `<kode>. <NAMA BARU KAPITAL>[ (FRC)][ (CLOSE)]`
    pub fn nama_folder(&self) -> String {
        let nama =
            strip(&split_ws(&BAD_CHARS.replace_all(&self.nama_baru, " ")).join(" ")).to_uppercase();
        let nama = PLANET
            .replace(&nama, "")
            .trim_end_matches(['.', ' '])
            .to_string();
        let mut out = format!("{}. {nama}", self.kode);
        if self.frc() && !split_ws(&nama).contains(&"FRC") {
            out.push_str(" (FRC)");
        }
        if !self.aktif() {
            out.push_str(" (CLOSE)");
        }
        out
    }
}

#[derive(Clone, Debug, Default)]
pub struct LoadResult {
    pub path: String,
    pub stores: Vec<Store>,
    pub warnings: Vec<String>,
    pub mtime: Option<SystemTime>,
    pub size: u64,
    pub loaded_at: Option<chrono::NaiveDateTime>,
}

/// `str(float)` Python untuk angka biasa.
fn py_float(f: f64) -> String {
    if f.fract() == 0.0 && f.abs() < 1e16 {
        format!("{f:.1}")
    } else {
        let s = format!("{f}");
        if s.contains('e') || s.contains('.') {
            s
        } else {
            format!("{s}.0")
        }
    }
}

fn tgl(d: &Data) -> Option<chrono::NaiveDateTime> {
    match d {
        Data::DateTime(x) if x.is_datetime() => x.as_datetime(),
        Data::DateTimeIso(s) => chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").ok(),
        _ => None,
    }
}

fn mentah(d: &Data) -> String {
    match d {
        Data::Int(i) => i.to_string(),
        Data::Float(f) if f.fract() == 0.0 && f.abs() < 9.0e15 => format!("{}", *f as i64),
        Data::Float(f) => py_float(*f),
        Data::String(s) => s.clone(),
        Data::Bool(b) => if *b { "True" } else { "False" }.into(),
        Data::DateTime(x) => x.as_f64().to_string(),
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.clone(),
        Data::Error(e) => format!("#{e:?}"),
        Data::Empty => String::new(),
    }
}

fn kosong(d: &Data) -> bool {
    matches!(d, Data::Empty)
}

fn text(v: &Data) -> String {
    if kosong(v) {
        return String::new();
    }
    if let Some(t) = tgl(v) {
        return t.format("%d-%m-%Y").to_string();
    }
    split_ws(&mentah(v)).join(" ")
}

fn kode(v: &Data) -> String {
    if kosong(v) {
        return String::new();
    }
    let s = strip(&mentah(v)).to_string();
    if ANGKA_TITIK_NOL.is_match(&s) {
        return s.split('.').next().unwrap_or("").to_string();
    }
    s
}

/// `datetime.strptime(s, fmt)` untuk format %d-%m-%Y, %d/%m/%Y, %Y-%m-%d.
fn strptime(s: &str) -> Option<NaiveDate> {
    static D: &str = r"(3[01]|[12]\d|0[1-9]|[1-9]| [1-9])";
    static M: &str = r"(1[0-2]|0[1-9]|[1-9])";
    static POLA: LazyLock<[Regex; 3]> = LazyLock::new(|| {
        [
            Regex::new(&format!(r"(?i)^{D}-{M}-(\d{{4}})$")).expect("regex"),
            Regex::new(&format!(r"(?i)^{D}/{M}/(\d{{4}})$")).expect("regex"),
            Regex::new(&format!(r"(?i)^(\d{{4}})-{M}-{D}$")).expect("regex"),
        ]
    });
    for (i, re) in POLA.iter().enumerate() {
        if let Some(c) = re.captures(s) {
            let n = |k: usize| strip(&c[k]).parse::<u32>().unwrap_or(0);
            let (d, m, y) = if i == 2 {
                (n(3), n(2), n(1))
            } else {
                (n(1), n(2), n(3))
            };
            if let Some(t) = NaiveDate::from_ymd_opt(y as i32, m, d) {
                return Some(t);
            }
        }
    }
    None
}

/// -> (aktif, tanggal, raw). '-' / kosong = aktif.
fn tutup(v: &Data) -> (bool, Option<NaiveDate>, String) {
    if kosong(v) {
        return (true, None, String::new());
    }
    // openpyxl (versi Python) membaca sel tanggal-bulat di file ini sebagai angka serial: raw = serialnya
    if let Data::DateTime(x) = v
        && x.as_f64().fract() == 0.0
    {
        let n = x.as_f64() as i64;
        return (
            false,
            epoch().checked_add_signed(Duration::days(n)),
            n.to_string(),
        );
    }
    if let Some(t) = tgl(v) {
        return (false, Some(t.date()), t.format("%d-%m-%Y").to_string());
    }
    let angka = match v {
        Data::Int(i) => Some(*i as f64),
        Data::Float(f) => Some(*f),
        Data::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Data::DateTime(x) => Some(x.as_f64()),
        _ => None,
    };
    if let Some(f) = angka {
        let n = f.trunc() as i64;
        return (
            false,
            epoch().checked_add_signed(Duration::days(n)),
            n.to_string(),
        );
    }
    let s = strip(&mentah(v)).to_string();
    if matches!(s.as_str(), "" | "-" | "--") {
        return (true, None, s);
    }
    if SERIAL.is_match(&s) {
        let n = s.parse::<f64>().unwrap_or(0.0) as i64;
        return (false, epoch().checked_add_signed(Duration::days(n)), s);
    }
    (false, strptime(&s), s)
}

fn norm_header(v: &Data) -> String {
    if kosong(v) {
        return String::new();
    }
    strip(&split_ws(&mentah(v)).join(" ")).to_lowercase()
}

pub fn load_stores(path: &str, sheet: Option<&str>) -> Result<LoadResult, String> {
    let meta = std::fs::metadata(path).map_err(|_| format!("File Excel tidak ada: {path}"))?;
    if !meta.is_file() {
        return Err(format!("File Excel tidak ada: {path}"));
    }
    let mut res = LoadResult {
        path: path.into(),
        mtime: meta.modified().ok(),
        size: meta.len(),
        ..Default::default()
    };
    // Disalin ke temp dulu: tetap bisa dibaca saat Excel terbuka.
    let tmp = std::env::temp_dir().join(format!(
        "listtoko_{}_{}.xlsx",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    std::fs::copy(path, &tmp).map_err(|e| format!("Gagal salin Excel: {e}"))?;
    let hasil = baca(&tmp.to_string_lossy(), sheet, &mut res);
    let _ = std::fs::remove_file(&tmp);
    hasil?;
    res.loaded_at = Some(chrono::Local::now().naive_local());
    Ok(res)
}

fn baca(tmp: &str, sheet: Option<&str>, res: &mut LoadResult) -> Result<(), String> {
    let mut wb = open_workbook_auto(tmp).map_err(|e| format!("Excel tidak bisa dibuka: {e}"))?;
    let names = wb.sheet_names();
    let nama = match sheet.filter(|s| !s.is_empty()) {
        Some(s) if names.iter().any(|n| n == s) => s.to_string(),
        Some(s) => return Err(format!("Sheet '{s}' tidak ada. Sheet: {names:?}")),
        None => names.first().cloned().ok_or("Excel tanpa sheet")?,
    };
    let ws = wb
        .worksheet_range(&nama)
        .map_err(|e| format!("Sheet tidak terbaca: {e}"))?;
    let empty = Data::Empty;
    let (akhir_baris, akhir_kolom) = ws
        .end()
        .map(|(r, c)| (r as usize + 1, c as usize + 1))
        .unwrap_or((0, 0));
    let cell =
        |r: usize, c: usize| -> &Data { ws.get_value((r as u32 - 1, c as u32)).unwrap_or(&empty) };

    let mut col: HashMap<&str, usize> = HashMap::new();
    let mut header_row = 0;
    let mut kosong_berturut = 0;
    let mut seen: HashMap<String, usize> = HashMap::new();
    for i in 1..=akhir_baris {
        if i > MAX_BARIS {
            res.warnings
                .push(format!("Berhenti di baris {MAX_BARIS} (pengaman)."));
            break;
        }
        let row: Vec<&Data> = (0..akhir_kolom).map(|c| cell(i, c)).collect();
        if header_row == 0 {
            let names: Vec<String> = row.iter().map(|c| norm_header(c)).collect();
            if names.iter().any(|n| n == "kode toko baru") {
                header_row = i;
                for (j, n) in names.iter().enumerate() {
                    if let Some((_, f)) = HEADERS.iter().find(|(h, _)| h == n) {
                        col.entry(f).or_insert(j);
                    }
                }
                let hilang: Vec<&str> = ["kode", "nama_baru"]
                    .into_iter()
                    .filter(|w| !col.contains_key(w))
                    .collect();
                if !hilang.is_empty() {
                    return Err(format!("Kolom wajib tidak ada: {hilang:?}"));
                }
            } else if i >= HEADER_SCAN_ROWS {
                return Err("Header 'Kode Toko Baru' tidak ketemu di 30 baris pertama.".into());
            }
            continue;
        }
        if row.iter().all(|c| strip(&mentah(c)).is_empty()) {
            kosong_berturut += 1;
            if kosong_berturut >= MAX_BARIS_KOSONG {
                break;
            }
            continue;
        }
        kosong_berturut = 0;
        let g = |name: &str| -> &Data {
            col.get(name)
                .and_then(|j| row.get(*j).copied())
                .unwrap_or(&empty)
        };
        let k = kode(g("kode"));
        let nama = text(g("nama_baru"));
        if k.is_empty() {
            if !nama.is_empty() {
                res.warnings.push(format!(
                    "Baris {i}: ada nama '{nama}' tapi Kode Toko Baru kosong."
                ));
            }
            continue;
        }
        if !KODE_RE.is_match(&k) {
            res.warnings
                .push(format!("Baris {i}: kode '{k}' bukan 7 digit, dilewati."));
            continue;
        }
        if let Some(b) = seen.get(&k) {
            res.warnings.push(format!(
                "Baris {i}: kode {k} dobel (sudah di baris {b}), dilewati."
            ));
            continue;
        }
        seen.insert(k.clone(), i);
        let (aktif, tanggal, raw) = tutup(g("tanggal_tutup"));
        res.stores.push(Store {
            kode: k.clone(),
            kode_lama: text(g("kode_lama")),
            nama_baru: nama.clone(),
            nama_lama: text(g("nama_lama")),
            rh: text(g("rh")),
            ac: text(g("ac")),
            tahun_go: text(g("tahun_go")),
            kota: text(g("kota")),
            kecamatan: text(g("kecamatan")),
            jenis: text(g("jenis")),
            alamat: text(g("alamat")),
            tutup_ada: !aktif,
            tanggal_tutup: tanggal,
            tutup_raw: raw,
            baris: i,
        });
        if nama.is_empty() {
            res.warnings
                .push(format!("Baris {i}: kode {k} tanpa Nama Toko Baru."));
        }
    }
    if header_row == 0 {
        return Err("Header 'Kode Toko Baru' tidak ketemu.".into());
    }
    Ok(())
}

/// Sumber data toko: dibaca ulang bila Excel berubah.
#[derive(Default)]
pub struct StoreRepository {
    pub path: String,
    pub sheet: Option<String>,
    pub data: Option<LoadResult>,
    by_kode: HashMap<String, usize>,
}

impl StoreRepository {
    pub fn new(path: &str, sheet: Option<&str>) -> Self {
        StoreRepository {
            path: path.into(),
            sheet: sheet.map(String::from),
            ..Default::default()
        }
    }
    pub fn set_path(&mut self, path: &str, sheet: Option<&str>) {
        self.path = path.into();
        self.sheet = sheet.map(String::from);
        self.data = None;
    }
    pub fn changed(&self) -> bool {
        let Some(d) = &self.data else { return true };
        match std::fs::metadata(&self.path) {
            Ok(m) => (m.modified().ok(), m.len()) != (d.mtime, d.size),
            Err(_) => false,
        }
    }
    pub fn refresh(&mut self, force: bool) -> Result<bool, String> {
        if !force && !self.changed() {
            return Ok(false);
        }
        let d = load_stores(&self.path, self.sheet.as_deref())?;
        self.by_kode = d
            .stores
            .iter()
            .enumerate()
            .map(|(i, s)| (s.kode.clone(), i))
            .collect();
        self.data = Some(d);
        Ok(true)
    }
    pub fn stores(&self) -> &[Store] {
        self.data
            .as_ref()
            .map(|d| d.stores.as_slice())
            .unwrap_or(&[])
    }
    pub fn get(&self, kode: &str) -> Option<&Store> {
        let k = strip(kode);
        let k = if ANGKA_TITIK_NOL.is_match(k) {
            k.split('.').next().unwrap_or("")
        } else {
            k
        };
        self.by_kode.get(k).and_then(|i| self.stores().get(*i))
    }
    pub fn search(&self, text: &str) -> Vec<&Store> {
        let q = text.to_lowercase();
        let toks = split_ws(&q);
        let mut out: Vec<&Store> = self
            .stores()
            .iter()
            .filter(|s| {
                let hay = format!("{} {} {} {}", s.kode, s.kode_lama, s.nama_baru, s.nama_lama)
                    .to_lowercase();
                toks.iter().all(|t| hay.contains(t))
            })
            .collect();
        out.sort_by(|a, b| a.kode.cmp(&b.kode));
        out
    }
}

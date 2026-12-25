//! Port `core/copier.py`: COPY dokumen dari G ke folder tujuan.
//!
//! Aturan keras (sama dengan Python):
//! - COPY saja. G tidak pernah diubah (hanya dibaca).
//! - Nama dan isi file tidak diubah. File yang sudah ada di tujuan tidak ditimpa (mode skip).
//! - Mode replace: file lama dipindah ke `_CADANGAN FILE LAMA\<waktu>\...`, tidak dihapus.
//! - Tidak menghapus file apa pun, kecuali file sementara `.cdt_partial` buatan aplikasi sendiri.
//! - Tidak menulis ke folder terlarang dan tidak ke dalam G.

use crate::finder::{AKAR_SHM, LEPAS_RE, NAMA_TIDAK_VALID, SIMBIS_DIR_RE, fcari};
use crate::pyutil::{basename, csv_append, csv_rows, join};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const ABAIKAN: [&str; 2] = ["desktop.ini", "thumbs.db"];
pub const LOG_KOLOM: [&str; 12] = [
    "waktu",
    "kode",
    "bagian",
    "sumber",
    "tujuan",
    "jumlah_file",
    "copied",
    "replace",
    "skip",
    "error",
    "hasil",
    "catatan",
];
pub const CADANGAN: &str = "_CADANGAN FILE LAMA";

/// Pesan error seperti `e.strerror` Python (tanpa " (os error N)" dan titik akhir).
pub fn pesan_os(e: &std::io::Error) -> String {
    let s = e.to_string();
    let s = match s.rfind(" (os error ") {
        Some(i) => s[..i].to_string(),
        None => s,
    };
    s.trim_end_matches(['.', '\r', '\n', ' ']).to_string()
}

fn abspath(p: &str) -> String {
    let pb = Path::new(p);
    let abs: PathBuf = if pb.is_absolute() {
        pb.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(pb)
    };
    // normpath sederhana: buang '.' dan '..'
    let mut out: Vec<String> = Vec::new();
    let s = abs.to_string_lossy().replace('/', "\\");
    for (i, bag) in s.split('\\').enumerate() {
        match bag {
            "" if i > 0 => {}
            "." => {}
            ".." => {
                if out.len() > 1 {
                    out.pop();
                }
            }
            b => out.push(b.to_string()),
        }
    }
    let mut r = out.join("\\");
    if r.ends_with(':') {
        r.push('\\');
    }
    r
}

/// True bila `anak` sama dengan atau di dalam `induk` (tanpa beda huruf besar/kecil).
pub fn di_dalam(anak: &str, induk: &str) -> bool {
    let a = abspath(anak).to_lowercase();
    let b = abspath(induk).to_lowercase();
    let a = a.trim_end_matches(['\\', '/']);
    let b = b.trim_end_matches(['\\', '/']);
    a == b || a.starts_with(&format!("{b}\\"))
}

/// True bila file G beda dengan file di tujuan: ukuran beda, atau versi G lebih baru (>2 detik).
pub fn beda_file(src: &str, dst: &str) -> std::io::Result<bool> {
    let (a, b) = (std::fs::metadata(src)?, std::fs::metadata(dst)?);
    let detik = |m: &std::fs::Metadata| {
        m.modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0)
    };
    Ok(a.len() != b.len() || detik(&a) > detik(&b) + 2.0)
}

#[derive(Clone, Debug, Default)]
pub struct TugasCopy {
    pub kode: String,
    pub folder_toko: String,
    pub bagian: String,
    pub rel: String,
    pub kind: String,
    pub tujuan: String,
}

#[derive(Clone, Debug, Default)]
pub struct BarisLog {
    pub waktu: String,
    pub kode: String,
    pub bagian: String,
    pub sumber: String,
    pub tujuan: String,
    pub jumlah_file: usize,
    pub copied: usize,
    pub skip: usize,
    pub error: usize,
    pub hasil: String,
    pub catatan: String,
    pub dilewati: Vec<String>,
    pub replace: usize,
    pub diganti: Vec<String>,
}

impl BarisLog {
    pub fn row(&self) -> Vec<String> {
        vec![
            self.waktu.clone(),
            self.kode.clone(),
            self.bagian.clone(),
            self.sumber.clone(),
            self.tujuan.clone(),
            self.jumlah_file.to_string(),
            self.copied.to_string(),
            self.replace.to_string(),
            self.skip.to_string(),
            self.error.to_string(),
            self.hasil.clone(),
            self.catatan.clone(),
        ]
    }
}

/// `os.walk(top)`: (folder relatif ".", subfolder, file) dari atas ke bawah, urutan baca folder.
fn walk(top: &str, pangkas_simbis_di_akar: bool) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    fn isi(p: &Path) -> Option<(Vec<String>, Vec<String>)> {
        let mut dirs = Vec::new();
        let mut files = Vec::new();
        for e in std::fs::read_dir(p).ok()?.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if e.path().is_dir() {
                dirs.push(n);
            } else {
                files.push(n);
            }
        }
        Some((dirs, files))
    }
    fn jalan(root: &Path, rel: &str, pangkas: bool, out: &mut Vec<(String, Vec<String>)>) {
        let Some((mut dirs, files)) = isi(&root.join(if rel == "." { "" } else { rel })) else {
            return;
        };
        if pangkas && rel == "." {
            dirs.retain(|d| !SIMBIS_DIR_RE.is_match(d));
        }
        out.push((rel.to_string(), files));
        for d in dirs {
            let sub = if rel == "." { d } else { format!("{rel}\\{d}") };
            jalan(root, &sub, pangkas, out);
        }
    }
    jalan(Path::new(top), ".", pangkas_simbis_di_akar, &mut out);
    out
}

pub struct Copier {
    pub basis_g: String,
    pub tujuan_root: String,
    pub dilarang: Vec<String>,
    pub log_dir: String,
    pub mode: String,
    pub folder_cadangan: String,
}

impl Copier {
    pub fn new(
        basis_g: &str,
        tujuan_root: &str,
        dilarang: &[String],
        log_dir: &str,
        mode: &str,
    ) -> Result<Self, String> {
        if mode != "skip" && mode != "replace" {
            return Err("ValueError: mode harus salah satu dari ('skip', 'replace')".into());
        }
        Ok(Copier {
            basis_g: basis_g.into(),
            tujuan_root: tujuan_root.into(),
            dilarang: dilarang.iter().filter(|d| !d.is_empty()).cloned().collect(),
            log_dir: log_dir.into(),
            mode: mode.into(),
            folder_cadangan: join(
                &join(tujuan_root, CADANGAN),
                &chrono::Local::now().format("%Y-%m-%d_%H%M%S").to_string(),
            ),
        })
    }

    fn cadangkan_dan_ganti(&self, tmp: &str, d: &str) -> std::io::Result<String> {
        let rel = Path::new(d)
            .strip_prefix(&self.tujuan_root)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|_| basename(d).to_string());
        let bak = join(&self.folder_cadangan, &rel);
        if let Some(p) = Path::new(&bak).parent() {
            std::fs::create_dir_all(p)?;
        }
        if Path::new(&bak).exists() {
            return Err(std::io::Error::other(format!("cadangan sudah ada: {bak}")));
        }
        std::fs::rename(d, &bak)?;
        if let Err(e) = std::fs::rename(tmp, d) {
            let _ = std::fs::rename(&bak, d); // kembalikan file lama
            return Err(e);
        }
        Ok(bak)
    }

    pub fn masalah_tujuan(&self) -> Option<String> {
        let r = &self.tujuan_root;
        if r.is_empty() {
            return Some("Folder tujuan belum dipilih.".into());
        }
        if di_dalam(r, &self.basis_g) || di_dalam(&self.basis_g, r) {
            return Some("Folder tujuan tidak boleh di dalam G (G hanya dibaca).".into());
        }
        for d in &self.dilarang {
            if di_dalam(r, d) {
                return Some(format!(
                    "Folder tujuan tidak boleh di dalam folder terlarang:\n{d}"
                ));
            }
        }
        let a = abspath(r);
        if a.len() >= 2 && a.as_bytes()[1] == b':' {
            let drive = &a[..2];
            if !Path::new(&format!("{drive}\\")).exists() {
                return Some(format!("Drive {drive} tidak ada."));
            }
        }
        None
    }

    pub fn folder_tujuan(&self, t: &TugasCopy) -> String {
        join(&join(&self.tujuan_root, &t.folder_toko), &t.tujuan)
    }

    /// Daftar (file sumber, file tujuan).
    pub fn rencana(&self, t: &TugasCopy) -> std::io::Result<Vec<(String, String)>> {
        let src = join(&self.basis_g, &t.rel);
        let dst = self.folder_tujuan(t);
        let mut out = Vec::new();
        if t.kind == "file" {
            out.push((src.clone(), join(&dst, basename(&src))));
        } else if t.kind == "lepas" {
            for e in std::fs::read_dir(&src)? {
                let e = e?;
                let n = e.file_name().to_string_lossy().into_owned();
                if e.path().is_file()
                    && !ABAIKAN.contains(&n.to_lowercase().as_str())
                    && fcari(&LEPAS_RE, &n)
                {
                    out.push((join(&src, &n), join(&dst, &n)));
                }
            }
        } else if t.bagian == "LEGALITAS" {
            let shm = t
                .rel
                .to_lowercase()
                .starts_with(&format!("{}\\", AKAR_SHM.to_lowercase()));
            let mut dipakai = std::collections::HashSet::new();
            for (rel_root, mut files) in walk(&src, shm) {
                files.sort();
                for f in files {
                    if ABAIKAN.contains(&f.to_lowercase().as_str()) {
                        continue;
                    }
                    let sub = if rel_root == "." {
                        f.clone()
                    } else {
                        join(&rel_root, &f)
                    };
                    let nama = if dipakai.contains(&f.to_lowercase()) {
                        sub.clone()
                    } else {
                        f.clone()
                    };
                    dipakai.insert(nama.to_lowercase());
                    out.push((join(&src, &sub), join(&dst, &nama)));
                }
            }
        } else {
            for (rel_root, files) in walk(&src, false) {
                for f in files {
                    if ABAIKAN.contains(&f.to_lowercase().as_str()) {
                        continue;
                    }
                    let sub = if rel_root == "." {
                        f.clone()
                    } else {
                        join(&rel_root, &f)
                    };
                    out.push((join(&src, &sub), join(&dst, &sub)));
                }
            }
        }
        Ok(out)
    }

    /// Pindahkan tmp ke d tanpa pernah menimpa d. -> false bila d sudah ada.
    fn pasang_tanpa_timpa(tmp: &str, d: &str) -> std::io::Result<bool> {
        match std::fs::hard_link(tmp, d) {
            Ok(()) => {
                std::fs::remove_file(tmp)?; // file sementara buatan aplikasi sendiri
                Ok(true)
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
            Err(_) => {
                // drive tanpa hard link (mis. FAT/exFAT): cek dulu, lalu rename
                if Path::new(d).exists() {
                    return Ok(false);
                }
                std::fs::rename(tmp, d)?;
                Ok(true)
            }
        }
    }

    pub fn copy_satu(
        &self,
        t: &TugasCopy,
        batal: Option<&AtomicBool>,
        progress: &mut dyn FnMut(usize, usize, &str),
    ) -> BarisLog {
        let mut log = BarisLog {
            waktu: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            kode: t.kode.clone(),
            bagian: t.bagian.clone(),
            sumber: t.rel.clone(),
            tujuan: self.folder_tujuan(t),
            ..Default::default()
        };
        let tj = t.tujuan.trim();
        if NAMA_TIDAK_VALID.is_match(&t.tujuan) || tj.is_empty() || tj == "." || tj == ".." {
            (log.error, log.hasil, log.catatan) = (
                1,
                "error".into(),
                format!("nama folder tujuan tidak valid: {}", t.tujuan),
            );
            return log;
        }
        if NAMA_TIDAK_VALID.is_match(&t.folder_toko) {
            (log.error, log.hasil, log.catatan) = (
                1,
                "error".into(),
                format!("nama folder toko tidak valid: {}", t.folder_toko),
            );
            return log;
        }
        let dst_dir = self.folder_tujuan(t);
        if self.dilarang.iter().any(|d| di_dalam(&dst_dir, d)) || di_dalam(&dst_dir, &self.basis_g)
        {
            (log.error, log.hasil, log.catatan) =
                (1, "error".into(), "tujuan di folder terlarang".into());
            return log;
        }
        let pasangan = match self.rencana(t) {
            Ok(p) => p,
            Err(e) => {
                (log.error, log.hasil, log.catatan) =
                    (1, "error".into(), format!("sumber tidak bisa dibaca: {e}"));
                return log;
            }
        };
        log.jumlah_file = pasangan.len();
        let mut errs: Vec<String> = Vec::new();
        for (i, (s, d)) in pasangan.iter().enumerate() {
            if batal.is_some_and(|b| b.load(Ordering::Relaxed)) {
                errs.push("dibatalkan user".into());
                break;
            }
            progress(i, pasangan.len(), basename(s));
            let tmp = format!("{d}.cdt_partial");
            let r: std::io::Result<()> = (|| {
                if Path::new(d).exists() {
                    if self.mode != "replace" || !beda_file(s, d)? {
                        log.skip += 1;
                        log.dilewati.push(d.clone());
                        return Ok(());
                    }
                    std::fs::copy(s, &tmp)?;
                    self.cadangkan_dan_ganti(&tmp, d)?;
                    log.replace += 1;
                    log.diganti.push(d.clone());
                    return Ok(());
                }
                if let Some(p) = Path::new(d).parent() {
                    std::fs::create_dir_all(p)?;
                }
                std::fs::copy(s, &tmp)?;
                if Self::pasang_tanpa_timpa(&tmp, d)? {
                    log.copied += 1;
                } else {
                    std::fs::remove_file(&tmp)?; // file sementara buatan aplikasi sendiri
                    log.skip += 1;
                    log.dilewati.push(d.clone());
                }
                Ok(())
            })();
            if let Err(e) = r {
                log.error += 1;
                errs.push(format!("{}: {}", basename(s), pesan_os(&e)));
                if Path::new(&tmp).exists() {
                    let _ = std::fs::remove_file(&tmp);
                }
            }
        }
        log.hasil = if log.error > 0 {
            "error"
        } else if errs.last().is_some_and(|e| e == "dibatalkan user") {
            "batal"
        } else if log.copied > 0 {
            "copied"
        } else if log.replace > 0 {
            "replaced"
        } else if log.jumlah_file == 0 {
            "kosong"
        } else {
            "skip (sudah ada)"
        }
        .into();
        if log.skip > 0 {
            let sama = if self.mode == "replace" {
                " & sama"
            } else {
                ""
            };
            errs.insert(
                0,
                format!("{} file sudah ada di tujuan{sama}, dilewati", log.skip),
            );
        }
        if log.replace > 0 {
            errs.insert(
                0,
                format!(
                    "{} file diganti versi G (file lama di {CADANGAN})",
                    log.replace
                ),
            );
        }
        log.catatan = errs.iter().take(4).cloned().collect::<Vec<_>>().join("; ");
        log
    }

    pub fn tulis_log(&self, logs: &[BarisLog]) -> std::io::Result<Vec<String>> {
        std::fs::create_dir_all(&self.log_dir)?;
        let tgl = chrono::Local::now().format("%Y-%m-%d").to_string();
        let mut per_kode: indexmap::IndexMap<&str, Vec<&BarisLog>> = indexmap::IndexMap::new();
        for lg in logs {
            per_kode.entry(lg.kode.as_str()).or_default().push(lg);
        }
        let kolom: Vec<String> = LOG_KOLOM.iter().map(|s| s.to_string()).collect();
        let mut paths = Vec::new();
        for (kode, rows) in per_kode {
            let mut p = join(&self.log_dir, &format!("{kode}_{tgl}.csv"));
            if Path::new(&p).exists() {
                let pertama = crate::pyutil::baca_utf8_sig(&p)
                    .ok()
                    .and_then(|t| csv_rows(&t).ok())
                    .and_then(|r| r.into_iter().next())
                    .unwrap_or_default();
                if pertama != kolom {
                    p = join(&self.log_dir, &format!("{kode}_{tgl}_v2.csv"));
                }
            }
            let baris: Vec<Vec<String>> = rows.iter().map(|r| r.row()).collect();
            csv_append(&p, Some(&kolom), &baris)?;
            paths.push(p);
        }
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dalam() {
        assert!(di_dalam(
            "D:\\SD\\File Serah Terima Labi\\x",
            "d:\\sd\\file serah terima labi"
        ));
        assert!(!di_dalam(
            "D:\\SD\\File Serah Terima Labi2",
            "D:\\SD\\File Serah Terima Labi"
        ));
        assert!(di_dalam(
            "D:\\SD\\a\\..\\File Serah Terima Labi",
            "D:\\SD\\File Serah Terima Labi"
        ));
    }

    #[test]
    fn tidak_menimpa() {
        let d = std::env::temp_dir().join(format!("cdt_uji_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (a, b) = (d.join("a.cdt_partial"), d.join("b.txt"));
        std::fs::write(&b, "lama").unwrap();
        std::fs::write(&a, "baru").unwrap();
        assert!(!Copier::pasang_tanpa_timpa(&a.to_string_lossy(), &b.to_string_lossy()).unwrap());
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "lama");
        std::fs::remove_file(&a).unwrap();
        std::fs::remove_file(&b).unwrap();
        std::fs::remove_dir(&d).unwrap();
    }

    #[test]
    fn tolak_g_dan_terlarang() {
        let g = "C:\\cdt_uji_tidak_ada\\G";
        let labi = "C:\\cdt_uji_tidak_ada\\Labi".to_string();
        let mk = |root: &str| {
            Copier::new(
                g,
                root,
                std::slice::from_ref(&labi),
                "C:\\cdt_uji_tidak_ada\\log",
                "skip",
            )
            .unwrap()
        };
        assert!(
            mk("C:\\cdt_uji_tidak_ada\\G\\x")
                .masalah_tujuan()
                .unwrap()
                .contains("G")
        );
        assert!(mk("C:\\cdt_uji_tidak_ada").masalah_tujuan().is_some());
        assert!(
            mk("c:\\CDT_UJI_TIDAK_ADA\\labi\\a")
                .masalah_tujuan()
                .unwrap()
                .contains("terlarang")
        );
        assert!(
            mk("C:\\cdt_uji_tidak_ada\\Labi2")
                .masalah_tujuan()
                .is_none()
        );
        // copy_satu juga menolak tanpa menulis apa pun
        let c = mk("C:\\cdt_uji_tidak_ada\\G\\x");
        let t = TugasCopy {
            kode: "1".into(),
            folder_toko: "1. A".into(),
            bagian: "PSM".into(),
            rel: "a".into(),
            kind: "folder".into(),
            tujuan: "2. PSM".into(),
        };
        let lg = c.copy_satu(&t, None, &mut |_, _, _| {});
        assert_eq!(lg.copied, 0);
        assert!(!Path::new("C:\\cdt_uji_tidak_ada").exists());
    }
}

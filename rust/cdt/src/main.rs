//! Cari Dokumen Toko (Rust). Tanpa argumen: buka jendela (egui).
//! `--uji <kode>`: cari + baca isi file tanpa jendela, hasil ke uji_exe.txt di folder data (BACA SAJA).
//! `--uji-semua <file.jsonl> [--pdf]`: hasil cari semua toko (untuk dibanding dengan versi Python).
#![cfg_attr(not(test), windows_subsystem = "windows")]
#![allow(
    dead_code,
    reason = "struct port memuat semua kolom/fungsi versi Python; sebagian belum dipakai tampilan"
)]

mod config;
mod copier;
mod excel_reader;
mod finder;
mod g_index;
mod matcher;
mod pdf;
mod pemetaan;
mod periode;
mod pyutil;
mod sinkron;
mod ui;

use std::time::Instant;

pub fn cache_g() -> String {
    format!("{}\\cache\\g_index.json", config::app_dir())
}
pub fn cache_pdf() -> String {
    format!("{}\\cache\\periode.json", config::app_dir())
}
pub fn cache_sinkron() -> String {
    format!("{}\\cache\\sinkron_snapshot.json", config::app_dir())
}
pub fn log_dir() -> String {
    format!("{}\\log", config::app_dir())
}
pub fn ingatan_path() -> String {
    format!("{}\\ingatan.csv", config::app_dir())
}

/// Finder siap pakai dari config (Excel + G + pengetahuan).
fn siapkan(cfg: &config::Config) -> Result<(finder::Finder, usize), String> {
    let mut repo =
        excel_reader::StoreRepository::new(&cfg.s("excel_path"), Some(&cfg.s("excel_sheet")));
    repo.refresh(true)?;
    let base = cfg.s("basis_g");
    let g = g_index::GIndex::load_or_scan(&base, Some(&cache_g()), 12.0)?;
    let pem = pemetaan::muat_pengetahuan(
        &config::path_data(&cfg.s("pemetaan_csv")),
        &ingatan_path(),
        &base,
    )?;
    let n = repo.stores().len();
    Ok((finder::Finder::new(g, repo.stores(), pem), n))
}

fn kandidat_json(k: &finder::Kandidat) -> serde_json::Value {
    serde_json::json!({
        "bagian": k.bagian, "sumber": k.sumber, "rel": k.rel, "kind": k.kind, "tujuan": k.tujuan,
        "tahun": k.tahun, "jenis": k.jenis, "skor": k.skor, "yakin": k.yakin, "centang": k.centang,
        "catatan": k.catatan, "toko_lain": k.toko_lain, "dari_csv": k.dari_csv, "status_csv": k.status_csv,
        "ada": k.ada, "jumlah_file": k.jumlah_file, "cek_nama": k.cek_nama, "dasar": k.dasar,
        "template": k.template, "asal_csv": k.asal_csv,
    })
}

fn uji_semua(out: &str, baca_pdf: bool, maks: usize) -> Result<(), String> {
    use std::io::Write;
    let cfg = config::load_config()?;
    let (mut f, _) = siapkan(&cfg)?;
    let mut penentu = periode::PenentuPeriode::new(Some(&cache_pdf()), pdf::pembaca());
    let mut w = std::fs::File::create(out).map_err(|e| e.to_string())?;
    let kode: Vec<String> = f.stores.keys().take(maks).cloned().collect();
    for k in kode {
        let mut h = f.cari(&k, true);
        if baca_pdf {
            f.lengkapi_periode(&mut h, &mut penentu, &mut |_, _, _| {});
        }
        let v = serde_json::json!({
            "kode": h.kode, "info": h.info,
            "kandidat": h.kandidat.iter().map(kandidat_json).collect::<Vec<_>>(),
        });
        writeln!(w, "{v}").map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn uji_satu(kode: &str) {
    let t0 = Instant::now();
    let mut out = vec![format!(
        "{} v{}  ·  uji {kode}  ·  APP_DIR={}",
        config::APLIKASI,
        config::VERSI,
        config::app_dir()
    )];
    let r = (|| -> Result<(), String> {
        let cfg = config::load_config()?;
        let (mut f, n) = siapkan(&cfg)?;
        out.push(format!(
            "excel {n} toko  ·  G {} folder  ·  {:.1} dtk",
            f.g.nodes.len(),
            t0.elapsed().as_secs_f64()
        ));
        let mut h = f.cari(kode, true);
        let mut penentu = periode::PenentuPeriode::new(Some(&cache_pdf()), pdf::pembaca());
        f.lengkapi_periode(&mut h, &mut penentu, &mut |_, _, _| {});
        for k in &h.kandidat {
            out.push(format!(
                "{} {:9} {:32} | {}",
                if k.centang { 'X' } else { ' ' },
                k.bagian,
                k.tujuan,
                k.rel
            ));
        }
        out.push(format!(
            "SELESAI {} kandidat dalam {:.1} dtk",
            h.kandidat.len(),
            t0.elapsed().as_secs_f64()
        ));
        Ok(())
    })();
    if let Err(e) = r {
        out.push(format!("GAGAL\n{e}"));
    }
    let _ = std::fs::write(
        format!("{}\\uji_exe.txt", config::app_dir()),
        out.join("\n") + "\n",
    );
}

/// Laporan sinkron ke folder `out` dengan snapshot `snap` (salinan uji); G dari cache, tidak ditulis ulang.
fn uji_sinkron(out: &str, snap: &str) -> Result<(), String> {
    let cfg = config::load_config()?;
    let (mut f, _) = siapkan(&cfg)?;
    let mut h = sinkron::sinkron(
        &mut f,
        &cfg.s("tujuan_copy"),
        Some(snap),
        true,
        &mut |_, _| {},
    );
    sinkron::tulis_laporan(&mut h, out).map_err(|e| e.to_string())?;
    sinkron::simpan_snapshot(&format!("{out}\\snapshot_rs.json"), &h.files, &h.waktu)
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Copy kandidat bercentang toko `kode` ke `root` (folder uji). Log ke `root\\_log`.
fn uji_copy(root: &str, mode: &str, kode: &[String]) -> Result<(), String> {
    let cfg = config::load_config()?;
    let (mut f, _) = siapkan(&cfg)?;
    let c = copier::Copier::new(
        &cfg.s("basis_g"),
        root,
        &cfg.daftar("folder_dilarang"),
        &format!("{root}\\_log"),
        mode,
    )?;
    if let Some(m) = c.masalah_tujuan() {
        return Err(m);
    }
    let mut logs = Vec::new();
    for k in kode {
        let h = f.cari(k, true);
        let folder = h
            .store
            .as_ref()
            .map(|s| s.nama_folder())
            .unwrap_or_default();
        for x in h.kandidat.iter().filter(|x| x.centang) {
            let t = copier::TugasCopy {
                kode: k.clone(),
                folder_toko: folder.clone(),
                bagian: x.bagian.clone(),
                rel: x.rel.clone(),
                kind: x.kind.clone(),
                tujuan: x.tujuan.clone(),
            };
            logs.push(c.copy_satu(&t, None, &mut |_, _, _| {}));
        }
    }
    c.tulis_log(&logs).map_err(|e| e.to_string())?;
    Ok(())
}

/// Semua toko + peringatan Excel sebagai JSON (pembanding versi Python).
fn uji_excel(out: &str) -> Result<(), String> {
    let cfg = config::load_config()?;
    let r = excel_reader::load_stores(&cfg.s("excel_path"), Some(&cfg.s("excel_sheet")))?;
    let toko: Vec<serde_json::Value> = r
        .stores
        .iter()
        .map(|s| {
            serde_json::json!([
                s.kode,
                s.kode_lama,
                s.nama_baru,
                s.nama_lama,
                s.rh,
                s.ac,
                s.tahun_go,
                s.kota,
                s.kecamatan,
                s.jenis,
                s.alamat,
                s.tutup_ada,
                s.tanggal_tutup.map(|d| d.to_string()),
                s.tutup_raw,
                s.baris,
                s.status(),
                s.aktif(),
                s.nama_folder()
            ])
        })
        .collect();
    let v = serde_json::json!({"toko": toko, "warnings": r.warnings});
    std::fs::write(out, v.to_string()).map_err(|e| e.to_string())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 3 && args[1] == "--uji" {
        uji_satu(&args[2]);
        return;
    }
    if args.len() >= 3 && args[1] == "--uji-semua" {
        if let Err(e) = uji_semua(
            &args[2],
            args.iter().any(|a| a == "--pdf"),
            args.iter()
                .position(|a| a == "--maks")
                .and_then(|i| args.get(i + 1))
                .and_then(|n| n.parse().ok())
                .unwrap_or(usize::MAX),
        ) {
            let _ = std::fs::write(format!("{}.err", args[2]), e);
            std::process::exit(1);
        }
        return;
    }
    if args.len() >= 4 && args[1] == "--uji-sinkron" {
        if let Err(e) = uji_sinkron(&args[2], &args[3]) {
            let _ = std::fs::write(format!("{}\\uji_sinkron.err", args[2]), e);
            std::process::exit(1);
        }
        return;
    }
    if args.len() >= 5 && args[1] == "--uji-copy" {
        if let Err(e) = uji_copy(&args[2], &args[3], &args[4..]) {
            let _ = std::fs::write(format!("{}.err", args[2]), e);
            std::process::exit(1);
        }
        return;
    }
    if args.len() >= 3 && args[1] == "--uji-excel" {
        if let Err(e) = uji_excel(&args[2]) {
            let _ = std::fs::write(format!("{}.err", args[2]), e);
            std::process::exit(1);
        }
        return;
    }
    if let Err(e) = ui::jalankan() {
        let _ = std::fs::write(
            format!("{}\\error.log", config::app_dir()),
            format!("{e}\n"),
        );
    }
}

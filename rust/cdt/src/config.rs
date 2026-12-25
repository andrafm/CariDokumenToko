//! Port `core/config.py`: config.json + lokasi folder data (ADR-003: format sama).

use crate::pyutil::{baca_utf8_sig, json_python, tulis_atomik};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

pub const APLIKASI: &str = "Cari Dokumen Toko";
pub const VERSI: &str = "2.0.0";
pub const PEMBUAT: &str = "AndraFM";
pub const TAHUN: i32 = 2026;

/// Folder data: %LOCALAPPDATA%\AndraFM\CariDokumenToko (cadangan: TEMP).
pub fn app_dir() -> String {
    static DIR: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let induk = std::env::var("LOCALAPPDATA")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                let home = std::env::var("USERPROFILE").unwrap_or_default();
                format!("{home}\\AppData\\Local")
            });
        let d = format!("{induk}\\{PEMBUAT}\\CariDokumenToko");
        if std::fs::create_dir_all(&d).is_ok() {
            return d;
        }
        let t = std::env::temp_dir().join(PEMBUAT).join("CariDokumenToko");
        let _ = std::fs::create_dir_all(&t);
        t.to_string_lossy().into_owned()
    })
    .clone()
}

pub fn config_path() -> String {
    format!("{}\\config.json", app_dir())
}

pub fn default_config() -> Map<String, Value> {
    let v = serde_json::json!({
        "excel_path": r"D:\List Data Toko Cabang Surabaya.xlsx",
        "excel_sheet": "Cabang Surabaya",
        "basis_g": r"G:\.shortcut-targets-by-id\1JHAyUSWL2V47_GL0v5QQL-pAM4E2C1wp\Store Development SBY",
        "tujuan_d": r"D:\SD\DATA TOKO SURABAYA",
        "pemetaan_csv": "",
        "folder_dilarang": [r"D:\SD\File Serah Terima Labi"],
        "tujuan_copy": r"D:\SD\DATA TOKO SURABAYA",
    });
    match v {
        Value::Object(m) => m,
        _ => Map::new(),
    }
}

/// Path relatif di config (mis. 'pemetaan.csv') dibaca dari folder data.
pub fn path_data(p: &str) -> String {
    if p.is_empty() || Path::new(p).is_absolute() {
        p.to_string()
    } else {
        format!("{}\\{p}", app_dir())
    }
}

fn salin_folder(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for e in std::fs::read_dir(src)? {
        let e = e?;
        let to = dst.join(e.file_name());
        if e.file_type()?.is_dir() {
            salin_folder(&e.path(), &to)?;
        } else {
            std::fs::copy(e.path(), &to)?;
        }
    }
    Ok(())
}

/// Sekali saja: SALIN (bukan pindah) data lama dari samping exe bila folder data belum punya config.json.
pub fn pindahkan_data_lama() -> Vec<String> {
    let mut disalin = Vec::new();
    if Path::new(&config_path()).exists() {
        return disalin;
    }
    let exe_dir: Option<PathBuf> = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let Some(lama) = exe_dir else { return disalin };
    if !lama.join("config.json").exists() {
        return disalin;
    }
    let app = PathBuf::from(app_dir());
    for nama in ["config.json", "ingatan.csv", "pemetaan.csv"] {
        let src = lama.join(nama);
        if src.is_file() && !app.join(nama).exists() && std::fs::copy(&src, app.join(nama)).is_ok()
        {
            disalin.push(src.to_string_lossy().into_owned());
        }
    }
    for sub in ["cache", "log"] {
        let src = lama.join(sub);
        if src.is_dir() && salin_folder(&src, &app.join(sub)).is_ok() {
            disalin.push(src.to_string_lossy().into_owned());
        }
    }
    disalin
}

#[derive(Clone, Debug)]
pub struct Config(pub Map<String, Value>);

impl Config {
    pub fn s(&self, k: &str) -> String {
        self.0
            .get(k)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    }
    pub fn set(&mut self, k: &str, v: &str) {
        self.0.insert(k.to_string(), Value::String(v.to_string()));
    }
    pub fn daftar(&self, k: &str) -> Vec<String> {
        match self.0.get(k) {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect(),
            _ => Vec::new(),
        }
    }
}

pub fn load_config_dari(path: &str) -> Result<Config, String> {
    if path == config_path() {
        pindahkan_data_lama();
    }
    if !Path::new(path).exists() {
        let cfg = Config(default_config());
        let _ = save_config_ke(&cfg, path);
        return Ok(cfg);
    }
    let teks = baca_utf8_sig(path)?;
    let mut m: Map<String, Value> =
        serde_json::from_str(&teks).map_err(|e| format!("config.json rusak: {e}"))?;
    for (k, v) in default_config() {
        m.entry(k).or_insert(v);
    }
    Ok(Config(m))
}

pub fn load_config() -> Result<Config, String> {
    load_config_dari(&config_path())
}

pub fn save_config_ke(cfg: &Config, path: &str) -> std::io::Result<()> {
    tulis_atomik(path, &json_python(&Value::Object(cfg.0.clone()), Some(2)))
}

pub fn save_config(cfg: &Config) -> std::io::Result<()> {
    save_config_ke(cfg, &config_path())
}

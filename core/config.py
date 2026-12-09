"""Baca/simpan config.json + lokasi folder data.

APP_DIR  = folder DATA (config.json, cache\\, log\\, ingatan.csv):
           selalu %LOCALAPPDATA%\\AndraFM\\CariDokumenToko (tertanam di laptop yang memakai).
           Tidak pernah di samping exe: folder exe tetap bersih.
EXE_DIR  = folder tempat exe (atau folder kode saat dijalankan sebagai .py); hanya untuk salin data lama
ASET_DIR = file bawaan aplikasi (ikon). Saat exe = ikut di dalam exe.
"""
import json
import os
import shutil
import sys
import tempfile

APLIKASI = "Cari Dokumen Toko"
VERSI = "1.1.1"
PEMBUAT = "AndraFM"
TAHUN = 2026


def _jalan_sebagai_exe() -> bool:
    return bool(getattr(sys, "frozen", False)) or "__compiled__" in globals()


_KODE_DIR = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE_DIR = os.path.dirname(os.path.abspath(sys.argv[0])) if _jalan_sebagai_exe() else _KODE_DIR
ASET_DIR = os.path.join(_KODE_DIR, "assets")


def _folder_data() -> str:
    induk = os.environ.get("LOCALAPPDATA") or os.path.join(os.path.expanduser("~"), "AppData", "Local")
    d = os.path.join(induk, PEMBUAT, "CariDokumenToko")
    try:
        os.makedirs(d, exist_ok=True)
    except OSError:                         # LOCALAPPDATA tidak bisa ditulis: folder TEMP user (bukan samping exe)
        d = os.path.join(tempfile.gettempdir(), PEMBUAT, "CariDokumenToko")
        os.makedirs(d, exist_ok=True)
    return d


APP_DIR = _folder_data()
CONFIG_PATH = os.path.join(APP_DIR, "config.json")

DEFAULT_CONFIG = {
    "excel_path": r"D:\List Data Toko Cabang Surabaya.xlsx",
    "excel_sheet": "Cabang Surabaya",
    "basis_g": r"G:\.shortcut-targets-by-id\1JHAyUSWL2V47_GL0v5QQL-pAM4E2C1wp\Store Development SBY",
    "tujuan_d": r"D:\SD\DATA TOKO SURABAYA",
    "pemetaan_csv": "",
    "folder_dilarang": [r"D:\SD\File Serah Terima Labi"],
    "tujuan_copy": r"D:\SD\DATA TOKO SURABAYA",
}


def pindahkan_data_lama() -> list[str]:
    """Sekali saja, saat folder data baru belum punya config.json: SALIN (bukan pindah) config, cache, log,
    ingatan dari lokasi lama (samping exe / folder kode). Data lama tidak dihapus. -> daftar yang disalin."""
    if os.path.exists(CONFIG_PATH):
        return []
    disalin = []
    for lama in dict.fromkeys((EXE_DIR, _KODE_DIR)):
        if not os.path.exists(os.path.join(lama, "config.json")):
            continue
        for nama in ("config.json", "ingatan.csv", "pemetaan.csv"):
            src = os.path.join(lama, nama)
            if os.path.isfile(src) and not os.path.exists(os.path.join(APP_DIR, nama)):
                shutil.copy2(src, os.path.join(APP_DIR, nama))
                disalin.append(src)
        for sub in ("cache", "log"):
            src = os.path.join(lama, sub)
            if os.path.isdir(src):
                shutil.copytree(src, os.path.join(APP_DIR, sub), dirs_exist_ok=True)
                disalin.append(src)
        break
    return disalin


def path_data(p: str) -> str:
    """Path relatif di config (mis. 'pemetaan.csv') dibaca dari folder data."""
    return p if not p or os.path.isabs(p) else os.path.join(APP_DIR, p)


def load_config(path=CONFIG_PATH):
    """config.json belum ada -> salin dari lokasi lama kalau ada, kalau tidak dibuat dari DEFAULT_CONFIG."""
    if path == CONFIG_PATH:
        try:
            pindahkan_data_lama()
        except OSError:
            pass
    if not os.path.exists(path):
        cfg = dict(DEFAULT_CONFIG)
        try:
            save_config(cfg, path)
        except OSError:
            pass
        return cfg
    with open(path, encoding="utf-8-sig") as f:
        cfg = json.load(f)
    for k, v in DEFAULT_CONFIG.items():
        cfg.setdefault(k, v)
    return cfg


def save_config(cfg, path=CONFIG_PATH):
    tmp = path + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(cfg, f, indent=2, ensure_ascii=False)
    os.replace(tmp, path)

"""Tahap 5: COPY dokumen dari G ke folder tujuan.

Aturan keras:
- COPY saja. G tidak pernah diubah (hanya dibaca).
- Isi folder sumber LANGSUNG masuk ke folder tujuan (tidak bersarang). Subfolder di dalamnya ikut apa adanya.
- Kecuali LEGALITAS: semua file dari subfolder digabung RATA ke 1. LEGALITAS (nama kembar tetap di subfolder).
  Folder SHM: subfolder SIMBIS (mis. 'SIMBIS RENEWAL') tidak ikut, karena di-copy sendiri di luar 1. LEGALITAS.
- Nama dan isi file tidak diubah.
- Mode 'skip' (default): file dengan nama sama di tujuan = dilewati + dicatat. Folder tujuan yang ada = digabung.
- Mode 'replace' (pilihan user): file nama sama yang BEDA (ukuran beda / versi G lebih baru) diganti versi G.
  File lama TIDAK dihapus: dipindah ke <tujuan>\\_CADANGAN FILE LAMA\\<waktu>\\... . File yang sama persis dilewati.
- Tidak menghapus file apa pun (kecuali file sementara '.cdt_partial' buatan aplikasi sendiri bila copy gagal).
- Tidak menulis ke folder terlarang (D:\\SD\\File Serah Terima Labi) dan tidak ke dalam G.
Log: log\\<kode>_<YYYY-MM-DD>.csv (ditambah bila sudah ada).
"""
from __future__ import annotations

import csv
import datetime as dt
import os
import re
import shutil
import threading
from dataclasses import dataclass, field

from .finder import AKAR_SHM, LEPAS_RE, SIMBIS_DIR_RE

ABAIKAN = {"desktop.ini", "thumbs.db"}
NAMA_TIDAK_VALID = re.compile(r'[<>:"/\\|?*]')
LOG_KOLOM = ["waktu", "kode", "bagian", "sumber", "tujuan", "jumlah_file", "copied", "replace", "skip", "error",
             "hasil", "catatan"]
CADANGAN = "_CADANGAN FILE LAMA"
MODE = ("skip", "replace")


def beda_file(src: str, dst: str) -> bool:
    """True bila file G beda dengan file di tujuan: ukuran beda, atau versi G lebih baru (>2 detik)."""
    a, b = os.stat(lp(src)), os.stat(lp(dst))
    return a.st_size != b.st_size or a.st_mtime > b.st_mtime + 2


def lp(p: str) -> str:
    """Path panjang Windows (>260 huruf) pakai awalan \\\\?\\ ."""
    p = os.path.abspath(p)
    if os.name == "nt" and len(p) > 240 and not p.startswith("\\\\?\\"):
        return "\\\\?\\" + p
    return p


def _di_dalam(anak: str, induk: str) -> bool:
    a = os.path.normcase(os.path.abspath(anak)).rstrip("\\/")
    b = os.path.normcase(os.path.abspath(induk)).rstrip("\\/")
    return a == b or a.startswith(b + os.sep)


@dataclass
class TugasCopy:
    kode: str
    folder_toko: str          # '3031004. RAYA MANUKAN WETAN'
    bagian: str
    rel: str                  # sumber relatif dari basis G
    kind: str                 # folder | file | lepas
    tujuan: str               # nama subfolder: '2. PSM', '2024 REKONTRAK', ...


@dataclass
class BarisLog:
    waktu: str
    kode: str
    bagian: str
    sumber: str
    tujuan: str
    jumlah_file: int = 0
    copied: int = 0
    skip: int = 0
    error: int = 0
    hasil: str = ""
    catatan: str = ""
    dilewati: list[str] = field(default_factory=list)
    replace: int = 0
    diganti: list[str] = field(default_factory=list)

    def row(self):
        return [self.waktu, self.kode, self.bagian, self.sumber, self.tujuan, self.jumlah_file, self.copied,
                self.replace, self.skip, self.error, self.hasil, self.catatan]


class Copier:
    def __init__(self, basis_g: str, tujuan_root: str, dilarang: list[str], log_dir: str, mode: str = "skip"):
        if mode not in MODE:
            raise ValueError(f"mode harus salah satu dari {MODE}")
        self.basis_g = basis_g
        self.tujuan_root = tujuan_root
        self.dilarang = [d for d in dilarang if d]
        self.log_dir = log_dir
        self.mode = mode
        self.folder_cadangan = os.path.join(tujuan_root, CADANGAN,
                                            dt.datetime.now().strftime("%Y-%m-%d_%H%M%S"))

    def _cadangkan_dan_ganti(self, tmp: str, d: str):
        """File lama d dipindah ke folder cadangan (tidak dihapus), lalu tmp jadi d."""
        rel = os.path.relpath(d, self.tujuan_root)
        bak = os.path.join(self.folder_cadangan, rel)
        os.makedirs(lp(os.path.dirname(bak)), exist_ok=True)
        if os.path.exists(lp(bak)):
            raise OSError(f"cadangan sudah ada: {bak}")
        os.rename(lp(d), lp(bak))
        try:
            os.rename(lp(tmp), lp(d))
        except OSError:
            os.rename(lp(bak), lp(d))             # kembalikan file lama
            raise
        return bak

    # ---------- pemeriksaan ----------
    def masalah_tujuan(self) -> str | None:
        r = self.tujuan_root
        if not r:
            return "Folder tujuan belum dipilih."
        if _di_dalam(r, self.basis_g) or _di_dalam(self.basis_g, r):
            return "Folder tujuan tidak boleh di dalam G (G hanya dibaca)."
        for d in self.dilarang:
            if _di_dalam(r, d):
                return f"Folder tujuan tidak boleh di dalam folder terlarang:\n{d}"
        drive = os.path.splitdrive(os.path.abspath(r))[0]
        if drive and not os.path.exists(drive + "\\"):
            return f"Drive {drive} tidak ada."
        return None

    def folder_tujuan(self, t: TugasCopy) -> str:
        return os.path.join(self.tujuan_root, t.folder_toko, t.tujuan)

    def rencana(self, t: TugasCopy) -> list[tuple[str, str]]:
        """Daftar (file sumber, file tujuan)."""
        src = os.path.join(self.basis_g, t.rel)
        dst = self.folder_tujuan(t)
        out = []
        if t.kind == "file":
            out.append((src, os.path.join(dst, os.path.basename(src))))
        elif t.kind == "lepas":                      # hanya file legalitas LEPAS langsung di folder ini
            for e in os.scandir(lp(src)):
                if e.is_file() and e.name.lower() not in ABAIKAN and LEPAS_RE.search(e.name):
                    out.append((os.path.join(src, e.name), os.path.join(dst, e.name)))
        elif t.bagian == "LEGALITAS":                # legalitas: semua file RATA langsung di 1. LEGALITAS
            shm = t.rel.lower().startswith(AKAR_SHM.lower() + "\\")
            dipakai = set()
            for root, dirs, files in os.walk(lp(src)):
                rel_root = os.path.relpath(root, lp(src))
                if shm and rel_root == ".":
                    dirs[:] = [d for d in dirs if not SIMBIS_DIR_RE.search(d)]   # SIMBIS: unit sendiri
                for f in sorted(files):
                    if f.lower() in ABAIKAN:
                        continue
                    sub = f if rel_root == "." else os.path.join(rel_root, f)
                    nama = f if f.lower() not in dipakai else sub   # nama kembar: tetap di subfolder (tidak hilang)
                    dipakai.add(nama.lower())
                    out.append((os.path.join(src, sub), os.path.join(dst, nama)))
        else:                                        # isi folder langsung ke tujuan (tidak bersarang)
            for root, dirs, files in os.walk(lp(src)):
                rel_root = os.path.relpath(root, lp(src))
                for f in files:
                    if f.lower() in ABAIKAN:
                        continue
                    sub = f if rel_root == "." else os.path.join(rel_root, f)
                    out.append((os.path.join(src, sub), os.path.join(dst, sub)))
        return out

    # ---------- copy ----------
    def copy_satu(self, t: TugasCopy, batal: threading.Event | None = None, progress=None) -> BarisLog:
        log = BarisLog(dt.datetime.now().strftime("%Y-%m-%d %H:%M:%S"), t.kode, t.bagian, t.rel,
                       self.folder_tujuan(t))
        if NAMA_TIDAK_VALID.search(t.tujuan) or not t.tujuan.strip() or t.tujuan.strip() in (".", ".."):
            log.error, log.hasil, log.catatan = 1, "error", f"nama folder tujuan tidak valid: {t.tujuan}"
            return log
        if NAMA_TIDAK_VALID.search(t.folder_toko):
            log.error, log.hasil, log.catatan = 1, "error", f"nama folder toko tidak valid: {t.folder_toko}"
            return log
        dst_dir = self.folder_tujuan(t)
        for d in self.dilarang:
            if _di_dalam(dst_dir, d):
                log.error, log.hasil, log.catatan = 1, "error", "tujuan di folder terlarang"
                return log
        try:
            pasangan = self.rencana(t)
        except OSError as e:
            log.error, log.hasil, log.catatan = 1, "error", f"sumber tidak bisa dibaca: {e}"
            return log
        log.jumlah_file = len(pasangan)
        errs = []
        for i, (s, d) in enumerate(pasangan):
            if batal is not None and batal.is_set():
                errs.append("dibatalkan user")
                break
            if progress:
                progress(i, len(pasangan), os.path.basename(s))
            try:
                if os.path.exists(lp(d)):
                    if self.mode != "replace" or not beda_file(s, d):
                        log.skip += 1
                        log.dilewati.append(d)
                        continue
                    tmp = d + ".cdt_partial"
                    shutil.copy2(lp(s), lp(tmp))
                    self._cadangkan_dan_ganti(tmp, d)
                    log.replace += 1
                    log.diganti.append(d)
                    continue
                os.makedirs(lp(os.path.dirname(d)), exist_ok=True)
                tmp = d + ".cdt_partial"
                shutil.copy2(lp(s), lp(tmp))
                try:
                    os.rename(lp(tmp), lp(d))          # rename TIDAK menimpa di Windows
                except FileExistsError:
                    os.remove(lp(tmp))                 # file sementara buatan aplikasi sendiri
                    log.skip += 1
                    log.dilewati.append(d)
                    continue
                log.copied += 1
            except OSError as e:
                log.error += 1
                errs.append(f"{os.path.basename(s)}: {e.strerror or e}")
                try:
                    if os.path.exists(lp(d + ".cdt_partial")):
                        os.remove(lp(d + ".cdt_partial"))
                except OSError:
                    pass
        if log.error:
            log.hasil = "error"
        elif errs and errs[-1] == "dibatalkan user":
            log.hasil = "batal"
        elif log.copied:
            log.hasil = "copied"
        elif log.replace:
            log.hasil = "replaced"
        elif log.jumlah_file == 0:
            log.hasil = "kosong"
        else:
            log.hasil = "skip (sudah ada)"
        if log.skip:
            errs.insert(0, f"{log.skip} file sudah ada di tujuan" + (" & sama" if self.mode == "replace" else "")
                        + ", dilewati")
        if log.replace:
            errs.insert(0, f"{log.replace} file diganti versi G (file lama di {CADANGAN})")
        log.catatan = "; ".join(errs[:4])
        return log

    def tulis_log(self, logs: list[BarisLog]) -> list[str]:
        os.makedirs(self.log_dir, exist_ok=True)
        tgl = dt.date.today().isoformat()
        per_kode: dict[str, list[BarisLog]] = {}
        for lg in logs:
            per_kode.setdefault(lg.kode, []).append(lg)
        paths = []
        for kode, rows in per_kode.items():
            p = os.path.join(self.log_dir, f"{kode}_{tgl}.csv")
            if os.path.exists(p):
                with open(p, encoding="utf-8-sig") as f:
                    if next(csv.reader(f), []) != LOG_KOLOM:      # log versi lama: buat file baru
                        p = os.path.join(self.log_dir, f"{kode}_{tgl}_v2.csv")
            baru = not os.path.exists(p)
            with open(p, "a", newline="", encoding="utf-8-sig" if baru else "utf-8") as f:
                w = csv.writer(f)
                if baru:
                    w.writerow(LOG_KOLOM)
                w.writerows(r.row() for r in rows)
            paths.append(p)
        return paths

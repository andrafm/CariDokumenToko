"""Tahap 6: MODE SINKRON - hanya laporan, TIDAK copy apa pun.

Pindai semua unit dokumen di G (PSM, LEGALITAS, SIMBIS, PBB), tentukan tokonya (CSV pemetaan dulu, lalu skor
nama), lalu cek apakah file-nya sudah ada di folder toko di tujuan (D):
  SUDAH DI D        semua nama file sudah ada di folder toko
  ADA VERSI BEDA    nama sama tapi ukuran beda (bisa di-copy dengan mode Replace)
  SEBAGIAN DI D     sebagian file belum ada
  BELUM DI D        belum ada satu pun
  FOLDER TOKO BELUM ADA
  TANPA TOKO        tidak cocok dengan toko mana pun di Excel (file lepas satu folder digabung 1 baris)
  LUAR CABANG       Kaltim / Samarinda dst. (tidak perlu tindakan)
Kolom 'baru_di_g' = jumlah file yang belum ada saat sinkron sebelumnya (snapshot di cache\\sinkron_snapshot.json).
G dan D hanya dibaca. Yang ditulis hanya: log\\sinkron_<waktu>.csv dan snapshot.
"""
from __future__ import annotations

import csv
import datetime as dt
import json
import os
import re
from dataclasses import dataclass, field

from .finder import LEPAS_RE, LUAR_CABANG, Finder, file_legalitas

ABAIKAN = {"desktop.ini", "thumbs.db"}
KOLOM = ["status", "baru_di_g", "kode", "toko", "bagian", "jumlah_file", "belum_di_d", "versi_beda", "yakin",
         "usulan_tujuan", "sumber", "catatan"]
PERLU = ("BELUM DI D", "SEBAGIAN DI D", "ADA VERSI BEDA", "FOLDER TOKO BELUM ADA", "TANPA TOKO")
URUT = {s: i for i, s in enumerate(PERLU + ("SUDAH DI D", "LUAR CABANG", "KOSONG"))}
KODE_DIR = re.compile(r"^(\d{7})[.\s]")


@dataclass
class BarisSinkron:
    status: str
    kode: str
    toko: str
    bagian: str
    rel: str
    kind: str
    usulan_tujuan: str
    jumlah_file: int = 0
    belum_di_d: int = 0
    versi_beda: int = 0
    baru_di_g: int = 0
    yakin: str = ""
    catatan: list[str] = field(default_factory=list)

    @property
    def perlu_tindakan(self) -> bool:
        return self.status in PERLU or self.baru_di_g > 0

    def row(self):
        return [self.status, self.baru_di_g, self.kode, self.toko, self.bagian, self.jumlah_file, self.belum_di_d,
                self.versi_beda, self.yakin, self.usulan_tujuan, self.rel, " | ".join(self.catatan)]


@dataclass
class HasilSinkron:
    baris: list[BarisSinkron]
    waktu: dt.datetime
    snapshot_lama: str | None          # waktu sinkron sebelumnya (None = pertama kali)
    files: set[str] = field(default_factory=set)
    path_csv: str = ""

    @property
    def file_g(self) -> int:
        return len(self.files)

    def ringkas(self) -> dict[str, int]:
        out: dict[str, int] = {}
        for b in self.baris:
            out[b.status] = out.get(b.status, 0) + 1
        out["BARU DI G (unit)"] = sum(1 for b in self.baris if b.baru_di_g)
        return out


class FolderTujuan:
    """Isi folder toko di tujuan (D), dibaca sekali per toko. Hanya membaca."""

    def __init__(self, root: str):
        self.root = root
        self.folder: dict[str, str] = {}
        if os.path.isdir(root):
            for e in os.scandir(root):
                m = KODE_DIR.match(e.name)
                if e.is_dir() and m:
                    self.folder.setdefault(m.group(1), e.path)
        self._isi: dict[str, dict[str, set[int]]] = {}

    def isi(self, kode: str) -> dict[str, set[int]] | None:
        """nama file (huruf kecil) -> set ukuran; None bila folder toko belum ada."""
        p = self.folder.get(kode)
        if p is None:
            return None
        if kode not in self._isi:
            d: dict[str, set[int]] = {}
            for r, _, fs in os.walk(p):
                for f in fs:
                    if f.lower() in ABAIKAN or f.endswith(".cdt_partial"):
                        continue
                    try:
                        d.setdefault(f.lower(), set()).add(os.path.getsize(os.path.join(r, f)))
                    except OSError:
                        d.setdefault(f.lower(), set())
            self._isi[kode] = d
        return self._isi[kode]


def _file_unit(finder: Finder, rel: str, kind: str) -> list[str]:
    g = finder.g
    if kind == "file":
        return [rel]
    if kind == "lepas":
        n = g.get(rel)
        return [f"{n.rel}\\{f}" for f in n.files if LEPAS_RE.search(f)] if n else []
    return file_legalitas(g, rel)          # sama dengan files_recursive, kecuali folder SHM berisi SIMBIS


def _pemilik(finder: Finder, i: int, rel: str, kind: str) -> tuple[list[str], str, list[str]]:
    """(kode toko, yakin, catatan)."""
    csv_own = finder._pemilik.get((rel.lower(), kind == "lepas"))
    if csv_own:
        return sorted(csv_own), "CSV", []
    sc = finder._hitung_skor()[i]
    if not sc:
        return [], "", []
    best = max(sc.values())
    if best < finder.min_skor:
        return [], "", [f"skor tertinggi {best:.2f} terlalu rendah"]
    top = sorted((k for k, v in sc.items() if v >= best - 0.02), key=lambda k: -sc[k])
    if len(top) == 1 and best >= 0.9:
        return top, f"YAKIN {best:.2f}", []
    cat = [f"RAGU skor {best:.2f}"]
    if len(top) > 1:
        cat.append("kembar: " + ", ".join(top))
    return top[:1], f"RAGU {best:.2f}", cat


def baca_snapshot(path: str) -> tuple[set[str] | None, str | None]:
    try:
        with open(path, encoding="utf-8") as f:
            d = json.load(f)
        return set(d["files"]), d.get("waktu")
    except (OSError, ValueError, KeyError):
        return None, None


def simpan_snapshot(path: str, files: set[str], waktu: dt.datetime):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    tmp = path + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump({"waktu": waktu.isoformat(timespec="seconds"), "files": sorted(files)}, f, ensure_ascii=False)
    os.replace(tmp, path)


def sinkron(finder: Finder, tujuan_root: str, snapshot_path: str | None = None, cek_ukuran: bool = True,
            progress=None) -> HasilSinkron:
    """Bandingkan G dengan folder tujuan. Tidak menulis apa pun (simpan snapshot/CSV terpisah)."""
    waktu = dt.datetime.now()
    lama, waktu_lama = baca_snapshot(snapshot_path) if snapshot_path else (None, None)
    tujuan = FolderTujuan(tujuan_root)
    units = finder.units()
    semua_file: set[str] = set()
    out: list[BarisSinkron] = []
    for i, u in enumerate(units):
        if progress and i % 50 == 0:
            progress(i, len(units))
        files = [f for f in _file_unit(finder, u.rel, u.kind) if os.path.basename(f).lower() not in ABAIKAN]
        semua_file.update(f.lower() for f in files)
        baru = sum(1 for f in files if f.lower() not in lama) if lama is not None else 0
        if u.luar:
            out.append(BarisSinkron("LUAR CABANG", "", "", u.bagian, u.rel, u.kind, u.tujuan, len(files),
                                    baru_di_g=baru, catatan=[f"kata {u.luar} di nama"]))
            continue
        kode, yakin, cat = _pemilik(finder, i, u.rel, u.kind)
        cat = cat + list(u.cek)
        if not files:
            st, kd = "KOSONG", (kode[0] if kode else "")
            out.append(BarisSinkron(st, kd, "", u.bagian, u.rel, u.kind, u.tujuan, yakin=yakin, catatan=cat))
            continue
        for kd in (kode or [""]):
            s = finder.stores.get(kd)
            b = BarisSinkron("", kd, s.nama_folder if s else "", u.bagian, u.rel, u.kind, u.tujuan, len(files),
                             baru_di_g=baru, yakin=yakin, catatan=list(cat))
            if u.sumber == "CLOSING":
                b.catatan.insert(0, "folder Closing")
            if not kd:
                b.status, b.belum_di_d = "TANPA TOKO", len(files)
            else:
                isi = tujuan.isi(kd)
                if isi is None:
                    b.status, b.belum_di_d = "FOLDER TOKO BELUM ADA", len(files)
                else:
                    for f in files:
                        uk = isi.get(os.path.basename(f).lower())
                        if uk is None:
                            b.belum_di_d += 1
                        elif cek_ukuran:
                            try:
                                if os.path.getsize(finder.g.full(f)) not in uk:
                                    b.versi_beda += 1
                            except OSError:
                                pass
                    b.status = ("BELUM DI D" if b.belum_di_d == len(files) else
                                "SEBAGIAN DI D" if b.belum_di_d else
                                "ADA VERSI BEDA" if b.versi_beda else "SUDAH DI D")
                    if b.versi_beda and b.status != "ADA VERSI BEDA":
                        b.catatan.insert(0, f"{b.versi_beda} file versi beda")
            out.append(b)
    out = _rapikan(out)
    out.sort(key=lambda b: (not b.perlu_tindakan, URUT.get(b.status, 99), b.kode or "9999999", b.bagian, b.rel))
    return HasilSinkron(out, waktu, waktu_lama, semua_file)


def _rapikan(rows: list[BarisSinkron]) -> list[BarisSinkron]:
    """Wilayah luar cabang (Kaltim dst.) ditandai, dan file lepas TANPA TOKO dalam satu folder digabung 1 baris
    (mis. ratusan foto di '8. SHM\\SHM Foto CEK')."""
    out, grup = [], {}
    for b in rows:
        if any(LUAR_CABANG.match(s) for s in b.rel.split("\\")):
            b.status = "LUAR CABANG"
            out.append(b)
        elif b.status == "TANPA TOKO" and b.kind == "file":
            folder = b.rel.rsplit("\\", 1)[0]
            g = grup.get(folder)
            if g is None:
                g = grup[folder] = BarisSinkron("TANPA TOKO", "", "", b.bagian, folder, "folder", b.usulan_tujuan,
                                                catatan=["file lepas tanpa toko di folder ini"])
                out.append(g)
            g.jumlah_file += b.jumlah_file
            g.belum_di_d += b.belum_di_d
            g.baru_di_g += b.baru_di_g
        else:
            out.append(b)
    for g in grup.values():
        if g.jumlah_file > 1:
            g.catatan[0] = f"{g.jumlah_file} file lepas tanpa toko di folder ini"
    return out


def tulis_laporan(h: HasilSinkron, log_dir: str) -> str:
    os.makedirs(log_dir, exist_ok=True)
    p = os.path.join(log_dir, f"sinkron_{h.waktu:%Y-%m-%d_%H%M}.csv")
    with open(p, "w", newline="", encoding="utf-8-sig") as f:
        w = csv.writer(f)
        w.writerow(KOLOM)
        w.writerows(b.row() for b in h.baris if b.status != "KOSONG")
    h.path_csv = p
    return p

"""Ingatan otomatis: setiap baris yang berhasil di-copy dicatat, lalu dipakai seperti CSV pemetaan.

Toko baru cukup dicek & di-copy sekali; berikutnya sumber yang sama langsung YAKIN dengan nama folder yang sama.
File: <folder data>\\ingatan.csv  (boleh dibuka / diedit di Excel; hapus barisnya untuk 'melupakan').
Kolom: waktu, kode, toko, bagian, kind, sumber, tujuan.  Baris ganda (kode+sumber+kind) -> yang terbaru dipakai.
"""
from __future__ import annotations

import csv
import datetime as dt
import os

from .pemetaan import BarisPemetaan, load_pemetaan

KOLOM = ["waktu", "kode", "toko", "bagian", "kind", "sumber", "tujuan"]
HASIL_DIINGAT = ("copied", "replaced", "skip (sudah ada)")
ASAL = "INGATAN"


def catat(path: str, baris: list[dict]) -> int:
    """Tambah baris {kode, toko, bagian, kind, sumber, tujuan}. -> jumlah yang ditulis."""
    if not baris:
        return 0
    baru = not os.path.exists(path)
    waktu = dt.datetime.now().strftime("%Y-%m-%d %H:%M")
    os.makedirs(os.path.dirname(path) or ".", exist_ok=True)
    with open(path, "a", encoding="utf-8-sig" if baru else "utf-8", newline="") as f:
        w = csv.DictWriter(f, fieldnames=KOLOM)
        if baru:
            w.writeheader()
        for b in baris:
            w.writerow({"waktu": waktu, **{k: b.get(k, "") for k in KOLOM[1:]}})
    return len(baris)


def baca(path: str) -> dict[str, list[dict]]:
    """kode -> baris terbaru per (sumber, kind)."""
    if not path or not os.path.isfile(path):
        return {}
    akhir: dict[tuple[str, str, str], dict] = {}
    with open(path, encoding="utf-8-sig", newline="") as f:
        for r in csv.DictReader(f):
            kode, src = (r.get("kode") or "").strip(), (r.get("sumber") or "").strip().strip("\\")
            if not kode or not src or not (r.get("tujuan") or "").strip():
                continue
            akhir[(kode, src.lower(), (r.get("kind") or "").strip())] = {**r, "sumber": src}
    out: dict[str, list[dict]] = {}
    for (kode, _, _), r in akhir.items():
        out.setdefault(kode, []).append(r)
    return out


def ke_pemetaan(rows: dict[str, list[dict]]) -> dict[str, list[BarisPemetaan]]:
    out: dict[str, list[BarisPemetaan]] = {}
    for kode, lst in rows.items():
        for r in lst:
            lepas = (r.get("kind") or "") == "lepas"
            out.setdefault(kode, []).append(BarisPemetaan(
                kode=kode, toko=r.get("toko", ""),
                bagian=(r.get("bagian") or "") + (" (file lepas)" if lepas else ""),
                sumber_raw=r["sumber"], sumber=[r["sumber"]], status="OK",
                catatan=f"dicopy {r.get('waktu', '')}".strip(), copy=True,
                tujuan=r["tujuan"].strip(), asal=ASAL))
    return out


def gabung(pem: dict[str, list[BarisPemetaan]], ingat: dict[str, list[BarisPemetaan]]):
    """Ingatan menang atas CSV untuk sumber yang sama (keputusan terakhir user)."""
    hasil = {k: list(v) for k, v in pem.items()}
    for kode, rows in ingat.items():
        kunci = {(s.lower(), b.lepas) for b in rows for s in b.sumber}
        lama = []
        for b in hasil.get(kode, []):
            sisa = [s for s in b.sumber if (s.lower(), b.lepas) not in kunci]
            if b.sumber and not sisa:
                continue                                # seluruh sumber baris CSV ini sudah ada di ingatan
            if len(sisa) != len(b.sumber):
                b = BarisPemetaan(**{**b.__dict__, "sumber": sisa})
            lama.append(b)
        hasil[kode] = lama + rows
    return hasil


def muat_pengetahuan(csv_path: str, ingatan_path: str, basis_g: str):
    """CSV pemetaan (kalau ada) + ingatan otomatis."""
    return gabung(load_pemetaan(csv_path, basis_g), ke_pemetaan(baca(ingatan_path)))

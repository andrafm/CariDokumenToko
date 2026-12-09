"""Pengetahuan awal: pemetaan_copy.csv (sudah divalidasi user).

Kolom: Kode, Nama folder toko (tujuan), Bagian / folder dalam toko, Sumber di Drive G (copy utuh),
       Dasar jenis/tahun, Status, Catatan, Copy?, Nama folder tujuan (final)
Sumber bisa berupa beberapa path digabung ' | ' (PSM: path ke-2 dst relatif ke '3. PSM').
"""
from __future__ import annotations

import csv
import os
from dataclasses import dataclass, field

AWALAN_SINGKAT = "G:\\...\\Store Development SBY\\"
SAMBUNGAN_RUSAK = "legalitas10. PBB\\"          # 33 baris CSV: '...\\legalitas' + '10. PBB\\...' tersambung


@dataclass
class BarisPemetaan:
    kode: str
    toko: str
    bagian: str
    sumber_raw: str
    sumber: list[str] = field(default_factory=list)   # path relatif dari basis G
    dasar: str = ""
    status: str = ""
    catatan: str = ""
    copy: bool = False
    tujuan: str = ""
    baris: int = 0
    asal: str = "CSV"          # CSV (pemetaan_copy.csv) | INGATAN (dicatat otomatis setelah copy)

    @property
    def lepas(self) -> bool:
        return "file lepas" in self.bagian.lower()


def normalisasi_sumber(raw: str, basis_g: str) -> list[str]:
    out = []
    basis = basis_g.rstrip("\\") + "\\"
    for i, p in enumerate(raw.split(" | ")):
        p = p.strip()
        if not p or p.startswith("(") or p == "-":
            continue
        ix = p.find(SAMBUNGAN_RUSAK)
        if ix >= 0:
            p = p[ix + len("legalitas"):]
        if p.startswith(AWALAN_SINGKAT):
            p = p[len(AWALAN_SINGKAT):]
        elif p.lower().startswith(basis.lower()):
            p = p[len(basis):]
        elif len(p) > 2 and p[1] == ":":
            continue                                    # path drive lain: abaikan
        if i > 0 and not p.startswith("3. PSM"):
            p = "3. PSM\\" + p
        out.append(p.strip("\\"))
    return out


def load_pemetaan(path: str, basis_g: str) -> dict[str, list[BarisPemetaan]]:
    hasil: dict[str, list[BarisPemetaan]] = {}
    if not path or not os.path.isfile(path):
        return hasil
    with open(path, encoding="utf-8-sig", newline="") as f:
        for i, r in enumerate(csv.DictReader(f), 2):
            kode = (r.get("Kode") or "").strip()
            if not kode:
                continue
            raw = r.get("Sumber di Drive G (copy utuh)") or ""
            b = BarisPemetaan(
                kode=kode,
                toko=(r.get("Nama folder toko (tujuan)") or "").strip(),
                bagian=(r.get("Bagian / folder dalam toko") or "").strip(),
                sumber_raw=raw,
                sumber=normalisasi_sumber(raw, basis_g),
                dasar=(r.get("Dasar jenis/tahun") or "").strip(),
                status=(r.get("Status") or "").strip(),
                catatan=(r.get("Catatan") or "").strip(),
                copy=(r.get("Copy?") or "").strip().upper() == "YA",
                tujuan=(r.get("Nama folder tujuan (final)") or "").strip(),
                baris=i,
            )
            hasil.setdefault(kode, []).append(b)
    return hasil


def pemilik_path(pemetaan: dict[str, list[BarisPemetaan]]) -> dict[tuple[str, bool], set[str]]:
    """(path huruf kecil, lepas) -> kode toko yang memakai path itu (baris Copy?=YA)."""
    out: dict[tuple[str, bool], set[str]] = {}
    for kode, rows in pemetaan.items():
        for b in rows:
            if b.copy:
                for s in b.sumber:
                    out.setdefault((s.lower(), b.lepas), set()).add(kode)
    return out

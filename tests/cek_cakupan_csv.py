"""Uji wajib tahap 2: untuk semua kode di CSV, hasil mesin cari harus mencakup baris Copy?=YA.

Jalankan:  python tests\\cek_cakupan_csv.py
Hasil:
  - OTOMATIS saja (tanpa CSV)   : seberapa banyak yang ketemu sendiri dari G
  - GABUNG (otomatis + CSV)     : harus 100%
Rincian selisih ditulis ke log\\cakupan_csv.csv
"""
import csv
import os
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)

from core.config import load_config  # noqa: E402
from core.excel_reader import load_stores  # noqa: E402
from core.finder import LEPAS_RE, Finder, luar_cabang  # noqa: E402
from core.g_index import GIndex  # noqa: E402
from core.pemetaan import load_pemetaan  # noqa: E402


def siapkan():
    cfg = load_config()
    stores = load_stores(cfg["excel_path"], cfg.get("excel_sheet")).stores
    g = GIndex.load_or_scan(cfg["basis_g"], os.path.join(ROOT, "cache", "g_index.json"), max_umur_jam=1)
    pem = load_pemetaan(cfg["pemetaan_csv"], cfg["basis_g"])
    return Finder(g, stores, pem), pem


def tanpa_file_lepas(finder, src):
    n = finder.g.get(src)
    return n is not None and not any(LEPAS_RE.search(f) for f in n.files)


def cakupan(finder, pem, pakai_csv):
    baris = []
    for kode, rows in sorted(pem.items()):
        h = finder.cari(kode, pakai_csv=pakai_csv)
        kunci = {k.kunci: k for k in h.kandidat}
        folder_auto = [k.rel.lower() + "\\" for k in h.kandidat if k.kind == "folder"]
        for b in rows:
            if not b.copy:
                continue
            for src in b.sumber:
                key = (src.lower(), b.lepas)
                if luar_cabang(src):                         # mis. 'Slamet Riyadi SMD': sengaja dibuang
                    baris.append([kode, b.tujuan, src, b.lepas, "LUAR CABANG", "", luar_cabang(src)])
                elif key in kunci:
                    k = kunci[key]
                    hasil = "ADA" if k.yakin else "ADA-RAGU"
                    baris.append([kode, b.tujuan, src, b.lepas, hasil, f"{k.skor:.2f}",
                                  " ".join(f"{a}:{v:.2f}" for a, v in k.toko_lain)])
                elif b.lepas and (src.lower() + "\\legalitas", False) in kunci:
                    baris.append([kode, b.tujuan, src, b.lepas, "ADA", "", "via subfolder legalitas"])
                elif b.lepas and tanpa_file_lepas(finder, src):
                    baris.append([kode, b.tujuan, src, b.lepas, "KOSONG", "", "tidak ada file legalitas lepas"])
                elif finder.g.get(src) is not None and not finder.g.files_recursive(src):
                    baris.append([kode, b.tujuan, src, b.lepas, "KOSONG", "", "folder kosong di G"])
                elif any(src.lower().startswith(p) for p in folder_auto):
                    baris.append([kode, b.tujuan, src, b.lepas, "INDUK", "", ""])
                else:
                    sc, unit = None, None
                    for u, s in zip(finder.units(), finder._hitung_skor()):
                        if (u.rel.lower(), u.kind == "lepas") == key:
                            sc, unit = s, u
                            break
                    urut = sorted((sc or {}).items(), key=lambda x: -x[1])
                    info = "bukan unit" if sc is None else " ".join(f"{a}:{v:.2f}" for a, v in urut[:4])
                    hasil = "HILANG"
                    fit = finder._fitur.get(kode)
                    if unit and fit and not fit.mungkin_tahun(unit.tahun):
                        hasil = "CSV-DIRAGUKAN"                 # toko sudah tutup sebelum tahun dokumen
                        info = f"toko tutup {fit.tahun_tutup}, dokumen {unit.tahun} | " + info
                    elif urut and urut[0][0] != kode and urut[0][1] >= 0.8 and urut[0][1] > sc.get(kode, 0) + 0.1:
                        hasil = "CSV-DIRAGUKAN"                 # toko lain jauh lebih cocok
                    baris.append([kode, b.tujuan, src, b.lepas, hasil, "", info])
    return baris


def ringkas(nama, baris):
    n = len(baris)
    c = {}
    for b in baris:
        c[b[4]] = c.get(b[4], 0) + 1
    ada = c.get("ADA", 0) + c.get("ADA-RAGU", 0)
    nyata = n - c.get("KOSONG", 0)
    print(f"{nama}: {n} sumber | " + " | ".join(f"{k} {v}" for k, v in sorted(c.items()))
          + f" | tercakup {ada / nyata * 100:.1f}% (tanpa KOSONG)")
    return c


def main():
    t = time.time()
    finder, pem = siapkan()
    print(f"unit sumber di G: {len(finder.units())}  ({time.time() - t:.1f}s)")
    t = time.time()
    auto = cakupan(finder, pem, False)
    print(f"cari semua kode: {time.time() - t:.1f}s")
    ringkas("OTOMATIS", auto)
    gab = cakupan(finder, pem, True)
    c = ringkas("GABUNG  ", gab)
    os.makedirs(os.path.join(ROOT, "log"), exist_ok=True)
    out = os.path.join(ROOT, "log", "cakupan_csv.csv")
    with open(out, "w", newline="", encoding="utf-8-sig") as f:
        w = csv.writer(f)
        w.writerow(["kode", "tujuan", "sumber", "lepas", "hasil_otomatis", "skor", "toko_lain/skor"])
        w.writerows(auto)
    print("rincian:", out)
    return c.get("HILANG", 0) + c.get("INDUK", 0)


if __name__ == "__main__":
    sys.exit(1 if main() else 0)

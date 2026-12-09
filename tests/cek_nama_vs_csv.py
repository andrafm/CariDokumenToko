"""Bandingkan nama folder dari Excel vs kolom 'Nama folder toko (tujuan)' di pemetaan_copy.csv."""
import csv
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)
from core.config import load_config  # noqa: E402
from core.excel_reader import load_stores  # noqa: E402

cfg = load_config()
by = load_stores(cfg["excel_path"], cfg.get("excel_sheet")).by_kode
csv_nama = {}
with open(cfg["pemetaan_csv"], encoding="utf-8-sig") as f:
    for r in csv.DictReader(f):
        csv_nama[r["Kode"]] = r["Nama folder toko (tujuan)"].strip()
beda = [(k, v, by[k].nama_folder) for k, v in sorted(csv_nama.items()) if k in by and by[k].nama_folder != v]
print(f"{len(csv_nama)} toko di CSV, {len(beda)} nama folder beda:")
for k, a, b in beda:
    print(f"  {k}\n    CSV  : {a}\n    Excel: {b}")
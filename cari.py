"""Coba mesin cari tanpa GUI (tahap 2). BACA SAJA, tidak copy apa pun.

    python cari.py 3031004            -> kandidat dokumen toko 3031004
    python cari.py 3031004 --scan     -> scan ulang G dulu (abaikan cache)
    python cari.py 3031004 --tanpa-csv
    python cari.py 3031004 --pdf      -> tahap 3: baca isi PDF/xlsx untuk tahun & jenis
"""
import os
import sys

ROOT = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, ROOT)

from core.config import load_config  # noqa: E402
from core.excel_reader import load_stores  # noqa: E402
from core.finder import Finder  # noqa: E402
from core.g_index import GIndex  # noqa: E402
from core.pemetaan import load_pemetaan  # noqa: E402
from core.periode import PenentuPeriode  # noqa: E402


def main(argv):
    kode = [a for a in argv if not a.startswith("--")]
    if not kode:
        print(__doc__)
        return 1
    cfg = load_config()
    stores = load_stores(cfg["excel_path"], cfg.get("excel_sheet")).stores
    cache = os.path.join(ROOT, "cache", "g_index.json")
    g = GIndex(cfg["basis_g"]).scan() if "--scan" in argv else GIndex.load_or_scan(cfg["basis_g"], cache)
    if "--scan" in argv:
        g.save(cache)
    pem = {} if "--tanpa-csv" in argv else load_pemetaan(cfg.get("pemetaan_csv"), cfg["basis_g"])
    f = Finder(g, stores, pem)
    penentu = PenentuPeriode(g, os.path.join(ROOT, "cache", "periode.json")) if "--pdf" in argv else None
    for k in kode:
        h = f.cari(k)
        if penentu:
            f.lengkapi_periode(h, penentu, lambda i, n, rel: print(f"  baca isi {i + 1}/{n}: {rel[-60:]}"))
        print("=" * 100)
        if h.store is None:
            print(f"Kode {k} tidak ada di Excel. Tambah barisnya di Excel lalu simpan.")
            continue
        print(f"{h.store.kode}  {h.store.nama_folder}   [{h.store.status}]   G discan {g.scanned_at:%d-%m-%Y %H:%M}")
        for i in h.info:
            print("  info:", i)
        for c in h.kandidat:
            tanda = "[x]" if c.centang else "[ ]"
            yakin = "YAKIN" if c.yakin else "RAGU "
            print(f"{tanda} {yakin} {c.skor:.2f} {c.bagian:9} -> {c.tujuan:34} {c.kind:6} {c.jumlah_file:3} file | {c.rel}")
            for cat in c.catatan + c.dasar:
                print(f"{'':22}- {cat}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

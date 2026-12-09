"""Tahap 3: bandingkan nama periode hasil baca isi file dengan 'Nama folder tujuan (final)' di CSV.

Jalankan:  python tests\\cek_periode_csv.py            (semua; pertama kali lama karena baca file dari G)
           python tests\\cek_periode_csv.py 3031004    (kode tertentu)
Kunci jawaban paling kuat = baris CSV Status OK (user sudah buka PDF).
Yang penting: BEDA tanpa tanda CEK (salah diam-diam) harus sedikit sekali.
Rincian: log\\periode_vs_csv.csv
"""
import csv
import os
import re
import sys
import time
from collections import Counter

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)
sys.path.insert(0, os.path.join(ROOT, "tests"))

from cek_cakupan_csv import siapkan  # noqa: E402
from core.finder import _sumber_dari_rel  # noqa: E402
from core.periode import PenentuPeriode  # noqa: E402

PERIODE_RE = re.compile(r"^(20\d\d) ")


def norm(n):
    return re.sub(r"\s+", " ", n.upper().replace("(+ RENOVASI?)", "")).strip()


def main(argv):
    finder, pem = siapkan()
    pen = PenentuPeriode(finder.g, os.path.join(ROOT, "cache", "periode.json"))
    units = {(u.rel.lower(), u.kind): u for u in finder.units()}
    tugas = []
    for kode, rows in sorted(pem.items()):
        if argv and kode not in argv:
            continue
        for b in rows:
            if b.copy and PERIODE_RE.match(b.tujuan) and len(b.sumber) == 1 and b.sumber[0].startswith("4. SIMBIS"):
                tugas.append((kode, b))
    print(f"{len(tugas)} baris periode di CSV")
    out, c_all, c_ok = [], Counter(), Counter()
    t0 = time.time()
    for i, (kode, b) in enumerate(tugas):
        rel = b.sumber[0]
        u = units.get((rel.lower(), "folder"))
        sumber, tahun_f = (u.sumber, u.tahun) if u else _sumber_dari_rel(rel)
        jenis0, dasar0 = (u.jenis, u.dasar_jenis) if u else ("", "")
        if not u:
            jenis0 = {"NEW STORE": "TOKO BARU", "RENOVASI": "RENOVASI", "CLOSING": "CLOSING"}.get(sumber, "")
        h = pen.tentukan(rel, sumber, tahun_f, jenis0, dasar0)
        saran = h.nama(tp25=sumber == "TP")
        a, e = norm(saran), norm(b.tujuan)
        if a == e:
            hasil = "SAMA"
        elif a[:4] == e[:4]:
            hasil = "TAHUN SAMA, JENIS/RENOV BEDA"
        else:
            hasil = "TAHUN BEDA"
        if hasil != "SAMA":
            hasil += " (ditandai CEK)" if not h.yakin else " (TIDAK ditandai)"
        c_all[hasil] += 1
        if b.status == "OK":
            c_ok[hasil] += 1
        out.append([kode, rel, b.status, b.tujuan, saran, hasil, " | ".join(h.cek), " | ".join(h.dasar)])
        if (i + 1) % 50 == 0:
            print(f"  {i + 1}/{len(tugas)}  {time.time() - t0:.0f}s", flush=True)
            pen.simpan_cache()
    pen.simpan_cache()
    for nama, c in (("SEMUA baris", c_all), ("Status OK saja", c_ok)):
        n = sum(c.values()) or 1
        print(f"== {nama}: {sum(c.values())}")
        for k, v in c.most_common():
            print(f"   {v:4}  {v / n * 100:5.1f}%  {k}")
    p = os.path.join(ROOT, "log", "periode_vs_csv.csv")
    os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, "w", newline="", encoding="utf-8-sig") as f:
        w = csv.writer(f)
        w.writerow(["kode", "sumber", "status_csv", "nama_csv", "saran_aplikasi", "hasil", "cek", "dasar"])
        w.writerows(out)
    print("rincian:", p, f"({time.time() - t0:.0f}s)")


if __name__ == "__main__":
    main(sys.argv[1:])

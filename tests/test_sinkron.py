"""Tes tahap 6 (mode sinkron, hanya laporan). G palsu + tujuan palsu di temp."""
import os
import shutil
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from core.finder import Finder  # noqa: E402
from core.g_index import GIndex  # noqa: E402
from core.sinkron import simpan_snapshot, sinkron, tulis_laporan  # noqa: E402
from tests.test_finder import FILES, STORES  # noqa: E402

PSM = r"3. PSM\SURABAYA\MANUKAN WETAN SURABAYA - PSM 2024.pdf"
RET = r"4. SIMBIS\SIMBIS\2. Rekontrak&Rentermin\Surabaya\2026\RETERMIN\20. Manukan Wetan"


def tulis(p, isi="x"):
    os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, "w") as f:
        f.write(isi)


class SinkronTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.gdir = os.path.join(self.tmp, "G")
        for rel in FILES:
            tulis(os.path.join(self.gdir, rel))
        self.d = os.path.join(self.tmp, "D")
        toko = os.path.join(self.d, "3031004. RAYA MANUKAN WETAN")
        tulis(os.path.join(toko, "2. PSM", "MANUKAN WETAN SURABAYA - PSM 2024.pdf"))     # sudah ada, sama
        tulis(os.path.join(toko, "2026 RETERMIN", "PO.pdf"), "versi lain")              # sebagian, beda ukuran
        self.snap = os.path.join(self.tmp, "cache", "snap.json")

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def jalan(self):
        g = GIndex(self.gdir).scan()
        return sinkron(Finder(g, STORES), self.d, self.snap)

    def baris(self, h, rel, kind="folder"):
        return [b for b in h.baris if b.rel == rel and b.kind == kind]

    def test_status(self):
        sebelum = sorted(os.listdir(self.d))
        h = self.jalan()
        self.assertEqual(self.baris(h, PSM, "file")[0].status, "SUDAH DI D")
        r = self.baris(h, RET)[0]
        self.assertEqual((r.kode, r.status, r.belum_di_d), ("3031004", "SEBAGIAN DI D", 2))
        self.assertIn("1 file versi beda", r.catatan)
        kr = [b for b in h.baris if b.kode == "3031002"]
        self.assertTrue(kr and all(b.status == "FOLDER TOKO BELUM ADA" for b in kr))
        self.assertTrue(self.baris(h, PSM, "file")[0].perlu_tindakan is False)
        self.assertEqual(sorted(os.listdir(self.d)), sebelum)          # D tidak diubah
        self.assertIsNone(h.snapshot_lama)

    def test_baru_di_g_sejak_sinkron_lalu(self):
        h1 = self.jalan()
        simpan_snapshot(self.snap, h1.files, h1.waktu)
        self.assertEqual(sum(b.baru_di_g for b in h1.baris), 0)
        tulis(os.path.join(self.gdir, r"3. PSM\SURABAYA\MANUKAN WETAN SURABAYA - PSM 2026.pdf"))
        h2 = self.jalan()
        baru = [b for b in h2.baris if b.baru_di_g]
        self.assertEqual([(b.rel.rsplit("\\", 1)[-1], b.kode, b.status) for b in baru],
                         [("MANUKAN WETAN SURABAYA - PSM 2026.pdf", "3031004", "BELUM DI D")])
        self.assertIsNotNone(h2.snapshot_lama)

    def test_laporan_csv(self):
        h = self.jalan()
        p = tulis_laporan(h, os.path.join(self.tmp, "log"))
        with open(p, encoding="utf-8-sig") as f:
            teks = f.read()
        self.assertTrue(teks.startswith("status,baru_di_g,kode"))
        self.assertIn("SEBAGIAN DI D", teks)


if __name__ == "__main__":
    unittest.main()

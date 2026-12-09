"""Tes ingatan otomatis: catat setelah copy -> dipakai seperti CSV (folder G palsu di temp)."""
import os
import shutil
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from core import ingatan  # noqa: E402
from core.excel_reader import Store  # noqa: E402
from core.finder import Finder  # noqa: E402
from core.g_index import GIndex  # noqa: E402
from core.pemetaan import BarisPemetaan  # noqa: E402

BARU = r"4. SIMBIS\SIMBIS\1. New Store\2026\1. Januari\3. Contoh Baru Gresik"
LAIN = r"3. PSM\GRESIK\CONTOH BARU GRESIK - PSM 2026.pdf"


class IngatanTest(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp()
        self.csv = os.path.join(self.dir, "data", "ingatan.csv")

    def tearDown(self):
        shutil.rmtree(self.dir, ignore_errors=True)

    def baris(self, tujuan, src=BARU, kind="folder", kode="3031999"):
        return {"kode": kode, "toko": "3031999. CONTOH BARU", "bagian": "SIMBIS", "kind": kind,
                "sumber": src, "tujuan": tujuan}

    def test_catat_baca_yang_terbaru_menang(self):
        self.assertEqual(ingatan.catat(self.csv, [self.baris("2026 TOKO BARU")]), 1)
        ingatan.catat(self.csv, [self.baris("2026 TOKO BARU + RENOVASI")])
        rows = ingatan.baca(self.csv)["3031999"]
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0]["tujuan"], "2026 TOKO BARU + RENOVASI")
        with open(self.csv, encoding="utf-8-sig") as f:
            self.assertTrue(f.readline().startswith("waktu,kode"))

    def test_lepas_jadi_bagian_file_lepas(self):
        ingatan.catat(self.csv, [self.baris("1. LEGALITAS", kind="lepas")])
        b = ingatan.ke_pemetaan(ingatan.baca(self.csv))["3031999"][0]
        self.assertTrue(b.lepas)
        self.assertEqual((b.status, b.copy, b.asal), ("OK", True, "INGATAN"))

    def test_ingatan_menang_atas_csv_sumber_sama(self):
        csv_rows = {"3031999": [
            BarisPemetaan("3031999", "", "SIMBIS", BARU, [BARU], "", "CEK PDF", "", True, "2026 CEK JENIS", 2),
            BarisPemetaan("3031999", "", "PSM", LAIN, [LAIN], "", "OK", "", True, "2. PSM", 3)]}
        ingatan.catat(self.csv, [self.baris("2026 TOKO BARU")])
        hasil = ingatan.gabung(csv_rows, ingatan.ke_pemetaan(ingatan.baca(self.csv)))["3031999"]
        tujuan = {(b.sumber[0], b.asal): b.tujuan for b in hasil}
        self.assertEqual(tujuan, {(LAIN, "CSV"): "2. PSM", (BARU, "INGATAN"): "2026 TOKO BARU"})

    def test_finder_toko_baru_jadi_yakin_ingat(self):
        g_dir = os.path.join(self.dir, "G")
        for rel in (BARU + r"\Simbis New Store - Contoh Baru.pdf", LAIN):
            p = os.path.join(g_dir, rel)
            os.makedirs(os.path.dirname(p), exist_ok=True)
            open(p, "w").close()
        g = GIndex(g_dir).scan()
        stores = [Store(kode="3031999", nama_baru="Jalan Contoh Baru", nama_lama="PB Contoh Gresik",
                        kota="GRESIK KAB")]
        ingatan.catat(self.csv, [self.baris("2026 TOKO BARU KHUSUS")])
        pem = ingatan.muat_pengetahuan("", self.csv, g_dir)
        k = {kd.rel: kd for kd in Finder(g, stores, pem).cari("3031999").kandidat}[BARU]
        self.assertEqual(k.tujuan, "2026 TOKO BARU KHUSUS")
        self.assertTrue(k.yakin and k.centang and k.dari_csv)
        self.assertEqual(k.asal_csv, "INGATAN")
        self.assertTrue(k.catatan[0].startswith("INGATAN: dicopy"))


if __name__ == "__main__":
    unittest.main()

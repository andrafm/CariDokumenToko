"""Tes tahap 1. Jalankan:  python -m unittest discover -s tests -v"""
import csv
import datetime as dt
import os
import sys
import tempfile
import time
import unittest

import openpyxl

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)

from core.config import load_config  # noqa: E402
from core.excel_reader import EXCEL_EPOCH, StoreRepository, load_stores  # noqa: E402

HEADER = ["No.", "RH", "AC", "Kode Toko Lama", "Kode Toko Baru", "Nama Toko Lama", "Nama Toko Baru",
          "Cabang", "Tahun GO", "Existing", "Region", "Kota/Kabupaten", "Kecamatan", "CLUSTER",
          "UMK CLASS", "CLASS TOKO", "Plat Kendaraan", "Tanggal GO (PLAN)", "Tanggal GO (REALISASI)",
          "Tanggal Tutup Toko", "Jenis Toko", "Cabang", "Jam Operasional", "Total Jam Operasional",
          "Alamat Toko"]


def make_xlsx(path, rows):
    wb = openpyxl.Workbook()
    ws = wb.active
    ws.title = "Cabang Surabaya"
    ws.append(["BASIS DATA TOKO"])
    ws.append([])
    ws.append([])
    ws.append([None] + HEADER)
    for r in rows:
        line = [None] * (len(HEADER) + 1)
        for k, v in r.items():
            line[HEADER.index(k) + 1] = v
        ws.append(line)
    wb.save(path)


def row(kode, nama, tutup="-", lama="X01", nama_lama=None):
    return {"Kode Toko Baru": kode, "Nama Toko Baru": nama, "Nama Toko Lama": nama_lama or nama,
            "Kode Toko Lama": lama, "Tanggal Tutup Toko": tutup, "Jenis Toko": "REG"}


class SyntheticTests(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp()
        self.path = os.path.join(self.dir, "list.xlsx")

    def test_kode_baru_tanpa_batas_range(self):
        make_xlsx(self.path, [row(3031002, "Raya Kali Rungkut"), row(3031366, "Jalan Raya Baureno 2"),
                              row(3031367, "Toko Baru A"), row(3031400, "Toko Baru B"),
                              row(3039999, "Toko Jauh"), row(3032007, "PB Raya Tanjung Pakunden ")])
        repo = StoreRepository(self.path, "Cabang Surabaya")
        for k in ("3031367", "3031400", "3039999"):
            self.assertIsNotNone(repo.get(k), k)
        self.assertEqual(repo.get("3032007").nama_folder, "3032007. PB RAYA TANJUNG PAKUNDEN (FRC)")

    def test_baris_baru_terbaca_setelah_excel_diupdate(self):
        make_xlsx(self.path, [row(3031366, "Jalan Raya Baureno 2")])
        repo = StoreRepository(self.path, "Cabang Surabaya")
        self.assertIsNone(repo.get("3031368"))
        time.sleep(1.1)
        make_xlsx(self.path, [row(3031366, "Jalan Raya Baureno 2"), row(3031368, "Toko Besok")])
        self.assertTrue(repo.changed())
        self.assertEqual(repo.get("3031368").nama_baru, "Toko Besok")

    def test_status_tutup(self):
        make_xlsx(self.path, [row(3031003, "Buduran", tutup=43312), row(3031002, "Kali Rungkut", tutup="-"),
                              row(3031005, "Kosong", tutup=None)])
        by = load_stores(self.path, "Cabang Surabaya").by_kode
        self.assertFalse(by["3031003"].aktif)
        self.assertEqual(by["3031003"].tanggal_tutup, EXCEL_EPOCH + dt.timedelta(days=43312))
        self.assertTrue(by["3031002"].aktif)
        self.assertTrue(by["3031005"].aktif)
        self.assertEqual(by["3031003"].nama_folder, "3031003. BUDURAN (CLOSE)")

    def test_peringatan(self):
        make_xlsx(self.path, [row(3031002, "A"), row(3031002, "A dobel"), row(303100, "enam digit"),
                              row(None, "tanpa kode")])
        res = load_stores(self.path, "Cabang Surabaya")
        self.assertEqual([s.kode for s in res.stores], ["3031002"])
        self.assertEqual(len(res.warnings), 3)

    def test_rencana_tutup_masih_aktif(self):
        besok = (dt.date.today() + dt.timedelta(days=30) - EXCEL_EPOCH).days
        make_xlsx(self.path, [row(3031116, "RA Kartini Sidomoro", tutup=besok)])
        s = load_stores(self.path, "Cabang Surabaya").by_kode["3031116"]
        self.assertTrue(s.aktif)
        self.assertTrue(s.status.startswith("AKTIF (rencana tutup"))
        self.assertEqual(s.nama_folder, "3031116. RA KARTINI SIDOMORO")

    def test_awalan_planet_ban_dibuang(self):
        make_xlsx(self.path, [row(3031003, "Planet Ban - Buduran", tutup=43312)])
        self.assertEqual(load_stores(self.path, "Cabang Surabaya").by_kode["3031003"].nama_folder,
                         "3031003. BUDURAN (CLOSE)")

    def test_baris_kosong_di_tengah_tidak_menghentikan(self):
        rows = [row(3031001, "A")] + [{}] * 50 + [row(3031400, "Setelah 50 baris kosong")]
        make_xlsx(self.path, rows)
        self.assertIn("3031400", load_stores(self.path, "Cabang Surabaya").by_kode)


class RealExcelTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.cfg = load_config()
        if not os.path.isfile(cls.cfg["excel_path"]):
            raise unittest.SkipTest("Excel asli tidak ada")
        cls.res = load_stores(cls.cfg["excel_path"], cls.cfg.get("excel_sheet"))

    def test_jumlah_dan_pilot(self):
        by = self.res.by_kode
        self.assertGreaterEqual(len(by), 366)
        self.assertEqual(by["3031002"].nama_folder, "3031002. RAYA KALI RUNGKUT")
        self.assertEqual(by["3031004"].nama_folder, "3031004. RAYA MANUKAN WETAN")
        self.assertEqual(by["3031042"].nama_folder, "3031042. JALAN GAJAHMADA KALIWATES")
        self.assertIn("3031366", by)

    def test_semua_kode_csv_ada_di_excel(self):
        p = self.cfg.get("pemetaan_csv")
        if not p or not os.path.isfile(p):
            self.skipTest("pemetaan_copy.csv tidak ada")
        with open(p, encoding="utf-8-sig") as f:
            kode_csv = {r["Kode"] for r in csv.DictReader(f)}
        hilang = sorted(kode_csv - set(self.res.by_kode))
        self.assertEqual(hilang, [], f"kode di CSV tapi tidak di Excel: {hilang}")


if __name__ == "__main__":
    unittest.main()
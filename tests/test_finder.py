"""Tes tahap 2 (mesin cari). Pakai folder G palsu di temp, jadi tidak butuh drive G.
Jalankan:  python -m unittest discover -s tests -v
"""
import datetime as dt
import os
import shutil
import sys
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)

from core.excel_reader import Store  # noqa: E402
from core.finder import Finder, wadah  # noqa: E402
from core.g_index import GIndex  # noqa: E402
from core.matcher import tokens  # noqa: E402
from core.pemetaan import normalisasi_sumber  # noqa: E402

FILES = [
    r"3. PSM\SURABAYA\MANUKAN WETAN SURABAYA - PSM 2024.pdf",
    r"3. PSM\SURABAYA\KALIRUNGKUT SURABAYA - ADD 2025.pdf",
    r"3. PSM\SURABAYA\MANUKAN TAMA SURABAYA - PSM 2022.pdf",
    r"8. SHM\SURABAYA\4. DARMO INDAH TANDESKIDUL\shm.pdf",
    r"10. PBB\PBB 2026\5. Mei\5. Manukan Wetan (Proporsional) plan 29 mei\sppt.pdf",
    r"10. PBB\PBB 2026\3. Maret\3.14 Kalirungkut\sppt.pdf",
    r"4. SIMBIS\SIMBIS\2. Rekontrak&Rentermin\Surabaya\2020\07. Juli\PB Manukan Surabaya\SIMBIS - REKONTRAK PB Manukan.xlsx",
    r"4. SIMBIS\SIMBIS\2. Rekontrak&Rentermin\Surabaya\2026\RETERMIN\20. Manukan Wetan\Simbis Retermin_-_Raya Manukan Wetan SBY.pdf",
    r"4. SIMBIS\SIMBIS\2. Rekontrak&Rentermin\Surabaya\2026\RETERMIN\20. Manukan Wetan\KTP NPWP No Rekening Manukan Wetan.pdf",
    r"4. SIMBIS\SIMBIS\2. Rekontrak&Rentermin\Surabaya\2026\RETERMIN\20. Manukan Wetan\PO.pdf",
    r"4. SIMBIS\SIMBIS\2. Rekontrak&Rentermin\Surabaya\2024\Rekontrak\05. Mei\5. Kalirungkut\Simbis Rekontrak_-_Kalirungkut.pdf",
    r"4. SIMBIS\SIMBIS\2. Rekontrak&Rentermin\Surabaya\2024\Rekontrak\05. Mei\5. Kalirungkut\legalitas\SHM.pdf",
    r"4. SIMBIS\SIMBIS\2. Rekontrak&Rentermin\Surabaya\Tanpa Tahun\Manukan Wetan\x.pdf",
    r"4. SIMBIS\SIMBIS\2. Rekontrak&Rentermin\Surabaya\2024\Rekontrak\06. Juni\9. Ketintang\x.pdf",
    r"4. SIMBIS\SIMBIS\4. Project - Renovasi\2024\Proyek Percepatan Renovasi\3. Gatsu Jodipan\rab.pdf",
    r"4. SIMBIS\SIMBIS\5. Project Tax planing\Tax Planing\Tahap 2\SIMBIS DONE\10. Kalirungkut\Simbis Retermin_-_Kalirungkut.pdf",
]


def st(kode, baru, lama="", kota="SURABAYA KOTA", tutup=None):
    return Store(kode=kode, nama_baru=baru, nama_lama=lama, kota=kota,
                 tutup_ada=tutup is not None, tanggal_tutup=tutup)


STORES = [
    st("3031002", "Raya Kali Rungkut", "Raya Kali Rungkut"),
    st("3031004", "Raya Manukan Wetan", "Planet Ban - Manukan"),
    st("3031111", "Manukan Tama Manukankulon", "PB Manukan Tama"),
    st("3031008", "Darmo Indah Tandeskidul", "Planet Ban - Darmo Indah"),
    st("3031011", "Gatot Subroto Jodipan", "Planet Ban - Gatot Subroto", kota="MALANG KOTA"),
    st("3031040", "Ketintang", "Planet Ban - Ketintang", tutup=dt.date(2021, 4, 19)),
    st("3031267", "Jalan Ketintang Gayungan", "PB Ketintang Surabaya"),
]


class FinderTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.dir = tempfile.mkdtemp()
        for rel in FILES:
            p = os.path.join(cls.dir, rel)
            os.makedirs(os.path.dirname(p), exist_ok=True)
            with open(p, "w") as f:
                f.write("x")
        cls.g = GIndex(cls.dir).scan()
        cls.f = Finder(cls.g, STORES)

    @classmethod
    def tearDownClass(cls):
        shutil.rmtree(cls.dir, ignore_errors=True)

    def kand(self, kode):
        return {(k.rel, k.kind): k for k in self.f.cari(kode, pakai_csv=False).kandidat}

    def test_manukan_wetan(self):
        k = self.kand("3031004")
        base = r"4. SIMBIS\SIMBIS\2. Rekontrak&Rentermin\Surabaya"
        self.assertEqual(k[(base + r"\2026\RETERMIN\20. Manukan Wetan", "folder")].tujuan, "2026 RETERMIN")
        self.assertEqual(k[(base + r"\2020\07. Juli\PB Manukan Surabaya", "folder")].tujuan, "2020 REKONTRAK")
        lepas = k[(base + r"\2026\RETERMIN\20. Manukan Wetan", "lepas")]
        self.assertEqual((lepas.tujuan, lepas.jumlah_file), ("1. LEGALITAS", 1))
        pbb = k[(r"10. PBB\PBB 2026\5. Mei\5. Manukan Wetan (Proporsional) plan 29 mei", "folder")]
        self.assertEqual(pbb.tujuan, "PEMBAYARAN PBB 2026 PROPORSIONAL")
        self.assertTrue(pbb.yakin)
        self.assertIn((r"3. PSM\SURABAYA\MANUKAN WETAN SURABAYA - PSM 2024.pdf", "file"), k)
        self.assertNotIn((r"3. PSM\SURABAYA\MANUKAN TAMA SURABAYA - PSM 2022.pdf", "file"), k)

    def test_tanpa_segmen_tahun_diabaikan(self):
        self.assertFalse(any("Tanpa Tahun" in rel for rel, _ in self.kand("3031004")))

    def test_tidak_bersarang_dan_subfolder_legalitas(self):
        k = self.kand("3031002")
        base = r"4. SIMBIS\SIMBIS\2. Rekontrak&Rentermin\Surabaya\2024\Rekontrak\05. Mei\5. Kalirungkut"
        self.assertEqual(k[(base, "folder")].tujuan, "2024 REKONTRAK")
        self.assertEqual(k[(base + r"\legalitas", "folder")].tujuan, "1. LEGALITAS")
        tp = k[(r"4. SIMBIS\SIMBIS\5. Project Tax planing\Tax Planing\Tahap 2\SIMBIS DONE\10. Kalirungkut", "folder")]
        self.assertEqual(tp.tujuan, "RETERMIN (TP25)")
        self.assertIn((r"10. PBB\PBB 2026\3. Maret\3.14 Kalirungkut", "folder"), k)

    def test_singkatan_dan_folder_proyek_percepatan(self):
        k = self.kand("3031011")
        rel = r"4. SIMBIS\SIMBIS\4. Project - Renovasi\2024\Proyek Percepatan Renovasi\3. Gatsu Jodipan"
        self.assertEqual(k[(rel, "folder")].tujuan, "2024 RENOVASI")

    def test_toko_tutup_tidak_dapat_dokumen_sesudah_tutup(self):
        rel = (r"4. SIMBIS\SIMBIS\2. Rekontrak&Rentermin\Surabaya\2024\Rekontrak\06. Juni\9. Ketintang", "folder")
        self.assertNotIn(rel, self.kand("3031040"))          # tutup 2021
        self.assertIn(rel, self.kand("3031267"))

    def test_ragu_bila_nama_kembar(self):
        f = Finder(self.g, STORES + [st("3031999", "Kalirungkut Baru", "PB Kalirungkut")])
        k = {(c.rel, c.kind): c for c in f.cari("3031002", pakai_csv=False).kandidat}
        c = k[(r"10. PBB\PBB 2026\3. Maret\3.14 Kalirungkut", "folder")]
        self.assertFalse(c.yakin)
        self.assertFalse(c.centang)
        self.assertTrue(any("3031999" in x for x in c.catatan))

    def test_kode_baru_tanpa_batas(self):
        f = Finder(self.g, STORES + [st("3031400", "Toko Baru Sekali")])
        self.assertEqual(f.cari("3031400").kandidat, [])
        self.assertIsNotNone(f.cari("3031400").store)
        self.assertIsNone(f.cari("3039998").store)

    def test_nama_template_dua_jenis_bukan_bukti(self):
        from core.finder import _jenis_dari_file
        files = ["2. SIMBIS Rekontrak & Retermin - PB XXX.xlsx", "SIMBIS - Rekontrak PB Darmo Indah SBY.pdf",
                 "PO Sewa.pdf"]
        self.assertEqual(_jenis_dari_file(files)[0], "REKONTRAK")
        self.assertEqual(_jenis_dari_file(["2. SIMBIS Rekontrak & Retermin - PB XXX.xlsx"])[0], "")

    def test_wadah_dan_token(self):
        for n in ("2024", "2023-05", "05. Mei", "01.Januari", "1. Jan", "02. Febuari", "RETERMIN", "SIMBIS DONE"):
            self.assertTrue(wadah(n), n)
        for n in ("Kalianyar", "5. Kalirungkut", "PB Manukan Surabaya"):
            self.assertFalse(wadah(n), n)
        self.assertEqual(tokens("3.14 Buduran RPLC (Banjar Kemantren)")[0], ["buduran", "banjar", "kemantren"])
        self.assertEqual(tokens("Gatsu Malang")[0], ["gatot", "subroto", "malang"])

    def test_normalisasi_sumber_csv(self):
        b = r"G:\X\Store Development SBY"
        self.assertEqual(normalisasi_sumber(
            r"3. PSM\SURABAYA\A - PSM 2012.pdf | SURABAYA\A - ADD 2025.pdf", b),
            [r"3. PSM\SURABAYA\A - PSM 2012.pdf", r"3. PSM\SURABAYA\A - ADD 2025.pdf"])
        self.assertEqual(normalisasi_sumber(
            r"G:\...\Store Development SBY\4. SIMBIS\x\legalitas10. PBB\PBB 2026\3. Maret\3.4 Buduran", b),
            [r"10. PBB\PBB 2026\3. Maret\3.4 Buduran"])
        self.assertEqual(normalisasi_sumber("(belum ketemu otomatis)", b), [])


class RenovasiCsvTest(unittest.TestCase):
    """3031007: folder 2026 RETERMIN ada RAB/layout -> '+ RENOVASI'. Nama CSV status CEK tidak mengalahkan ini."""
    REL = r"4. SIMBIS\SIMBIS\2. Rekontrak&Rentermin\Surabaya\2026\RETERMIN\28. Kalianyar Kapasari"

    def setUp(self):
        self.dir = tempfile.mkdtemp()
        for n in ("Retermin_-_PB Jalan Kalianyar Kapasari.pdf", "RAB PB KALIANYAR RETERMIN.xlsx",
                  "Master SIMBIS Renewal + Renovasi SBY.xlsx"):
            p = os.path.join(self.dir, self.REL, n)
            os.makedirs(os.path.dirname(p), exist_ok=True)
            with open(p, "w") as f:
                f.write("x")
        self.g = GIndex(self.dir).scan()
        self.stores = [st("3031007", "Jalan Kalianyar Kapasari", "PB Kalianyar")]

    def tearDown(self):
        shutil.rmtree(self.dir, ignore_errors=True)

    def pem(self, status, tujuan):
        from core.pemetaan import BarisPemetaan
        return {"3031007": [BarisPemetaan("3031007", "", tujuan, self.REL, [self.REL], "", status, "", True,
                                          tujuan, 1)]}

    def kand(self, pem):
        h = Finder(self.g, self.stores, pem).cari("3031007")
        return {(k.rel, k.kind): k for k in h.kandidat}[(self.REL, "folder")]

    def test_nama_file_rab_tanpa_baca_pdf(self):
        self.assertEqual(self.kand({}).tujuan, "2026 RETERMIN + RENOVASI")

    def test_csv_belum_pasti_tidak_menang(self):
        k = self.kand(self.pem("CEK PDF", "2026 RETERMIN"))
        self.assertEqual(k.tujuan, "2026 RETERMIN + RENOVASI")
        self.assertTrue(any("CSV usul nama" in c for c in k.catatan))

    def test_csv_ok_tetap_dipakai(self):
        self.assertEqual(self.kand(self.pem("OK", "2026 RETERMIN")).tujuan, "2026 RETERMIN")


class PbbRentangCsvTest(unittest.TestCase):
    """3031059: CSV OK 'PEMBAYARAN PBB 2026', tapi tagihan 2018-2026 -> rentang menang; ingatan tetap menang."""
    REL = r"10. PBB\PBB 2026\1. Januari\1. A Yani Ngawi"

    def setUp(self):
        self.dir = tempfile.mkdtemp()
        for n in ("Tagihan PBB A Yani Ngawi (2018-2026).pdf", "All Bukti TF 2018-2026 A Yani Ngawi.pdf"):
            p = os.path.join(self.dir, self.REL, n)
            os.makedirs(os.path.dirname(p), exist_ok=True)
            open(p, "w").close()
        self.g = GIndex(self.dir).scan()
        self.stores = [st("3031059", "A Yani Margomulyo", "PB A Yani Ngawi", kota="NGAWI KAB")]

    def tearDown(self):
        shutil.rmtree(self.dir, ignore_errors=True)

    def tujuan(self, asal, nama="PEMBAYARAN PBB 2026", stores=None):
        from core.pemetaan import BarisPemetaan
        pem = {"3031059": [BarisPemetaan("3031059", "", "PBB", self.REL, [self.REL], "", "OK", "", True, nama, 1,
                                         asal=asal)]}
        h = Finder(self.g, self.stores if stores is None else stores, pem).cari("3031059")
        return {k.rel: k.tujuan for k in h.kandidat}[self.REL]

    def test_rentang_menang_atas_csv(self):
        self.assertEqual(self.tujuan("CSV"), "PEMBAYARAN PBB 2018-2026")

    def test_ingatan_tetap_menang(self):
        self.assertEqual(self.tujuan("INGATAN", "PBB NGAWI PILIHAN USER"), "PBB NGAWI PILIHAN USER")

    def test_kandidat_hanya_dari_csv(self):
        lain = [st("3031059", "Toko Lain Sekali", "PB Lain Sekali", kota="NGAWI KAB")]
        self.assertEqual(self.tujuan("CSV", stores=lain), "PEMBAYARAN PBB 2018-2026")


class UsmanSadarTest(unittest.TestCase):
    """3031009: folder SHM berisi LEGALITAS\\ + SIMBIS RENEWAL\\; folder Retermin hanya Excel = template."""
    SHM = r"8. SHM\GRESIK\1. USMAN SADAR KARANGTURI"
    TPL = r"4. SIMBIS\SIMBIS\2. Rekontrak&Rentermin\Surabaya\2022\12. Desember\PB Usman Sadar Gresik"
    ASLI = r"4. SIMBIS\SIMBIS\2. Rekontrak&Rentermin\Surabaya\2023\Retermin\01.Januari\8.Usman Sadar"

    def setUp(self):
        self.dir = tempfile.mkdtemp()
        for rel in (self.SHM + r"\LEGALITAS\KTP NPWP REK.pdf", self.SHM + r"\LEGALITAS\SHM.pdf",
                    self.SHM + r"\SIMBIS RENEWAL\2020. SIMBIS - RETERMIN PB Usman Sadar SBY.pdf",
                    self.TPL + r"\2. SIMBIS Retermin - PB Usman Sadar Kedungturi.xlsx",
                    self.ASLI + r"\2. SIMBIS  Retermin - PB Usman Sadar.xlsx",
                    self.ASLI + r"\Simbis Retermint PB Usman Sadar Karangturi.pdf"):
            p = os.path.join(self.dir, rel)
            os.makedirs(os.path.dirname(p), exist_ok=True)
            with open(p, "w") as f:
                f.write("x")
        self.f = Finder(GIndex(self.dir).scan(), [st("3031009", "Usman Sadar Karangturi", "PB Usman Sadar")])

    def tearDown(self):
        shutil.rmtree(self.dir, ignore_errors=True)

    def test_shm_dipisah(self):
        k = {(c.rel, c.kind): c for c in self.f.cari("3031009", pakai_csv=False).kandidat}
        legal = k[(self.SHM, "folder")]
        self.assertEqual((legal.bagian, legal.tujuan, legal.jumlah_file), ("LEGALITAS", "1. LEGALITAS", 2))
        renew = k[(self.SHM + r"\SIMBIS RENEWAL", "folder")]
        self.assertEqual((renew.bagian, renew.tujuan), ("SIMBIS", "SIMBIS RENEWAL"))

    def test_template_hanya_excel(self):
        k = {(c.rel, c.kind): c for c in self.f.cari("3031009", pakai_csv=False).kandidat}
        tpl, asli = k[(self.TPL, "folder")], k[(self.ASLI, "folder")]
        self.assertTrue(tpl.template)
        self.assertFalse(tpl.centang or tpl.yakin)
        self.assertFalse(asli.template)
        self.assertTrue(asli.centang)


class LuarCabangTest(unittest.TestCase):
    """3031011: 'Gatot Subroto SMD' = Samarinda, jangan masuk. 'Jalan Kalimantan' = nama jalan, tetap masuk."""

    def setUp(self):
        self.dir = tempfile.mkdtemp()
        for rel in (r"4. SIMBIS\SIMBIS\1. New Store\2024\7. Juli\Gatot Subroto SMD\SIMBIS Toko Replace.pdf",
                    r"4. SIMBIS\SIMBIS\4. Project - Renovasi\2024\2. Februari\10. Gastu Jodipan\BQ.pdf",
                    r"3. PSM\JEMBER\2.1 JALAN KALIMANTAN SUMBERSARI - PSM 2017.pdf"):
            p = os.path.join(self.dir, rel)
            os.makedirs(os.path.dirname(p), exist_ok=True)
            with open(p, "w") as f:
                f.write("x")
        self.f = Finder(GIndex(self.dir).scan(), [
            st("3031011", "Gatot Subroto Jodipan", "Planet Ban - Gatot Subroto", kota="MALANG KOTA"),
            st("3031126", "Jalan Kalimantan Sumbersari", "PB Kalimantan Jember", kota="JEMBER")])

    def tearDown(self):
        shutil.rmtree(self.dir, ignore_errors=True)

    def test_smd_tidak_masuk(self):
        rels = [k.rel for k in self.f.cari("3031011", pakai_csv=False).kandidat]
        self.assertFalse(any("SMD" in r for r in rels), rels)
        self.assertTrue(any("Gastu Jodipan" in r for r in rels))

    def test_kata_luar_cabang(self):
        from core.finder import luar_cabang
        self.assertEqual(luar_cabang(r"4. Project - Renovasi\2024\7. Juli\4. Slamet Riyadi Teluk larong"),
                         "TELUK LARONG")
        self.assertTrue(luar_cabang("Slamet Riyadi Teluk Lerong"))
        self.assertEqual(luar_cabang(r"2023-05\10.Slamet riyadi"), "")
        self.assertEqual(luar_cabang(r"3. PSM\JEMBER\2.1 JALAN KALIMANTAN SUMBERSARI - PSM 2017.pdf"), "")

    def test_tahun_pbb_dari_tagihan_bukti(self):
        from core.finder import tahun_pbb
        d = r"10. PBB\PBB 2026\x" + "\\"
        self.assertEqual(tahun_pbb([d + "Tagihan PBB 2026.pdf", d + "Bukti TF PBB 2026.pdf"], "2026"), "2026")
        self.assertEqual(tahun_pbb([d + "Tagihan PBB 2021-2026 RE Martadinata.pdf"], "2026"), "2021-2026")
        self.assertEqual(tahun_pbb([d + "Bukti Bayar PBB Purwosari 2017 - 2025.pdf"], "2025"), "2017-2025")
        self.assertEqual(tahun_pbb([d + "Bukti Lunas pembayaran PBB 2024 2025 2026.pdf"], "2026"), "2024-2026")
        self.assertEqual(tahun_pbb([d + "Rekap lunas pajak pbb 2013 - 2026.pdf",            # rekap: tidak dihitung
                                    d + "WhatsApp Image 2025-11-19 at 11.41.06.jpeg",
                                    d + "Payment Request PBB 2018-2021.pdf"], "2026"), "2026")
        self.assertEqual(tahun_pbb([d + "Bukti bayar PBB 2024 Gresik20251231_11054217.pdf"], "2025"), "2024-2025")

    def test_jalan_kalimantan_tetap_masuk(self):
        rels = [k.rel for k in self.f.cari("3031126", pakai_csv=False).kandidat]
        self.assertTrue(any("KALIMANTAN SUMBERSARI" in r for r in rels))

    def test_csv_ke_folder_smd_dibuang(self):
        """CSV OK sekalipun (spt. 3031335 Slamet Riyadi Patrang <- 'Slamet Riyadi SMD'): tidak masuk."""
        from core.pemetaan import BarisPemetaan
        rel = r"4. SIMBIS\SIMBIS\1. New Store\2024\7. Juli\Gatot Subroto SMD"
        pem = {"3031011": [BarisPemetaan("3031011", "", "2024 TOKO BARU", rel, [rel], "", "OK", "", True,
                                         "2024 TOKO BARU", 1)]}
        f = Finder(self.f.g, list(self.f.stores.values()), pem)
        h = f.cari("3031011")
        self.assertFalse(any(k.rel == rel for k in h.kandidat))
        self.assertTrue(any("luar cabang (SMD)" in i for i in h.info))


class CakupanCsvTest(unittest.TestCase):
    """Uji wajib: semua baris Copy?=YA di CSV harus ada di hasil cari (gabung otomatis + CSV)."""

    def test_cakupan(self):
        from core.config import load_config
        cfg = load_config()
        if not (os.path.isdir(cfg.get("basis_g", "")) and os.path.isfile(cfg.get("pemetaan_csv", ""))):
            self.skipTest("G atau CSV tidak ada")
        sys.path.insert(0, os.path.join(ROOT, "tests"))
        import cek_cakupan_csv as c
        finder, pem = c.siapkan()
        gab = c.cakupan(finder, pem, True)
        hilang = [b for b in gab if b[4] not in ("ADA", "ADA-RAGU", "LUAR CABANG")]
        self.assertEqual(hilang, [])
        auto = c.cakupan(finder, pem, False)
        ada = sum(1 for b in auto if b[4] in ("ADA", "ADA-RAGU"))
        nyata = sum(1 for b in auto if b[4] != "KOSONG")
        self.assertGreaterEqual(ada / nyata, 0.9, "mesin cari otomatis turun di bawah 90%")


if __name__ == "__main__":
    unittest.main()

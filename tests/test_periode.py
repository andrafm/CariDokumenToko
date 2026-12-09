"""Tes tahap 3: baca tahun mulai sewa & jenis dari teks."""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from core.periode import HasilPeriode, _mulai_rentang, bukti_dari_teks  # noqa: E402


class PeriodeTests(unittest.TestCase):
    def test_masa_sewa_berbagai_format(self):
        self.assertEqual(_mulai_rentang("2 Tahun+ 15hr (31 Jul 2026 s/d 15 Aug 2028 )"), 2026)
        self.assertEqual(_mulai_rentang(": 2 tahun (02 Agustus 2022 s/d 01 Agustus 2024)"), 2022)
        self.assertEqual(_mulai_rentang(": 6 tahun (21 Aug 2026 sd 21 Aug 2032)/3-3"), 2026)
        self.assertEqual(_mulai_rentang(" : 31-Jul-24 s/d 31-Jul-26"), 2024)

    def test_bukti_dan_yang_bukan_bukti(self):
        teks = ("SIMULASI BISNIS - RETERMIN SEWA No.Form\n"
                "Tanggal Proposal : 18-Jun-26 Start Sewa Termin Berjalan :31-Jul-24\n"
                "Masa Sewa : 2 Tahun+ 15hr (31 Jul 2026 s/d 15 Aug 2028 )\n"
                "Komitmen waktu sewa : 31 Juli 2024 s/d 31 Juli 2030\n"
                "RAB Project : Rp 41.413.000 ADA 93.842.000\n")
        bukti, jenis, rab = bukti_dari_teks(teks, "1.pdf", project=False)
        self.assertEqual({b.tahun for b in bukti}, {2026})          # 2024 (termin lama/komitmen) diabaikan
        self.assertEqual(jenis, "RETERMIN")
        self.assertTrue(rab)

    def test_habis_sewa_ba(self):
        teks = "TeamSDCabSBYmelakukankonfirmasiperpanjangantokoyanghabissewaditgl01Jul2024,yaitu"
        self.assertEqual([b.tahun for b in bukti_dari_teks(teks, "BA.pdf", False)[0]], [2024])

    def test_halaman_rab_layout_di_pdf_simbis(self):
        for teks in ("RENCANA ANGGARAN BIAYA\nPROYEK : PB KALIANYAR KAPASARI",
                     "LAYOUT SEBELUM RENOVASI\nPB KALIANYAR - SURABAYA",
                     "FOTO PROJECT\nPROYEK : PB KALIANYAR"):
            self.assertTrue(bukti_dari_teks(teks, "Retermin PB.pdf", False)[2], teks)
        # kata 'denah' / 'anggaran' biasa di tengah kalimat bukan tanda renovasi
        self.assertFalse(bukti_dari_teks("Pihak kedua menyetujui anggaran sesuai denah lokasi",
                                         "PO.pdf", False)[2])

    def test_lokasi_luar_cabang(self):
        from core.periode import LUAR_TEKS
        teks = ("Nama Toko : Slamet Riyadi Teluklarong KODE TOKO 861 CABANG SBY\n"
                "Alamat : Jl Slamet Riyadi 18 RT 12 Kel Teluk Larong Kec Samarinda Ulu Samarinda\n")
        self.assertEqual(LUAR_TEKS.search(teks).group(1), "Samarinda")
        self.assertEqual(LUAR_TEKS.search("PROYEK : PB PANJAITAN\nLOKASI : BALIKPAPAN").group(1), "BALIKPAPAN")
        self.assertIsNone(LUAR_TEKS.search("Alamat : Jl. Kalimantan 12 Sumbersari Jember"))
        self.assertIsNone(LUAR_TEKS.search("Sudah Koordinasi Purchase & Ops Cabang Samarinda"))

    def test_project_renovasi(self):
        bukti, _, _ = bukti_dari_teks("Tanggal Proposal : 12 Mar 2024\nStart Renovasi : 01 Apr 2024", "p.xlsx", True)
        self.assertEqual({b.tahun for b in bukti}, {2024})

    def test_nama(self):
        self.assertEqual(HasilPeriode("2026", "RETERMIN", True).nama(), "2026 RETERMIN + RENOVASI")
        self.assertEqual(HasilPeriode("2026", "RETERMIN", True).nama(tp25=True), "2026 RETERMIN + RENOVASI (TP25)")
        self.assertEqual(HasilPeriode("2024", "RENOVASI", True).nama(), "2024 RENOVASI")
        self.assertEqual(HasilPeriode("2024", "").nama(), "2024 CEK JENIS")


if __name__ == "__main__":
    unittest.main()

"""Tes tahap 5 (copy). Semua di folder temp: G palsu dan tujuan palsu."""
import csv
import os
import shutil
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from core.copier import Copier, TugasCopy  # noqa: E402


def tulis(p, isi="x"):
    os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, "w", encoding="utf-8") as f:
        f.write(isi)


def baca(p):
    with open(p, encoding="utf-8") as f:
        return f.read()


class CopierTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.g = os.path.join(self.tmp, "G", "Store Development SBY")
        self.d = os.path.join(self.tmp, "D", "DATA TOKO SURABAYA")
        self.labi = os.path.join(self.tmp, "D", "File Serah Terima Labi")
        self.per = r"4. SIMBIS\2026\RETERMIN\20. Manukan Wetan"
        tulis(os.path.join(self.g, self.per, "Simbis Retermin_-_Manukan.pdf"), "simbis")
        tulis(os.path.join(self.g, self.per, "KTP NPWP No Rekening.pdf"), "ktp")
        tulis(os.path.join(self.g, self.per, "PO.pdf"), "po")
        tulis(os.path.join(self.g, self.per, "desktop.ini"), "ini")
        tulis(os.path.join(self.g, self.per, "foto", "1.jpg"), "foto")
        tulis(os.path.join(self.g, r"3. PSM\SURABAYA\MANUKAN - PSM 2024.pdf"), "psm")
        self.c = Copier(self.g, self.d, [self.labi], os.path.join(self.tmp, "log"))
        self.toko = "3031004. RAYA MANUKAN WETAN"

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_isi_folder_langsung_tidak_bersarang(self):
        lg = self.c.copy_satu(TugasCopy("3031004", self.toko, "SIMBIS", self.per, "folder", "2026 RETERMIN"))
        tujuan = os.path.join(self.d, self.toko, "2026 RETERMIN")
        self.assertEqual(sorted(os.listdir(tujuan)),
                         sorted(["Simbis Retermin_-_Manukan.pdf", "KTP NPWP No Rekening.pdf", "PO.pdf", "foto"]))
        self.assertTrue(os.path.isfile(os.path.join(tujuan, "foto", "1.jpg")))
        self.assertEqual((lg.jumlah_file, lg.copied, lg.skip, lg.hasil), (4, 4, 0, "copied"))

    def test_tidak_menimpa(self):
        tujuan = os.path.join(self.d, self.toko, "2026 RETERMIN")
        tulis(os.path.join(tujuan, "PO.pdf"), "punya user")
        lg = self.c.copy_satu(TugasCopy("3031004", self.toko, "SIMBIS", self.per, "folder", "2026 RETERMIN"))
        self.assertEqual(baca(os.path.join(tujuan, "PO.pdf")), "punya user")
        self.assertEqual((lg.copied, lg.skip), (3, 1))
        lg2 = self.c.copy_satu(TugasCopy("3031004", self.toko, "SIMBIS", self.per, "folder", "2026 RETERMIN"))
        self.assertEqual((lg2.copied, lg2.skip, lg2.hasil), (0, 4, "skip (sudah ada)"))

    def test_g_tidak_berubah(self):
        sebelum = sorted(os.path.relpath(os.path.join(r, f), self.g) for r, _, fs in os.walk(self.g) for f in fs)
        self.c.copy_satu(TugasCopy("3031004", self.toko, "SIMBIS", self.per, "folder", "2026 RETERMIN"))
        sesudah = sorted(os.path.relpath(os.path.join(r, f), self.g) for r, _, fs in os.walk(self.g) for f in fs)
        self.assertEqual(sebelum, sesudah)

    def test_lepas_hanya_legalitas(self):
        lg = self.c.copy_satu(TugasCopy("3031004", self.toko, "LEGALITAS", self.per, "lepas", "1. LEGALITAS"))
        self.assertEqual(os.listdir(os.path.join(self.d, self.toko, "1. LEGALITAS")), ["KTP NPWP No Rekening.pdf"])
        self.assertEqual(lg.copied, 1)

    def test_file_psm(self):
        self.c.copy_satu(TugasCopy("3031004", self.toko, "PSM", r"3. PSM\SURABAYA\MANUKAN - PSM 2024.pdf",
                                   "file", "2. PSM"))
        self.assertTrue(os.path.isfile(os.path.join(self.d, self.toko, "2. PSM", "MANUKAN - PSM 2024.pdf")))

    def test_nama_tidak_valid_dan_folder_terlarang(self):
        lg = self.c.copy_satu(TugasCopy("3031004", self.toko, "SIMBIS", self.per, "folder", "2026 TIPE?"))
        self.assertEqual(lg.hasil, "error")
        self.assertFalse(os.path.exists(os.path.join(self.d, self.toko)))
        self.assertIsNotNone(Copier(self.g, self.labi, [self.labi], "").masalah_tujuan())
        self.assertIsNotNone(Copier(self.g, os.path.join(self.g, "x"), [self.labi], "").masalah_tujuan())
        self.assertIsNone(self.c.masalah_tujuan())

    def test_replace_ganti_yang_beda_simpan_cadangan(self):
        tujuan = os.path.join(self.d, self.toko, "2026 RETERMIN")
        tulis(os.path.join(tujuan, "PO.pdf"), "versi lama di D")           # beda ukuran -> diganti
        self.c.copy_satu(TugasCopy("3031004", self.toko, "SIMBIS", self.per, "folder", "2026 RETERMIN"))
        os.remove(os.path.join(tujuan, "PO.pdf"))
        tulis(os.path.join(tujuan, "PO.pdf"), "versi lama di D")
        c = Copier(self.g, self.d, [self.labi], os.path.join(self.tmp, "log"), mode="replace")
        lg = c.copy_satu(TugasCopy("3031004", self.toko, "SIMBIS", self.per, "folder", "2026 RETERMIN"))
        self.assertEqual(baca(os.path.join(tujuan, "PO.pdf")), "po")
        self.assertEqual((lg.copied, lg.replace, lg.skip, lg.hasil), (0, 1, 3, "replaced"))
        bak = os.path.join(c.folder_cadangan, self.toko, "2026 RETERMIN", "PO.pdf")
        self.assertEqual(baca(bak), "versi lama di D")                     # file lama tidak hilang
        self.assertFalse(any(f.endswith(".cdt_partial") for _, _, fs in os.walk(self.d) for f in fs))

    def test_replace_file_baru_tetap_dicopy(self):
        tujuan = os.path.join(self.d, self.toko, "2. PSM")
        tulis(os.path.join(tujuan, "MANUKAN - PSM 2022.pdf"), "psm lama")
        c = Copier(self.g, self.d, [self.labi], os.path.join(self.tmp, "log"), mode="replace")
        lg = c.copy_satu(TugasCopy("3031004", self.toko, "PSM", r"3. PSM\SURABAYA\MANUKAN - PSM 2024.pdf",
                                   "file", "2. PSM"))
        self.assertEqual((lg.copied, lg.replace), (1, 0))
        self.assertEqual(baca(os.path.join(tujuan, "MANUKAN - PSM 2022.pdf")), "psm lama")
        self.assertFalse(os.path.exists(c.folder_cadangan))

    def test_legalitas_rata_dan_simbis_shm_tidak_ikut(self):
        shm = r"8. SHM\GRESIK\1. USMAN SADAR KARANGTURI"
        tulis(os.path.join(self.g, shm, "LEGALITAS", "KTP.pdf"), "ktp")
        tulis(os.path.join(self.g, shm, "LEGALITAS", "SHM.pdf"), "shm")
        tulis(os.path.join(self.g, shm, "LAIN", "SHM.pdf"), "shm kedua")                # nama kembar
        tulis(os.path.join(self.g, shm, "SIMBIS RENEWAL", "2020. SIMBIS.pdf"), "simbis")
        lg = self.c.copy_satu(TugasCopy("3031009", "3031009. X", "LEGALITAS", shm, "folder", "1. LEGALITAS"))
        tujuan = os.path.join(self.d, "3031009. X", "1. LEGALITAS")
        self.assertTrue(os.path.isfile(os.path.join(tujuan, "KTP.pdf")))
        self.assertTrue(os.path.isfile(os.path.join(tujuan, "SHM.pdf")))
        kembar = [p for p in ("LAIN", "LEGALITAS") if os.path.isdir(os.path.join(tujuan, p))]
        self.assertEqual(len(kembar), 1)                                   # SHM.pdf kedua tidak hilang
        self.assertFalse(os.path.exists(os.path.join(tujuan, "SIMBIS RENEWAL")))
        self.assertEqual(lg.copied, 3)
        lg2 = self.c.copy_satu(TugasCopy("3031009", "3031009. X", "SIMBIS", shm + r"\SIMBIS RENEWAL", "folder",
                                         "SIMBIS RENEWAL"))
        self.assertTrue(os.path.isfile(os.path.join(self.d, "3031009. X", "SIMBIS RENEWAL", "2020. SIMBIS.pdf")))
        self.assertEqual(lg2.copied, 1)

    def test_mode_salah_ditolak(self):
        with self.assertRaises(ValueError):
            Copier(self.g, self.d, [], "", mode="hapus")

    def test_log_per_kode(self):
        lg = self.c.copy_satu(TugasCopy("3031004", self.toko, "PSM", r"3. PSM\SURABAYA\MANUKAN - PSM 2024.pdf",
                                        "file", "2. PSM"))
        p = self.c.tulis_log([lg])[0]
        self.assertTrue(os.path.basename(p).startswith("3031004_"))
        with open(p, encoding="utf-8-sig") as f:
            rows = list(csv.DictReader(f))
        self.assertEqual(rows[0]["hasil"], "copied")


if __name__ == "__main__":
    unittest.main()

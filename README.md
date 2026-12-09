# Cari Dokumen Toko

Aplikasi desktop Windows untuk mencari dokumen toko (Legalitas, PSM, SIMBIS, PBB) di Google Drive for Desktop (drive G)
dan meng-copy-nya ke folder tujuan di D, tersusun per toko.

**Download:** buka [Releases](../../releases) → `CariDokumenToko.exe` (satu file, tanpa instal).

## Fitur
- Membaca daftar toko dari Excel *List Data Toko*.
- Mencari dokumen toko di G: PSM, SHM/Legalitas, SIMBIS (rekontrak, retermin, toko baru, renovasi, tax planning), PBB.
- Nama folder tujuan otomatis dari isi PDF (tahun mulai sewa, jenis: REKONTRAK / RETERMIN / TOKO BARU / + RENOVASI).
- PBB: nama mengikuti rentang tahun di file tagihan & bukti bayar, mis. `PEMBAYARAN PBB 2018-2026`.
- **Ingatan otomatis:** setiap baris yang sudah di-copy diingat; pencarian berikutnya langsung `YAKIN (INGAT)`.
- **Aman untuk G:** G hanya dibaca. Tidak ada yang dipindah, diubah, atau dihapus di G.
- File yang sudah ada di tujuan dilewati; kalau berbeda, file lama dicadangkan ke `_CADANGAN FILE LAMA`, tidak dihapus.

## Data aplikasi
Semua data (config, cache, log, ingatan) disimpan di `%LOCALAPPDATA%\AndraFM\CariDokumenToko`.
Folder exe tetap bersih. Panduan lengkap: [PANDUAN.txt](PANDUAN.txt).

## Menjalankan dari kode
```
pip install -r requirements.txt
python app.py
```
Tes: `python -m unittest discover -s tests`
Build exe (Nuitka): `tools\build_exe.bat`

---
Dibuat oleh **AndraFM** · © 2026

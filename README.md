<div align="center">

<img src="assets/ikon.png" width="96" alt="ikon">

# Cari Dokumen Toko

**Cari dokumen toko di Google Drive dalam hitungan detik, lalu copy rapi per toko. Tanpa salah folder, tanpa menyentuh file asli.**

[![Download](https://img.shields.io/github/v/release/andrafm/CariDokumenToko?label=Download%20exe&style=for-the-badge&color=c9a24a&labelColor=1e1b18)](https://github.com/andrafm/CariDokumenToko/releases/latest)
![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-c9a24a?style=for-the-badge&labelColor=1e1b18&logo=windows&logoColor=c9a24a)
![Rust](https://img.shields.io/badge/Rust-v2.0.0-c9a24a?style=for-the-badge&labelColor=1e1b18&logo=rust&logoColor=c9a24a)
![Python](https://img.shields.io/badge/Python-3.10-c9a24a?style=for-the-badge&labelColor=1e1b18&logo=python&logoColor=c9a24a)

<img src="docs/utama.png" alt="Tampilan utama Cari Dokumen Toko" width="100%">

</div>

---

## ✨ Kenapa aplikasi ini?

Dokumen satu toko tersebar di banyak folder Drive: PSM, SHM, SIMBIS rekontrak/retermin, renovasi, tax planning, PBB.
Mencarinya satu per satu bisa makan setengah jam per toko. **Cari Dokumen Toko** melakukannya dalam beberapa detik.

| | |
|---|---|
| 🔎 **Cari otomatis** | Ketik kode atau nama toko → semua dokumennya ketemu: Legalitas, PSM, SIMBIS, PBB. Bisa banyak toko sekaligus. |
| 📄 **Baca isi PDF** | Tahun mulai sewa & jenis (REKONTRAK / RETERMIN / TOKO BARU / + RENOVASI) dibaca dari isi PDF untuk nama folder yang tepat. |
| 🧠 **Ingatan otomatis** | Setiap baris yang sudah di-copy diingat. Pencarian berikutnya langsung **YAKIN (INGAT)**, jadi toko baru cukup dicek sekali. |
| 🧾 **PBB multi-tahun** | Tunggakan yang dibayar sekaligus otomatis jadi `PEMBAYARAN PBB 2018-2026`, dari file tagihan & bukti bayar. |
| 🛡️ **Aman** | Drive G **hanya dibaca**. Tidak ada yang dipindah, diubah, atau dihapus. File lama di tujuan dicadangkan, tidak ditimpa begitu saja. |
| ⚡ **Ringan** | Satu file exe, tanpa instal. Indeks Drive disimpan, jadi buka berikutnya instan. |

## 🦀 Versi Rust (v2.0.0): lebih cepat

Mulai v2.0.0 aplikasi ditulis ulang dengan **Rust** (UI egui, satu file exe). Cara kerja, tampilan, dan hasilnya sama dengan versi Python, hanya lebih cepat.

| Diukur di data asli (366 toko, 2.754 folder G) | Python | Rust |
|---|---|---|
| Cari dokumen **semua 366 toko** (muat Excel + daftar G dari cache + cari) | 2,7 detik | **1,0 detik** (± 2,7× lebih cepat) |

**Sama persis dengan versi Python**, dicek satu per satu:

- Baca Excel: 366 toko, semua kolom sama.
- Scan G: 2.754 folder, urutan sama.
- Hasil cari: 0 beda dari 366 toko.
- Laporan sinkron: CSV sama byte-per-byte.
- Copy (skip / replace + cadangan): isi dan tanggal file sama.

Catatan:

- **Baca isi PDF** (tahun & jenis) tetap memakai `pdfplumber` lewat Python, karena pembaca PDF Rust memberi hasil berbeda di 71 dari 1.232 PDF. Untuk PDF yang sudah pernah dibaca (ada di cache) Python tidak diperlukan. Kalau Python tidak ada, file itu ditandai **CEK**, tidak ditebak.
- Format data di `%LOCALAPPDATA%\AndraFM\CariDokumenToko` sama, jadi versi Python dan Rust bisa saling pakai data.
- Kode Rust ada di [`rust/cdt`](rust/cdt). Catatan keputusan di [`rust/DECISIONS.md`](rust/DECISIONS.md).

## 📸 Tampilan

<table>
<tr>
<td width="60%"><img src="docs/tooltip.png" alt="Tooltip sumber di G"><br><sub><b>Arahkan kursor ke sumber</b>: lihat lokasi lengkap di G dan daftar filenya. Nama PBB mengikuti rentang tahun tagihan.</sub></td>
<td width="40%"><img src="docs/tentang.png" alt="Tentang"><br><sub><b>Tentang</b>: versi, pintasan keyboard, dan lokasi data.</sub></td>
</tr>
<tr>
<td colspan="2" align="center"><img src="docs/toast.png" alt="Notifikasi copy selesai" width="60%"><br><sub>Notifikasi ringkas setelah copy selesai.</sub></td>
</tr>
</table>

## 🚀 Cara pakai

1. **Download** `CariDokumenToko.exe` dari [Releases](https://github.com/andrafm/CariDokumenToko/releases/latest), lalu klik dua kali.
2. Pastikan **Google Drive for Desktop** aktif (drive G) dan file Excel *List Data Toko* ada di lokasi yang diatur.
3. Ketik kode / nama toko → **Cari dokumen** (F5).
4. Periksa centang & nama folder (klik 2x untuk ubah) → **Copy terpilih** (Ctrl+Enter).

> Windows SmartScreen bisa memberi peringatan karena exe belum ditandatangani: klik **More info → Run anyway**.

| Pintasan | Fungsi |
|---|---|
| `F5` | Cari dokumen |
| `Ctrl + Enter` | Copy terpilih |
| `Ctrl + F` | Cari toko |
| `Spasi` | Centang / lepas baris |
| `F1` | Tentang |

## 📁 Hasil copy

```
D:\SD\DATA TOKO SURABAYA\
└── 3031059. A YANI MARGOMULYO\
    ├── 1. LEGALITAS\
    ├── 2. PSM\
    ├── 2024 REKONTRAK + RENOVASI\
    ├── 2026 RETERMIN\
    ├── PEMBAYARAN PBB 2018-2025\
    └── PEMBAYARAN PBB 2026\
```

## 💾 Data aplikasi

Semua data (pengaturan, cache, log, ingatan) disimpan di `%LOCALAPPDATA%\AndraFM\CariDokumenToko`.
Folder exe tetap bersih. Panduan lengkap ada di [PANDUAN.txt](PANDUAN.txt).

## 🛠️ Untuk developer

```bash
pip install -r requirements.txt
python app.py                          # jalankan
python -m unittest discover -s tests   # tes
tools\build_exe.bat                    # build exe (Nuitka, satu file)
```

Versi Rust:

```bash
cd rust/cdt
cargo build --release                  # exe: rust/cdt/target/release/CariDokumenToko.exe
cargo test                             # tes
```

<div align="center">

---

Dibuat dengan ☕ oleh **AndraFM** · © 2026

</div>

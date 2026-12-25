# Peta port Cari Dokumen Toko ke Rust

Tujuan: app Rust satu exe (egui) yang sama perilakunya dengan app Python. Python tetap sebagai pembanding.
Keputusan: lihat [DECISIONS.md](DECISIONS.md) (ADR-001 s/d ADR-009).

## Modul (urutan port)

| # | Modul | State |
|---|---|---|
| 1 | core/pemetaan.py | done 2026-12-25 (`rust/pemetaan-rs`: normalisasi_sumber; gate pass, 321/321 + 131 held-out). BarisPemetaan, load_pemetaan, pemilik_path tetap Python, ditulis ulang di app Rust |
| 2 | core/ingatan.py | done 2026-12-25 (`rust/ingatan-rs`: baca; gate pass, 246/246 + 101 held-out; size diizinkan 4x, ADR-007). catat/ke_pemetaan/gabung/muat_pengetahuan tetap Python, ditulis ulang di app Rust |
| 3 | core/config.py | done 2026-12-25 (`rust/cdt/src/config.rs`) |
| 4 | core/matcher.py | done 2026-12-25 (`matcher.rs`; difflib.ratio ditulis ulang) |
| 5 | core/g_index.py | done 2026-12-25 (`g_index.rs`; scan G sama persis: 2.754 folder, urutan sama) |
| 6 | core/finder.py | done 2026-12-25 (`finder.rs`; cari() 366/366 toko sama dengan Python) |
| 7 | core/excel_reader.py | done 2026-12-25 (`excel_reader.rs`, calamine) |
| 8 | core/copier.py | done 2026-12-25 (`copier.rs`; uji copy/skip/replace ke folder scratch: file, tanggal, log sama) |
| 9 | core/sinkron.py | done 2026-12-25 (`sinkron.rs`; laporan CSV sama byte-per-byte, 2.583 baris) |
| 10 | core/periode.py | done 2026-12-25 (`periode.rs` + `pdf.rs`; teks PDF tetap pdfplumber, ADR-009) |
| 11 | tampilan egui (app.py + tema.py) | done 2026-12-25 (`ui.rs`; dicoba: buka, cari toko, cari dokumen) |

## Di luar cakupan
- tools/buat_ikon.py (pakai file ikon yang sudah ada).

## Pertanyaan terbuka
- (belum ada)

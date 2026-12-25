# Keputusan port ke Rust

## ADR-001: Tampilan ditulis ulang di Rust (egui)
Status: accepted (2026-12-25)
Context: app.py + tema.py (tkinter, ~1.470 baris) tidak bisa direkam/diuji otomatis oleh rust-anything (analyze salah baca sebagai "cli").
Decision: tampilan ditulis ulang manual di Rust dengan egui, satu exe tanpa Python. Dikerjakan setelah semua modul core lulus gate.
Consequences: tampilan tidak punya bukti otomatis; dicek manual oleh user. Logika tetap di crate core yang teruji.

## ADR-002: Baca PDF PBB
Status: accepted (2026-12-25)
Context: core/periode.py memakai pdfplumber; pembaca PDF lain pernah membuat 2 dari 31 nama folder PBB salah.
Decision: uji pembaca PDF Rust pada semua PDF PBB yang ada. Kalau tidak 100% sama dengan pdfplumber, bagian baca-PDF tetap pakai Python + pdfplumber.
Consequences: periode.py dikerjakan terakhir; bisa jadi exe akhir masih butuh komponen Python untuk PDF.

## ADR-003: Format data lama tetap
Status: accepted (2026-12-25)
Context: data di %LOCALAPPDATA%\AndraFM\CariDokumenToko (config.json, ingatan.csv, cache, log).
Decision: versi Rust membaca dan menulis format yang sama persis.
Consequences: tidak perlu migrasi data; Python dan Rust bisa dipakai bergantian.

## ADR-004: Berhenti tiap modul
Status: accepted (2026-12-25)
Decision: setelah tiap modul lulus gate, lapor ke user dan tunggu persetujuan sebelum modul berikutnya.

## ADR-005: Aturan user tetap berlaku
Status: accepted (2026-12-25)
Decision: G hanya dibaca (tidak pindah/hapus/ubah/isi), copy file/folder utuh tanpa ubah nama atau isi, tidak menulis ke D:\SD\File Serah Terima Labi, tidak menghapus file tanpa persetujuan.

## ADR-006: End state crate modul = scaffold
Status: accepted (2026-12-25)
Context: Python tetap sebagai pembanding; app Rust memanggil crate langsung.
Decision: binding PyO3 tiap modul hanya untuk verifikasi (record/diff/gate) dan dibuang saat cut-over.

## ADR-008: Lanjut semua modul tanpa berhenti per modul
Status: accepted (2026-12-25), menggantikan ADR-004
Context: user: "lanjutkan semua sampai aplikasi berjalan sukses".
Decision: semua modul core dan tampilan dikerjakan berurutan tanpa menunggu persetujuan per modul. Tetap berhenti untuk keputusan yang hanya boleh diambil user (izin ukuran, known-diffs, hapus file, apa pun yang menulis ke G).
Consequences: laporan digabung di akhir.

## ADR-007: Allow `core/ingatan.py` a larger port
Status: accepted (2026-12-24)
Context: the Rust port of `core/ingatan.py` needs more than 3 times the original's lines, plus the fixed allowance
Decision: allow up to 4 times the original's lines, because Meniru modul csv (C) dan dekoder utf-8-sig Python persis; crate csv Rust beda di NUL, batas field, dan baris \r. Diizinkan user 2026-12-25: 'Izinkan batas 4x'
Consequences: `gate` accepts the unit's `size` check only while the port stays within this limit; a larger port still fails

## ADR-009: Teks PDF tetap dari pdfplumber (hasil uji ADR-002)
Status: accepted (2026-12-25)
Context: ADR-002 minta uji pembaca PDF Rust. pdf-extract 0.9 diuji pada 1.232 PDF yang pernah dibaca app (12 halaman pertama), lalu hasil tebakan periode (scan / bukti tahun / luar cabang) dibanding dengan pdfplumber: sama 1.161, beda 71. Beberapa PDF juga membuat pdf-extract panic (ObjectNotFound) sampai prosesnya mati.
Decision: sesuai ADR-002, teks PDF tetap diambil pdfplumber. App Rust (`rust/cdt/src/pdf.rs`) menjalankan satu proses Python kecil (`pdf_teks.py`, ditulis ke folder data) selama app hidup. Tanpa Python/pdfplumber: file dicatat "gagal dibaca" (folder jadi CEK, tidak ditebak). Excel (xlsx) dibaca Rust (calamine). Cache `periode.json` tetap format yang sama (v3), jadi teks yang sudah dibaca Python tidak dibaca ulang.
Consequences: exe Rust butuh Python + pdfplumber di laptop untuk PDF baru (yang belum ada di cache). Semua bagian lain jalan tanpa Python.

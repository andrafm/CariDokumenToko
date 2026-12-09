"""Tahap 3: tentukan JENIS dan TAHUN periode dari isi file (BACA SAJA).

Urutan bukti tahun (tahun MULAI SEWA BARU):
  1. baris "Masa Sewa : ... (31 Jul 2026 s/d 15 Aug 2028)" di PDF ber-teks / xlsx SIMBIS toko
  2. "Periode : <tgl> s/d" atau "Jangka sewa ... : <tgl> s/d" (PO sewa)
  3. "habis sewa di tgl <tgl>" (BA rekontrak) -> sewa baru mulai tahun itu
Folder Project - Renovasi: tahun dari "Tanggal Proposal" / "Start Renovasi".
File "Master ..." / "Database ..." dilewati (isinya toko lain).
PDF hasil scan (tanpa teks) tidak bisa dibaca: OCR tidak dipasang -> tanda CEK, user buka PDF sendiri.
Jenis: nama file ber-"_-_", lalu judul "SIMULASI BISNIS - RETERMIN/REKONTRAK", lalu nama file biasa.
"+ RENOVASI": ada file RAB / TP / BQ / layout / denah / renov, atau teks "RAB Project ... ADA", atau di dalam PDF
ada halaman "RENCANA ANGGARAN BIAYA" / "LAYOUT SEBELUM|SESUDAH RENOVASI" / "FOTO PROJECT" (dibaca s/d 12 halaman).
PDF yang seluruhnya gambar scan tetap tidak terbaca (tanpa OCR).
"""
from __future__ import annotations

import datetime as dt
import json
import os
import re
import shutil
import tempfile
from collections import Counter
from dataclasses import dataclass, field

BULAN_NO = {"jan": 1, "januari": 1, "feb": 2, "februari": 2, "febuari": 2, "pebruari": 2, "mar": 3, "maret": 3,
            "apr": 4, "april": 4, "mei": 5, "may": 5, "jun": 6, "juni": 6, "jul": 7, "juli": 7, "agu": 8,
            "agt": 8, "agustus": 8, "aug": 8, "ags": 8, "sep": 9, "sept": 9, "september": 9, "okt": 10,
            "oct": 10, "oktober": 10, "nov": 11, "nop": 11, "november": 11, "des": 12, "dec": 12, "desember": 12}
LEWATI_FILE = re.compile(r"(?i)master|database|data ?base|summary")
RENOV_FILE = re.compile(r"(?i)(?<![a-z])(rab|tp|bq|layout|lay out|denah|renov\w*)(?![a-z])")
JENIS_KATA = [("retermin", "RETERMIN"), ("rentermin", "RETERMIN"), ("rekontrak", "REKONTRAK"),
              ("replace", "REPLACE"), ("toko baru", "TOKO BARU"), ("new store", "TOKO BARU")]
# Isi PDF yang menandakan renovasi (halaman RAB / layout / foto project di dalam PDF SIMBIS)
RENOV_TEKS = re.compile(r"(?im)^\s*(rencana anggaran biaya|layout\s+(sebelum|sesudah)\s+renovasi|"
                        r"denah\s+(sebelum|sesudah)\s+renovasi|foto project)\b")
# Lokasi toko luar cabang di isi file: "LOKASI : SAMARINDA", "Alamat : ... Kec Samarinda Ulu Samarinda"
LUAR_TEKS = re.compile(r"(?im)^\s*(?:lokasi|alamat)\s*:.*?(?<![a-z])(samarinda|balikpapan|bontang|tenggarong|"
                       r"kalimantan timur|kaltim)(?![a-z])")
MAKS_HALAMAN = 12
MAKS_UKURAN = 15 * 1024 * 1024
VERSI_CACHE = "v3"          # naikkan bila aturan baca teks berubah -> cache lama dibaca ulang

TGL_RE = re.compile(r"(?i)(\d{1,2})\s*[-/ ]\s*([a-z]{3,9}|\d{1,2})\s*[-/ ]\s*(\d{4}|\d{2})\b|(20\d\d)-(\d\d)-(\d\d)")
SD_RE = re.compile(r"(?i)\bs\s*/?\s*d\b|\bsampai\b|\bhingga\b")


def _tahun_dari_tgl(s: str) -> int | None:
    m = TGL_RE.search(s)
    if not m:
        y = re.search(r"\b(20\d\d)\b", s)
        return int(y.group(1)) if y else None
    if m.group(4):
        return int(m.group(4))
    bln = m.group(2).lower()
    if not bln.isdigit() and bln not in BULAN_NO and bln[:3] not in BULAN_NO:
        return None
    y = int(m.group(3))
    return y + 2000 if y < 100 else y


def _mulai_rentang(teks: str) -> int | None:
    """'2 Tahun+ 15hr (31 Jul 2026 s/d 15 Aug 2028 )' -> 2026"""
    m = SD_RE.search(teks)
    kiri = teks[:m.start()] if m else teks
    kiri = kiri.rsplit("(", 1)[-1].rsplit(":", 1)[-1] if m else kiri
    return _tahun_dari_tgl(kiri)


@dataclass
class Bukti:
    tahun: int
    bobot: int
    sumber: str     # nama file + jenis bukti


@dataclass
class HasilPeriode:
    tahun: str = ""
    jenis: str = ""
    renovasi: bool = False
    yakin: bool = False
    dasar: list[str] = field(default_factory=list)
    cek: list[str] = field(default_factory=list)
    scan: list[str] = field(default_factory=list)      # PDF tanpa teks: user buka sendiri
    luar: str = ""                                     # lokasi luar cabang dari isi file (mis. SAMARINDA)

    def nama(self, tp25: bool = False) -> str:
        j = self.jenis or "CEK JENIS"
        n = f"{self.tahun} {j}".strip() if self.tahun else j
        if self.renovasi and j != "RENOVASI":
            n += " + RENOVASI"
        if tp25:
            n += " (TP25)"
        return n


# ------------------------------------------------------------------ baca teks
def _salin_temp(path: str) -> str:
    fd, tmp = tempfile.mkstemp(suffix=os.path.splitext(path)[1], prefix="cdt_")
    os.close(fd)
    shutil.copy2(path, tmp)
    return tmp


def teks_pdf(path: str) -> str:
    """Teks PDF (maks MAKS_HALAMAN halaman) dengan pdfplumber.

    Catatan 2026-12-09: pypdfium2 diuji (±38x lebih cepat), tapi membaca paragraf jadwal sewa BERIKUTNYA di
    file Skema Bayar / MOU, sehingga 2 dari 31 nama folder jadi salah (2026 -> 2027 / 2024). Tetap pdfplumber.
    """
    import pdfplumber
    with pdfplumber.open(path) as pdf:
        return "\n".join((p.extract_text() or "") for p in pdf.pages[:MAKS_HALAMAN])


def teks_xlsx(path: str) -> str:
    import warnings

    import openpyxl
    tmp = _salin_temp(path)
    try:
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            wb = openpyxl.load_workbook(tmp, read_only=True, data_only=True)
        baris = []
        try:
            for ws in wb.worksheets[:3]:
                for row in ws.iter_rows(max_row=150, values_only=True):
                    vals = []
                    for v in row:
                        if v is None or str(v).strip() == "":
                            continue
                        vals.append(v.strftime("%d %b %Y") if isinstance(v, (dt.datetime, dt.date)) else str(v))
                    if vals:
                        baris.append(" ".join(vals))
        finally:
            wb.close()
        return "\n".join(baris)
    finally:
        try:
            os.remove(tmp)
        except OSError:
            pass


def bukti_dari_teks(teks: str, nama: str, project: bool) -> tuple[list[Bukti], str, bool]:
    """-> (bukti tahun, jenis dari judul, ada RAB project)"""
    bukti: list[Bukti] = []
    flat = re.sub(r"[ \t]+", " ", teks)
    for line in flat.splitlines():
        low = line.lower()
        if project:
            for kunci in ("start renovasi", "tanggal proposal", "tgl proposal", "start project"):
                i = low.find(kunci)
                if i >= 0:
                    y = _tahun_dari_tgl(line[i + len(kunci):])
                    if y:
                        bukti.append(Bukti(y, 3, f"{nama}: {kunci}"))
            continue
        i = low.find("masa sewa")
        if i >= 0 and SD_RE.search(line[i:]):
            y = _mulai_rentang(line[i + 9:])
            if y:
                bukti.append(Bukti(y, 5, f"{nama}: Masa Sewa"))
                continue
        # BUKAN bukti: "Komitmen waktu sewa" (seluruh kontrak) dan "Start Sewa Termin Berjalan" (termin lama)
        for kunci in ("jangka sewa", "periode :", "periode sewa"):
            i = low.find(kunci)
            if i >= 0 and SD_RE.search(line[i:]):
                y = _mulai_rentang(line[i + len(kunci):])
                if y:
                    bukti.append(Bukti(y, 2, f"{nama}: {kunci}"))
                break
        nospace = low.replace(" ", "")
        i = nospace.find("habissewaditgl")
        if i >= 0:
            m = re.search(r"(20\d\d)", nospace[i:i + 40])
            if m:
                bukti.append(Bukti(int(m.group(1)), 3, f"{nama}: habis sewa lama"))
    jenis = ""
    m = re.search(r"(?i)simulasi bisnis\s*-\s*(retermin|rekontrak|rentermin|replace|toko baru|new store)", flat)
    if m:
        jenis = dict(JENIS_KATA)[m.group(1).lower()]
    rab = bool(re.search(r"(?i)RAB Project\s*:\s*Rp\s*[\d.,]+\s*ADA", flat) or RENOV_TEKS.search(flat))
    return bukti, jenis, rab


# ------------------------------------------------------------------ penentu
class PenentuPeriode:
    def __init__(self, g, cache_path: str | None = None):
        self.g = g
        self.cache_path = cache_path
        self.cache: dict[str, dict] = {}
        if cache_path and os.path.isfile(cache_path):
            try:
                with open(cache_path, encoding="utf-8") as f:
                    self.cache = json.load(f)
            except (OSError, ValueError):
                self.cache = {}

    def simpan_cache(self):
        if not self.cache_path:
            return
        os.makedirs(os.path.dirname(self.cache_path), exist_ok=True)
        tmp = self.cache_path + ".tmp"
        with open(tmp, "w", encoding="utf-8") as f:
            json.dump(self.cache, f, ensure_ascii=False)
        os.replace(tmp, self.cache_path)

    def _teks_file(self, rel: str) -> tuple[str | None, str]:
        """-> (teks atau None bila scan/gagal, catatan). Hasil di-cache per (rel, ukuran, mtime)."""
        full = self.g.full(rel)
        try:
            stt = os.stat(full)
        except OSError as e:
            return None, f"tidak bisa dibuka: {e}"
        sig = f"{VERSI_CACHE}:{stt.st_size}:{int(stt.st_mtime)}"
        c = self.cache.get(rel)
        if c and c.get("sig") == sig:
            return c.get("teks"), c.get("cat", "")
        teks, cat = None, ""
        if stt.st_size > MAKS_UKURAN:
            cat = "file terlalu besar"
        else:
            try:
                if rel.lower().endswith(".pdf"):
                    teks = teks_pdf(full)
                    if len(teks.strip()) < 30:
                        teks, cat = None, "scan"
                else:
                    teks = teks_xlsx(full)
            except Exception as e:                     # file rusak / terkunci / belum tersinkron
                teks, cat = None, f"gagal dibaca: {type(e).__name__}"
        if teks:                                       # simpan baris berguna saja agar cache kecil
            teks = "\n".join(ln for ln in teks.splitlines()
                             if re.search(r"(?i)sewa|periode|proposal|renov|rab project|simulasi bisnis|start|"
                                          r"anggaran|layout|denah|foto project|lokasi|alamat", ln))
        self.cache[rel] = {"sig": sig, "teks": teks, "cat": cat}
        return teks, cat

    def tentukan(self, rel_folder: str, sumber: str, tahun_folder: str, jenis_awal: str,
                 dasar_jenis: str = "") -> HasilPeriode:
        h = HasilPeriode()
        files = self.g.files_recursive(rel_folder)
        nama = [f.rsplit("\\", 1)[-1] for f in files]
        project = sumber == "RENOVASI"

        renov_files = [n for n in nama if RENOV_FILE.search(os.path.splitext(n)[0]) and not LEWATI_FILE.search(n)]
        if renov_files and not project:
            h.renovasi = True
            h.dasar.append("+ RENOVASI: ada file " + ", ".join(renov_files[:3]))

        bukti: list[Bukti] = []
        jenis_teks: Counter = Counter()
        rab = ""
        for rel, n in zip(files, nama):
            low = n.lower()
            if not low.endswith((".pdf", ".xlsx", ".xlsm")) or LEWATI_FILE.search(n):
                continue
            teks, cat = self._teks_file(rel)
            if teks is None:
                if cat == "scan" and ("simbis" in low or "_-_" in low):
                    h.scan.append(n)
                continue
            m = LUAR_TEKS.search(teks)
            if m and not h.luar:
                h.luar = f"{m.group(1).upper()} (isi {n})"
            b, j, r = bukti_dari_teks(teks, n, project)
            bukti += b
            if j:
                jenis_teks[j] += 1
            if r and not rab:
                rab = n
        if rab and not project:
            if not h.renovasi:
                h.renovasi = True
                h.dasar.append(f"+ RENOVASI: isi {rab} ada RAB / layout renovasi")
            else:
                h.dasar.append(f"  (isi {rab} juga ada RAB / layout renovasi)")

        if bukti:
            skor: Counter = Counter()
            for b in bukti:
                skor[b.tahun] += b.bobot
            tahun, nilai = skor.most_common(1)[0]
            h.tahun = str(tahun)
            contoh = [b.sumber for b in bukti if b.tahun == tahun][:2]
            h.dasar.append(f"tahun {tahun} dari " + "; ".join(contoh))
            lain = [y for y in skor if y != tahun]
            h.yakin = not lain or nilai >= 2 * max(skor[y] for y in lain)
            if lain:
                h.cek.append("bukti tahun lain: " + ", ".join(str(y) for y in sorted(lain)))
            if tahun_folder and str(tahun) != tahun_folder:
                h.cek.append(f"tahun beda dengan folder ({tahun_folder})")
        else:
            h.tahun = tahun_folder
            h.cek.append("tahun dari folder (isi file tidak terbaca)" if tahun_folder else "tahun belum diketahui")

        judul = jenis_teks.most_common(1)[0][0] if jenis_teks else ""
        if dasar_jenis == "file _-_" or project or sumber in ("NEW STORE", "CLOSING"):
            h.jenis = jenis_awal
        elif jenis_awal:                       # dari nama file / nama folder: lebih dipercaya dari judul template
            h.jenis = jenis_awal
            if judul == jenis_awal:
                h.dasar.append(f"jenis {jenis_awal} dari {dasar_jenis}, cocok dengan judul SIMULASI BISNIS")
            else:
                h.cek.append(f"jenis dari {dasar_jenis}" + (f" (judul SIMULASI BISNIS: {judul})" if judul else ""))
        elif judul:
            h.jenis = judul
            h.dasar.append(f"jenis {judul} dari judul SIMULASI BISNIS")
        else:
            h.cek.append("jenis belum diketahui")
        if h.scan:
            h.cek.append("PDF scan (buka manual): " + ", ".join(h.scan[:2]))
        h.yakin = h.yakin and bool(h.jenis) and not any(c.startswith(("jenis", "tahun beda")) for c in h.cek)
        return h

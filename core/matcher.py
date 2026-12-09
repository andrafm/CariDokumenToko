"""Pencocokan nama folder/file G dengan toko di Excel.

skor = 0.7 * presisi + 0.3 * recall (+ sedikit bonus/penalti angka)
- presisi : berapa bagian kata di nama sumber yang cocok dengan toko (nama baru, nama lama, kota, kecamatan)
- recall  : berapa bagian kata nama toko (baru ATAU lama) yang muncul di nama sumber
Kata umum (PB, Jalan, Raya, bulan, RPLC, Proporsional, dll) diabaikan.
"""
from __future__ import annotations

import difflib
import re
from dataclasses import dataclass, field

BULAN = {"januari", "jan", "februari", "febuari", "feb", "pebruari", "maret", "mar", "april", "apr", "mei", "juni", "jun",
         "juli", "jul", "agustus", "agu", "agt", "aug", "ags", "september", "sept", "sep", "oktober", "okt", "oct",
         "november", "nov", "nop", "desember", "des", "dec"}

STOP = BULAN | {
    "pb", "planet", "ban", "jalan", "jl", "jln", "raya", "ry", "toko", "store", "kota", "kab", "kabupaten",
    "sby", "smd", "simbis", "done", "rekontrak", "retermin", "rentermin", "renewal", "replace", "rplc", "rplace",
    "closed", "close", "closing", "tutup", "psm", "add", "addendum", "adendum", "amandemen", "proporsional",
    "plan", "nego", "pemilik", "pertimbangkan", "rab", "belum", "keluar", "sim", "project", "proyek",
    "percepatan", "renovasi", "renov", "go", "rev", "revisi", "opsi", "lain", "tidak", "pakai", "new", "folder",
    "copy", "dan", "and", "pbb", "pembayaran", "berkas", "tagihan", "sppt", "legalitas", "shm", "ktp", "npwp",
    "ok", "acc", "fix", "final", "scan", "foto", "doc", "dokumen", "pdf", "tahap", "update", "data", "file",
    "lama", "baru2", "the", "of", "pr", "tp", "bq", "layout", "denah",
    "mpb", "planetban", "re", "ra", "bln", "bulan", "non", "ada", "pending", "pelebaran", "layang",
}

# singkatan yang sering dipakai di nama folder G
ALIAS = {
    "gatsu": "gatot subroto", "gastu": "gatot subroto", "pangsud": "panglima sudirman",
    "soehat": "soekarno hatta", "suhat": "soekarno hatta", "sukarno": "soekarno", "ayani": "yani",
    "bwi": "banyuwangi", "lmg": "lamongan", "stb": "situbondo", "gkb": "gresik", "sda": "sidoarjo",
    "mlg": "malang", "pbl": "probolinggo", "tga": "tulungagung", "mjk": "mojokerto", "bjn": "bojonegoro",
}

EXT_RE = re.compile(r"\.(pdf|jpe?g|png|heic|xlsx?|xlsm|docx?|pptx?|zip|rar|txt|csv)$", re.I)
PREFIX_RE = re.compile(r"^[\s\d.,\-_()]+(?=[A-Za-z])")


def tokens(text: str) -> tuple[list[str], list[str]]:
    """-> (kata, angka kecil). Awalan nomor urut ('3.14 ', '30.1.1 ') dibuang. Angka 4 digit (tahun) dibuang."""
    t = EXT_RE.sub("", text.strip())
    t = PREFIX_RE.sub("", t)
    t = t.lower()
    t = re.sub(r"(?<=[a-z])(?=\d)|(?<=\d)(?=[a-z])", " ", t)
    t = re.sub(r"[^a-z0-9]+", " ", t)
    kata, angka = [], []
    for w in " ".join(ALIAS.get(x, x) for x in t.split()).split():
        if w.isdigit():
            if len(w) <= 3:
                angka.append(w.lstrip("0") or "0")
            continue
        if w in STOP or len(w) < 2:
            continue
        kata.append(w)
    return kata, angka


def tokens_path(segments: list[str]) -> tuple[list[str], list[str]]:
    kata, angka = [], []
    for s in segments:
        k, a = tokens(s)
        kata += [x for x in k if x not in kata]
        angka += a
    return kata, angka


def _bersih_nama(n: str) -> str:
    return re.sub(r"(?i)^\s*planet\s*ban\s*-\s*", "", n or "")


@dataclass
class FiturToko:
    kode: str
    nama_toks: list[list[str]]             # per nama (baru, lama)
    semua: set[str]
    gabung: list[str]                      # nama tanpa spasi: 'rayakalirungkut' -> 'kalirungkut'
    angka: set[str]
    kode_lama: str
    prefix: set[str] = field(default_factory=set)
    tahun_tutup: int = 0                   # 0 = masih aktif
    tahun_go: int = 0

    def mungkin_tahun(self, tahun: str) -> bool:
        """Dokumen tahun X tidak mungkin milik toko yang sudah tutup sebelum X.
        (Tahun GO tidak dipakai: toko eks-MPB kode J.. GO 2018 tapi PSM-nya ada dari 2012.)"""
        if not tahun:
            return True
        return not (self.tahun_tutup and int(tahun) > self.tahun_tutup)


def fitur_toko(store) -> FiturToko:
    nama_toks, gabung, angka = [], [], set()
    for n in (store.nama_baru, store.nama_lama):
        k, a = tokens(_bersih_nama(n))
        if k and k not in nama_toks:
            nama_toks.append(k)
            gabung.append("".join(k))
        angka |= set(a)
    lokasi = []
    for n in (store.kota, store.kecamatan):
        k, _ = tokens(n or "")
        lokasi += k
        if k:
            gabung.append("".join(k))
    semua = {t for ks in nama_toks for t in ks} | set(lokasi)
    tutup = store.tanggal_tutup.year if (not store.aktif and store.tanggal_tutup) else 0
    m = re.search(r"(19|20)\d\d", str(store.tahun_go or ""))
    return FiturToko(store.kode, nama_toks, semua, gabung, angka, (store.kode_lama or "").strip().lower(),
                     {t[:3] for t in semua if len(t) >= 3}, tutup, int(m.group(0)) if m else 0)


def _cocok_kata(t: str, f: FiturToko) -> float:
    if t in f.semua:
        return 1.0
    if len(t) >= 4 and any(t in g for g in f.gabung):
        return 1.0
    if len(t) >= 5:
        best = 0.0
        for s in f.semua:
            if len(s) >= 4 and s[0] == t[0]:
                if s in t:                                    # 'manukankulon' berisi 'manukan'
                    best = max(best, 0.6)
                r = difflib.SequenceMatcher(None, t, s).ratio()
                if r >= 0.8:                                  # salah ketik: 'gedek'/'gedeg', 'gribik'/'gribig'
                    best = max(best, 0.9)
        return best
    return 0.0


def skor(kata: list[str], angka: list[str], f: FiturToko) -> float:
    if not kata:
        return 0.0
    nilai = [_cocok_kata(t, f) for t in kata]
    for i in range(len(kata) - 1):                            # 'Tambak Rejo' = 'Tambakrejo', 'Ki Ageng' = 'Kiageng'
        if nilai[i] < 1 or nilai[i + 1] < 1:
            bi = kata[i] + kata[i + 1]
            if bi in f.semua or any(bi in g for g in f.gabung):
                nilai[i] = nilai[i + 1] = 1.0
    presisi = sum(nilai) / len(kata)
    if presisi == 0:
        return 0.0
    gab = "".join(kata)
    recall = 0.0
    for nt in f.nama_toks:
        if nt:
            hit = sum(1 for t in nt if t in kata or (len(t) >= 4 and t in gab))
            recall = max(recall, hit / len(nt))
    s = 0.7 * presisi + 0.3 * recall
    a = set(angka)
    if a & f.angka:
        s += 0.05
    elif f.angka and not (a & f.angka):
        s -= 0.05                                             # 'Sememi 2' vs sumber tanpa '2'
    if f.kode_lama and f.kode_lama in a:
        s += 0.05
    return max(0.0, min(1.0, s))


def bisa_cocok(kata: list[str], f: FiturToko) -> bool:
    """Saring cepat: minimal satu kata berawalan 3 huruf sama, atau muncul di nama gabung."""
    for t in kata:
        if t[:3] in f.prefix:
            return True
        if len(t) >= 4 and any(t in g for g in f.gabung):
            return True
    return False

"""Tahap 2: mesin cari dokumen toko di G (BACA SAJA).

Cara pakai (tanpa GUI):
    g = GIndex.load_or_scan(basis_g, cache)
    f = Finder(g, repo.stores, load_pemetaan(csv, basis_g))
    hasil = f.cari("3031004")

Sumber yang dicari:
  PSM       3. PSM\\<KOTA>\\*.pdf (termasuk ADD/addendum)                      -> 2. PSM
  LEGALITAS 8. SHM\\<KOTA>\\<toko>, subfolder 'legalitas' di folder SIMBIS,
            file LEPAS (KTP/NPWP/REK/...) di folder SIMBIS                    -> 1. LEGALITAS
  SIMBIS    2. Rekontrak&Rentermin\\Surabaya\\<tahun>\\..., 1. New Store\\<tahun>, 3. Closing\\Surabaya\\<tahun>,
            4. Project - Renovasi\\<tahun>, 5. Project Tax planing\\...\\Tahap 2 (TP25) -> '<tahun> <JENIS>'
  PBB       10. PBB\\PBB <tahun>\\[<bulan>\\]<toko>                            -> PEMBAYARAN PBB <tahun | awal-tahun>[ PROPORSIONAL]
Folder SIMBIS hanya diambil bila path memuat segmen tahun.
Tahun/jenis di sini masih dari folder & nama file (tanda CEK); tahap 3 membaca PDF.
"""
from __future__ import annotations

import re
from dataclasses import dataclass, field

from .g_index import GIndex, Node, join
from .matcher import BULAN, FiturToko, bisa_cocok, fitur_toko, skor, tokens_path
from .pemetaan import BarisPemetaan, pemilik_path
from .periode import LEWATI_FILE, RENOV_FILE

SIMBIS = "4. SIMBIS\\SIMBIS"
AKAR_SIMBIS = [  # (path, sumber, jenis tetap)
    (SIMBIS + "\\2. Rekontrak&Rentermin\\Surabaya", "REKONTRAK", ""),
    (SIMBIS + "\\1. New Store", "NEW STORE", "TOKO BARU"),
    (SIMBIS + "\\3. Closing\\Surabaya", "CLOSING", "CLOSING"),
    (SIMBIS + "\\4. Project - Renovasi", "RENOVASI", "RENOVASI"),
]
AKAR_TP = SIMBIS + "\\5. Project Tax planing\\Tax Planing\\Tahap 2"
AKAR_PSM = "3. PSM"
AKAR_SHM = "8. SHM"
AKAR_PBB = "10. PBB"
# PBB: tunggakan tahun lama sering dibayar sekaligus (mis. 'Tagihan PBB Purwosari 2017-2025.pdf' di folder PBB 2025).
# Rentang tahun hanya diambil dari file tagihan & bukti bayar (bukan rekap / data lunas / WhatsApp Image).
PBB_BUKTI_RE = re.compile(r"tagihan|bukti|kwitansi|kuitansi|validasi", re.I)
PBB_RENTANG_RE = re.compile(r"(?<!\d)(20\d\d)\s*[-–]\s*(20\d\d)(?!\d)")
PBB_TAHUN_RE = re.compile(r"(?<!\d)(20\d\d)(?!\d)")
PBB_RENTANG_NAMA_RE = re.compile(r"PBB 20\d\d-20\d\d")


def tahun_pbb(files: list[str], tahun_bayar: str) -> str:
    """'2026' atau rentang '2018-2026' dari nama file tagihan/bukti bayar + tahun folder PBB <tahun>."""
    akhir = int(tahun_bayar)
    th = {akhir}
    for f in files:
        nama = f.rsplit("\\", 1)[-1]
        if not PBB_BUKTI_RE.search(nama):
            continue
        for a, b in PBB_RENTANG_RE.findall(nama):
            th.update(range(int(a), int(b) + 1))
        th.update(int(y) for y in PBB_TAHUN_RE.findall(nama))
    th = {y for y in th if 2000 <= y <= akhir}
    return str(akhir) if min(th) == akhir else f"{min(th)}-{akhir}"

LEPAS_RE = re.compile(r"(?i)(?<![a-z])(KTP|NPWP|REK|Rekening|SHM|IMB|KSK|Akta|KK|Doc PB|Legalitas)(?![a-z])")
LEGAL_DIR_RE = re.compile(r"(?i)legalitas|^legal\b")
SIMBIS_DIR_RE = re.compile(r"(?i)simbis|renewal|rekontrak|retermin|rentermin")   # subfolder SIMBIS di folder SHM
TEMPLATE_CEK = "TEMPLATE: hanya Excel, tidak ada PDF = belum approve (tidak dicentang)"
TAHUN_RE = re.compile(r"^(20\d\d)(\s*-\s*\d{1,2})?$")
BULAN_RE = re.compile(r"(?i)^(\d{1,2}\s*[.\-]?\s*)?(" + "|".join(sorted(BULAN, key=len, reverse=True))
                      + r")\.?(\s+20\d\d)?$")
JENIS_SEG = {"rekontrak": "REKONTRAK", "retermin": "RETERMIN", "rentermin": "RETERMIN", "replace": "REPLACE"}
WADAH_LAIN = re.compile(r"(?i)^(simbis done|surabaya|sby|berkas pembayaran pbb.*|proyek percepatan.*|pending)$")
LUAR_CABANG = re.compile(r"(?i)^(kaltim|kalimantan|samarinda|smd|balikpapan)$")
# kata di dalam nama folder/file: 'Gatot Subroto SMD', 'PB GATSU PELITA SAMARINDA' -> bukan cabang Surabaya.
# 'Kalimantan' TIDAK dipakai: itu juga nama jalan (Jl. Kalimantan Jember / Gresik).
LUAR_CABANG_KATA = re.compile(r"(?i)(?<![a-z])(kaltim|samarinda|smd|balikpapan|bontang|tenggarong|"
                              r"teluk\s*l[aeu]r[ou]ng)(?![a-z])")      # Teluk Lerong = kelurahan di Samarinda


def luar_cabang(rel: str) -> str:
    """Kata luar cabang di path (setelah akar), '' bila tidak ada."""
    m = LUAR_CABANG_KATA.search(rel)
    return m.group(1).upper() if m else ""
NAMA_TIDAK_VALID = re.compile(r'[<>:"/\\|?*]')
JENIS_KATA = [("retermin", "RETERMIN"), ("rentermin", "RETERMIN"), ("rekontrak", "REKONTRAK"),
              ("replace", "REPLACE"), ("rplc", "REPLACE"), ("toko baru", "TOKO BARU"), ("new store", "TOKO BARU")]
URUT_BAGIAN = {"LEGALITAS": 0, "PSM": 1, "SIMBIS": 2, "PBB": 3}


def wadah(nama: str) -> bool:
    n = nama.strip()
    return bool(TAHUN_RE.match(n) or BULAN_RE.match(n) or n.lower() in JENIS_SEG or WADAH_LAIN.match(n))


@dataclass
class Unit:
    rel: str
    kind: str            # folder | file | lepas
    bagian: str          # LEGALITAS | PSM | SIMBIS | PBB
    sumber: str          # REKONTRAK | NEW STORE | CLOSING | RENOVASI | TP | PSM | SHM | PBB
    segs: list[str]      # nama yang dicocokkan dengan toko
    tahun: str = ""
    jenis: str = ""
    tujuan: str = ""
    cek: list[str] = field(default_factory=list)
    jumlah_file: int = 0
    dasar_jenis: str = ""
    template: bool = False
    luar: str = ""          # kata luar cabang di path (SMD, SAMARINDA, ...): tidak dicari


def file_legalitas(g: GIndex, rel: str) -> list[str]:
    """File folder LEGALITAS. Untuk folder di 8. SHM: subfolder SIMBIS (renewal/rekontrak/...) tidak ikut,
    karena jadi unit SIMBIS sendiri."""
    if not rel.lower().startswith(AKAR_SHM.lower() + "\\"):
        return g.files_recursive(rel)
    n = g.get(rel)
    if not n:
        return []
    out = [join(n.rel, f) for f in n.files]
    for c in g.children(n.rel):
        if not SIMBIS_DIR_RE.search(c.name):
            out += g.files_recursive(c.rel)
    return out


def tanpa_pdf(files: list[str]) -> bool:
    nyata = [f for f in files if f.rsplit("\\", 1)[-1].lower() not in ("desktop.ini", "thumbs.db")]
    return bool(nyata) and not any(f.lower().endswith(".pdf") for f in nyata)


@dataclass
class Kandidat:
    bagian: str
    sumber: str
    rel: str
    kind: str
    tujuan: str
    tahun: str = ""
    jenis: str = ""
    skor: float = 0.0
    yakin: bool = False
    centang: bool = False
    catatan: list[str] = field(default_factory=list)
    toko_lain: list[tuple[str, float]] = field(default_factory=list)
    dari_csv: bool = False
    status_csv: str = ""
    ada: bool = True
    jumlah_file: int = 0
    cek_nama: bool = False          # nama tujuan belum pasti: user periksa/edit dulu
    dasar: list[str] = field(default_factory=list)
    template: bool = False          # folder SIMBIS hanya Excel: belum approve
    asal_csv: str = ""              # CSV | INGATAN (sumber pengetahuan bila dari_csv)

    @property
    def kunci(self) -> tuple[str, bool]:
        return self.rel.lower(), self.kind == "lepas"


@dataclass
class HasilCari:
    kode: str
    store: object | None
    kandidat: list[Kandidat]
    info: list[str] = field(default_factory=list)


def _jenis_dari_file(files: list[str]) -> tuple[str, str]:
    for f in files:
        if "_-_" in f:
            kiri = f.split("_-_")[0].lower()
            for w, j in JENIS_KATA:
                if w in kiri:
                    return j, "file _-_"
    hit: dict[str, int] = {}
    for f in files:
        low = f.lower()
        ada = {j for w, j in JENIS_KATA if w in low}
        if len(ada) == 1:          # nama template 'Rekontrak & Retermin' (2 jenis) bukan bukti
            j = ada.pop()
            hit[j] = hit.get(j, 0) + 1
    if hit:
        return max(hit, key=hit.get), "nama file (tanpa _-_)"
    return "", ""


def _sumber_dari_rel(rel: str) -> tuple[str, str]:
    """Untuk kandidat dari CSV: sumber + tahun folder dari path."""
    low = rel.lower()
    sumber = "REKONTRAK"
    if low.startswith(AKAR_TP.lower()):
        sumber = "TP"
    else:
        for akar, s, _ in AKAR_SIMBIS:
            if low.startswith(akar.lower().rsplit("\\surabaya", 1)[0]):
                sumber = s
    m = re.search(r"\\(20\d\d)(?:-\d\d)?\\", rel)
    return sumber, (m.group(1) if m else "")


class Finder:
    def __init__(self, g: GIndex, stores: list, pemetaan: dict[str, list[BarisPemetaan]] | None = None,
                 min_skor: float = 0.6):
        self.g = g
        self.min_skor = min_skor
        self.pemetaan = pemetaan or {}
        self._pemilik = pemilik_path(self.pemetaan)
        self._units: list[Unit] | None = None
        self._skor: list[dict[str, float]] | None = None
        self.set_stores(stores)

    def set_stores(self, stores: list):
        self.stores = {s.kode: s for s in stores}
        self._fitur: dict[str, FiturToko] = {k: fitur_toko(s) for k, s in self.stores.items()}
        self._skor = None

    def set_index(self, g: GIndex):
        self.g, self._units, self._skor = g, None, None

    # ------------------------------------------------------------ unit sumber
    def units(self) -> list[Unit]:
        if self._units is None:
            u: list[Unit] = []
            u += self._units_psm()
            u += self._units_shm()
            u += self._units_pbb()
            for akar, sumber, jenis in AKAR_SIMBIS:
                for y in self.g.children(akar):
                    if TAHUN_RE.match(y.name.strip()):
                        u += self._turun(y, sumber, y.name.strip()[:4], jenis)
            u += self._units_tp()
            for x in u:
                x.luar = luar_cabang(x.rel)
                if not x.luar and x.kind in ("folder", "lepas"):     # nama file di dalam folder, mis. 'PB SMD.xlsx'
                    n = self.g.get(x.rel)
                    for f in (n.files if n else []):
                        if not LEWATI_FILE.search(f) and luar_cabang(f):
                            x.luar = f"{luar_cabang(f)} (nama file {f})"
                            break
            self._units = u
        return self._units

    def _units_psm(self):
        for kota in self.g.children(AKAR_PSM):
            if re.match(r"^\d+\.", kota.name) or "claude" in kota.name.lower():
                continue
            for rel in self.g.files_recursive(kota.rel):
                nama = rel.rsplit("\\", 1)[-1]
                m = re.search(r"(20\d\d)", nama)
                yield Unit(rel, "file", "PSM", "PSM", [kota.name, nama], tahun=m.group(1) if m else "",
                           tujuan="2. PSM", jumlah_file=1)

    def _units_shm(self):
        for kota in self.g.children(AKAR_SHM):
            for c in self.g.children(kota.rel):
                sub = self.g.children(c.rel)
                simbis = [s for s in sub if SIMBIS_DIR_RE.search(s.name)]
                cek = ["cek isi (SHM)"]
                if len(simbis) < len(sub):
                    cek.append("isi subfolder digabung rata ke 1. LEGALITAS")
                if simbis:
                    cek.append("folder SIMBIS di dalamnya dipisah: " + ", ".join(s.name for s in simbis))
                n = len(file_legalitas(self.g, c.rel))
                if n:
                    yield Unit(c.rel, "folder", "LEGALITAS", "SHM", [kota.name, c.name], tujuan="1. LEGALITAS",
                               cek=cek, jumlah_file=n)
                for s in simbis:            # mis. 'SIMBIS RENEWAL': ditaruh di luar 1. LEGALITAS, nama asli
                    n_s = len(self.g.files_recursive(s.rel))
                    if n_s:                 # folder kosong (mis. 'SIMBIS PROJECT' isi desktop.ini) dilewati
                        yield Unit(s.rel, "folder", "SIMBIS", "SHM", [kota.name, c.name], tujuan=" ".join(
                            s.name.split()).upper(), cek=["folder SIMBIS dari dalam folder SHM (di luar 1. LEGALITAS)"],
                            jumlah_file=n_s)
            for f in kota.files:
                yield Unit(join(kota.rel, f), "file", "LEGALITAS", "SHM", [kota.name, f], tujuan="1. LEGALITAS",
                           cek=["cek isi (SHM)"], jumlah_file=1)

    def _units_pbb(self):
        for y in self.g.children(AKAR_PBB):
            m = re.search(r"(20\d\d)", y.name)
            if not m:
                continue
            tahun = m.group(1)

            def unit(rel, kind, nama, n):
                files = self.g.files_recursive(rel) if kind == "folder" else [rel]
                t = f"PEMBAYARAN PBB {tahun_pbb(files, tahun)}" + (
                    " PROPORSIONAL" if "proporsional" in nama.lower() else "")
                return Unit(rel, kind, "PBB", "PBB", [nama], tahun=tahun, tujuan=t, jumlah_file=n)

            stack = [y]
            while stack:
                w = stack.pop()
                for c in self.g.children(w.rel):
                    if wadah(c.name):
                        stack.append(c)
                    else:
                        yield unit(c.rel, "folder", c.name, len(self.g.files_recursive(c.rel)))
                if w is not y:                                # file lepas di folder bulan / BERKAS
                    for f in w.files:
                        yield unit(join(w.rel, f), "file", f, 1)

    def _units_tp(self):
        stack = [self.g.get(AKAR_TP)] if self.g.get(AKAR_TP) else []
        while stack:
            w = stack.pop()
            for c in self.g.children(w.rel):
                if wadah(c.name):
                    stack.append(c)
                else:
                    yield from self._unit_folder(c, "TP", "", "", [c.name])

    def _turun(self, node: Node, sumber: str, tahun: str, jenis: str, hint: str = ""):
        for c in self.g.children(node.rel):
            if LUAR_CABANG.match(c.name.strip()):
                continue                                      # folder Kaltim/Samarinda: bukan cabang Surabaya
            if wadah(c.name):
                yield from self._turun(c, sumber, tahun, jenis, JENIS_SEG.get(c.name.strip().lower(), hint))
            else:
                yield from self._unit_folder(c, sumber, tahun, jenis or hint, [c.name], hint_seg=bool(hint))

    def _unit_folder(self, node: Node, sumber: str, tahun: str, jenis: str, segs: list[str],
                     hint_seg: bool = False):
        semua_file = self.g.files_recursive(node.rel)
        if not semua_file:
            return
        nama_file = [f.rsplit("\\", 1)[-1] for f in (node.files or semua_file)]
        cek = []
        if not node.files:
            cek.append("file ada di subfolder")
        dasar = ""
        if sumber in ("REKONTRAK", "TP"):
            j_file, dasar = _jenis_dari_file(nama_file)
            if j_file and (not jenis or dasar == "file _-_"):
                jenis = j_file
            elif jenis:
                dasar = "nama folder (Rekontrak/Retermin)"
            if not jenis:
                cek.append("jenis belum diketahui")
            elif dasar != "file _-_":
                cek.append(f"jenis dari {dasar}")
        renov = ""
        if sumber in ("REKONTRAK", "TP") and jenis != "RENOVASI":
            renov = next((n for n in (f.rsplit("\\", 1)[-1] for f in semua_file)
                          if RENOV_FILE.search(n.rsplit(".", 1)[0]) and not LEWATI_FILE.search(n)), "")
        plus = " + RENOVASI" if renov else ""
        if renov:
            cek.append(f"+ RENOVASI dari nama file: {renov}")
        if sumber == "TP":
            tujuan = (f"{jenis}{plus} (TP25)" if jenis else f"{plus.strip(' +')} (TP25)".strip())
            cek.append("tahun belum pasti (baca PDF)")
        else:
            tujuan = f"{tahun} {jenis or 'CEK JENIS'}{plus}"
            cek.append("tahun dari folder, belum cek PDF")
        template = sumber in ("REKONTRAK", "TP") and tanpa_pdf(semua_file)
        if template:
            cek.insert(0, TEMPLATE_CEK)
        yield Unit(node.rel, "folder", "SIMBIS", sumber, segs, tahun, jenis, tujuan, cek, len(semua_file),
                   dasar_jenis=dasar, template=template)
        legal = [f for f in node.files if LEPAS_RE.search(f)]
        if legal:
            yield Unit(node.rel, "lepas", "LEGALITAS", sumber, segs, tahun, jenis, "1. LEGALITAS",
                       ["hanya file legalitas lepas: " + ", ".join(legal[:4]) + (" ..." if len(legal) > 4 else "")],
                       len(legal))
        stack = list(self.g.children(node.rel))
        while stack:
            c = stack.pop()
            if LEGAL_DIR_RE.search(c.name):
                yield Unit(c.rel, "folder", "LEGALITAS", sumber, segs + [c.name], tahun, jenis, "1. LEGALITAS",
                           ["subfolder legalitas"], len(self.g.files_recursive(c.rel)))
            else:
                stack.extend(self.g.children(c.rel))

    # ------------------------------------------------------------ skor
    def _hitung_skor(self) -> list[dict[str, float]]:
        if self._skor is None:
            out = []
            fit = list(self._fitur.values())
            cache: dict[tuple, dict[str, float]] = {}
            for u in self.units():
                kata, angka = tokens_path(u.segs)
                key = (tuple(kata), tuple(angka), u.tahun)
                if key not in cache:
                    sc = {}
                    if kata:
                        for f in fit:
                            if bisa_cocok(kata, f) and f.mungkin_tahun(u.tahun):
                                s = skor(kata, angka, f)
                                if s >= 0.4:
                                    sc[f.kode] = round(s, 3)
                    cache[key] = sc
                out.append(cache[key])
            self._skor = out
        return self._skor

    # ------------------------------------------------------------ cari
    def cari(self, kode: str, pakai_csv: bool = True) -> HasilCari:
        kode = str(kode).strip()
        store = self.stores.get(kode)
        hasil = HasilCari(kode, store, [])
        if store is None:
            hasil.info.append(f"Kode {kode} tidak ada di Excel.")
        kand: dict[tuple[str, bool], Kandidat] = {}
        units, skor_all = self.units(), self._hitung_skor()
        for u, sc in zip(units, skor_all):
            s = sc.get(kode)
            if s is None or u.luar:
                continue
            best = max(sc.values())
            if s < best - 0.1 or s < self.min_skor:
                continue
            lain = sorted(((k, v) for k, v in sc.items() if k != kode and v >= s - 0.1), key=lambda x: -x[1])
            catatan = list(u.cek)
            sama = [k for k, v in lain if v >= s - 0.02]
            yakin = s >= 0.9 and not sama
            if s < 0.9:
                catatan.insert(0, f"RAGU: skor {s:.2f} < 0.9")
            if sama:
                catatan.insert(0, "RAGU: skor sama/dekat dengan " + ", ".join(sama))
            elif s < best:
                catatan.insert(0, "RAGU: toko lain skor lebih tinggi")
            centang = yakin
            if u.sumber == "CLOSING":
                catatan.insert(0, "folder Closing: cek isi dulu")
                centang = False
            if u.template:
                yakin = centang = False
            k = Kandidat(u.bagian, u.sumber, u.rel, u.kind, u.tujuan, u.tahun, u.jenis, s, yakin, centang,
                         catatan, lain[:5], jumlah_file=u.jumlah_file, template=u.template)
            kand[k.kunci] = k
        if pakai_csv:
            self._gabung_csv(kode, kand, hasil)
        for k in kand.values():
            if NAMA_TIDAK_VALID.search(k.tujuan):
                k.catatan.insert(0, "nama folder tujuan tidak valid, edit dulu")
                k.centang = False
        hasil.kandidat = sorted(kand.values(), key=lambda k: (URUT_BAGIAN.get(k.bagian, 9), k.tujuan, k.rel.lower()))
        return hasil

    # ------------------------------------------------------------ tahap 3
    def lengkapi_periode(self, hasil: HasilCari, penentu, progress=None) -> HasilCari:
        """Baca isi file (PDF/xlsx) folder SIMBIS: tahun mulai sewa, jenis, + RENOVASI.
        Kandidat dari CSV: nama final user dipertahankan, beda hasil baca dicatat saja."""
        unit_map = {(u.rel.lower(), u.kind): u for u in self.units()}
        target = [k for k in hasil.kandidat if k.bagian == "SIMBIS" and k.kind == "folder" and k.ada
                  and k.sumber != "SHM"]                  # folder SIMBIS dari SHM: nama asli dipertahankan
        for i, k in enumerate(target):
            if progress:
                progress(i, len(target), k.rel)
            u = unit_map.get((k.rel.lower(), "folder"))
            sumber, tahun_f = (u.sumber, u.tahun) if u else _sumber_dari_rel(k.rel)
            jenis0, dasar0 = (u.jenis, u.dasar_jenis) if u else ("", "")
            if not u and sumber in ("NEW STORE", "RENOVASI", "CLOSING"):
                jenis0 = {"NEW STORE": "TOKO BARU", "RENOVASI": "RENOVASI", "CLOSING": "CLOSING"}[sumber]
            h = penentu.tentukan(k.rel, sumber, tahun_f, jenis0, dasar0)
            saran = h.nama(tp25=sumber == "TP")
            k.dasar = h.dasar
            if h.luar:                                     # isi PDF: lokasi Samarinda / Balikpapan / ...
                k.yakin = k.centang = False
                k.catatan.insert(0, f"LUAR CABANG dari isi file: {h.luar}. Jangan dimasukkan")
            if k.dari_csv and k.status_csv.upper() == "OK":     # nama CSV sudah dicek user: dipertahankan
                if saran.upper() != k.tujuan.upper():
                    k.catatan.append(f"baca isi file: {saran} (beda dengan CSV)")
                continue
            if k.dari_csv and (not h.jenis or not h.tahun):          # hasil baca kurang lengkap: pakai CSV
                k.catatan.append(f"baca isi file: {saran} (kurang lengkap, nama CSV dipakai)")
                k.cek_nama = True
                continue
            if k.dari_csv and saran.upper() != k.tujuan.upper():
                k.catatan.append(f"nama CSV {k.tujuan} (status {k.status_csv}) diganti hasil baca isi file")
            k.tujuan, k.tahun, k.jenis = saran, h.tahun, h.jenis
            k.catatan = [c for c in k.catatan if not c.startswith(("tahun ", "jenis "))] + h.cek
            k.cek_nama = not h.yakin
            if k.cek_nama:
                k.catatan.insert(0, "CEK NAMA: tahun/jenis belum pasti, periksa sebelum copy")
        penentu.simpan_cache()
        return hasil

    def _gabung_csv(self, kode: str, kand: dict, hasil: HasilCari):
        rows = self.pemetaan.get(kode, [])
        di_csv = set()
        for b in rows:
            if not b.sumber:
                if b.copy is False and b.status:
                    hasil.info.append(f"CSV: {b.bagian}: {b.status} - {b.catatan}")
                continue
            for src in b.sumber:
                key = (src.lower(), b.lepas)
                if luar_cabang(src):          # mis. CSV pasang 'Slamet Riyadi SMD' (Samarinda) ke toko Jember
                    hasil.info.append(f"CSV: sumber luar cabang ({luar_cabang(src)}) dibuang: "
                                      f"{src.rsplit(chr(92), 1)[-1]}")
                    continue
                di_csv.add(key)
                k = kand.get(key)
                if k is None:
                    jenis = self.g.jenis(src)
                    kind = "lepas" if b.lepas else ("file" if jenis == "file" else "folder")
                    t = b.tujuan.upper()
                    bagian = ("LEGALITAS" if t.startswith("1. LEGALITAS") else "PSM" if t.startswith("2. PSM")
                              else "PBB" if "PBB" in t else "SIMBIS")
                    k = Kandidat(bagian, "CSV", src, kind, b.tujuan, skor=1.0, ada=jenis is not None,
                                 jumlah_file=len(self.g.files_recursive(src)) if jenis == "dir" else (1 if jenis else 0))
                    if jenis is None:
                        k.catatan.append("sumber di CSV tidak ada di G")
                    m = re.match(r"10\. PBB\\PBB (20\d\d)\\", src)
                    if bagian == "PBB" and b.asal == "CSV" and m and jenis:
                        files = self.g.files_recursive(src) if jenis == "dir" else [src]
                        th = tahun_pbb(files, m.group(1))
                        if "-" in th:
                            k.tujuan = re.sub(r"PBB 20\d\d(-20\d\d)?", f"PBB {th}", b.tujuan, count=1)
                            k.catatan.append(f"nama CSV {b.tujuan} diganti rentang tahun dari tagihan/bukti bayar")
                    kand[key] = k
                else:
                    k.catatan = [c for c in k.catatan if not c.startswith("RAGU")]
                    if (b.asal == "CSV" and k.bagian == "PBB" and PBB_RENTANG_NAMA_RE.search(k.tujuan)
                            and b.tujuan.upper() != k.tujuan.upper()):
                        # PBB tunggakan: rentang dari tagihan/bukti bayar menang atas nama CSV (ingatan tetap menang)
                        k.catatan.append(f"nama CSV {b.tujuan} diganti rentang tahun dari tagihan/bukti bayar")
                    elif b.tujuan and b.status.upper() == "OK":
                        k.tujuan = b.tujuan                   # nama final yang sudah OK di CSV lebih dipercaya
                    elif b.tujuan and b.tujuan.upper() != k.tujuan.upper():
                        k.catatan.append(f"CSV usul nama: {b.tujuan} (status {b.status}, belum pasti)")
                k.dari_csv = True
                k.status_csv = b.status
                k.asal_csv = b.asal
                k.yakin = b.copy and k.ada
                k.centang = b.copy and k.ada
                renewal = src.lower().startswith((AKAR_SIMBIS[0][0].lower(), AKAR_TP.lower()))
                if renewal and k.kind == "folder" and not k.template and tanpa_pdf(self.g.files_recursive(src)):
                    k.template = True
                    k.catatan.append(TEMPLATE_CEK)
                if k.template and b.status.upper() != "OK":      # CSV yang sudah OK tetap dipakai
                    k.yakin = k.centang = False
                if b.asal != "CSV":                       # ingatan otomatis: keputusan copy sebelumnya
                    info = f"{b.asal}: {b.catatan}"
                else:
                    info = f"CSV: {b.status}" + (f" - {b.catatan}" if b.catatan and b.status != "OK" else "")
                if not b.copy:
                    info += " (Copy?=TIDAK)"
                k.catatan.insert(0, info)
        for key, k in kand.items():
            if key in di_csv:
                continue
            pemilik = self._pemilik.get(key, set())
            if pemilik and kode not in pemilik:
                k.yakin = k.centang = False
                k.catatan.insert(0, "CSV: dipakai toko " + ", ".join(sorted(pemilik)))
            elif rows:
                k.catatan.insert(0, "BARU: belum ada di CSV / ingatan")

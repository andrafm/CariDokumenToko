"""Tahap 1: pembaca "List Data Toko Cabang Surabaya.xlsx".

- Kode toko baru 7 digit APA SAJA diterima (tidak ada batas range).
- Excel dibaca ulang otomatis bila file berubah (StoreRepository.refresh).
- File disalin ke folder temp dulu, jadi tetap bisa dibaca saat Excel terbuka.
- Kolom dicari dari nama header, bukan posisi, jadi aman bila kolom digeser.
"""
from __future__ import annotations

import datetime as dt
import os
import re
import shutil
import tempfile
from dataclasses import dataclass, field

import openpyxl

KODE_RE = re.compile(r"^\d{7}$")
EXCEL_EPOCH = dt.date(1899, 12, 30)
HEADER_SCAN_ROWS = 30
MAX_BARIS_KOSONG = 300          # berhenti setelah 300 baris kosong beruntun
MAX_BARIS = 200_000             # pengaman
BAD_CHARS = re.compile(r'[<>:"/\\|?*]')

# header Excel (huruf kecil, spasi dirapikan) -> nama field
HEADERS = {
    "kode toko baru": "kode",
    "kode toko lama": "kode_lama",
    "nama toko baru": "nama_baru",
    "nama toko lama": "nama_lama",
    "rh": "rh",
    "ac": "ac",
    "tahun go": "tahun_go",
    "kota/kabupaten": "kota",
    "kecamatan": "kecamatan",
    "jenis toko": "jenis",
    "tanggal tutup toko": "tanggal_tutup",
    "alamat toko": "alamat",
}
WAJIB = ("kode", "nama_baru")


class ExcelFormatError(Exception):
    pass


@dataclass
class Store:
    kode: str
    kode_lama: str = ""
    nama_baru: str = ""
    nama_lama: str = ""
    rh: str = ""
    ac: str = ""
    tahun_go: str = ""
    kota: str = ""
    kecamatan: str = ""
    jenis: str = ""
    alamat: str = ""
    tutup_ada: bool = False           # kolom Tanggal Tutup terisi (bukan '-')
    tanggal_tutup: dt.date | None = None
    tutup_raw: str = ""
    baris: int = 0

    @property
    def frc(self) -> bool:
        return self.kode.startswith("3032")

    @property
    def aktif(self) -> bool:
        """Tanggal tutup di masa depan = masih aktif (rencana tutup)."""
        if not self.tutup_ada:
            return True
        return bool(self.tanggal_tutup and self.tanggal_tutup > dt.date.today())

    @property
    def status(self) -> str:
        if self.aktif:
            if self.tanggal_tutup:
                return "AKTIF (rencana tutup " + self.tanggal_tutup.strftime("%d-%m-%Y") + ")"
            return "AKTIF"
        if self.tanggal_tutup:
            return "TUTUP " + self.tanggal_tutup.strftime("%d-%m-%Y")
        return "TUTUP " + self.tutup_raw

    @property
    def nama_folder(self) -> str:
        """<kode>. <NAMA BARU KAPITAL>[ (FRC)][ (CLOSE)]"""
        nama = re.sub(r"\s+", " ", BAD_CHARS.sub(" ", self.nama_baru)).strip().upper()
        nama = re.sub(r"^PLANET BAN\s*-\s*", "", nama).rstrip(". ")
        out = f"{self.kode}. {nama}"
        if self.frc and "FRC" not in nama.split():
            out += " (FRC)"
        if not self.aktif:
            out += " (CLOSE)"
        return out


@dataclass
class LoadResult:
    path: str
    stores: list[Store] = field(default_factory=list)
    warnings: list[str] = field(default_factory=list)
    mtime: float = 0.0
    size: int = 0
    loaded_at: dt.datetime | None = None

    @property
    def by_kode(self) -> dict[str, Store]:
        return {s.kode: s for s in self.stores}


def _text(v) -> str:
    if v is None:
        return ""
    if isinstance(v, float) and v.is_integer():
        v = int(v)
    if isinstance(v, (dt.datetime, dt.date)):
        return v.strftime("%d-%m-%Y")
    return re.sub(r"\s+", " ", str(v)).strip()


def _kode(v) -> str:
    if v is None:
        return ""
    if isinstance(v, float) and v.is_integer():
        v = int(v)
    s = str(v).strip()
    if re.fullmatch(r"\d+\.0+", s):
        s = s.split(".")[0]
    return s


def _tutup(v):
    """-> (aktif, tanggal, raw). '-' / kosong = aktif."""
    if v is None:
        return True, None, ""
    if isinstance(v, dt.datetime):
        return False, v.date(), v.strftime("%d-%m-%Y")
    if isinstance(v, dt.date):
        return False, v, v.strftime("%d-%m-%Y")
    if isinstance(v, (int, float)):
        return False, EXCEL_EPOCH + dt.timedelta(days=int(v)), str(int(v))
    s = str(v).strip()
    if s in ("", "-", "--"):
        return True, None, s
    if re.fullmatch(r"\d{4,6}(\.0+)?", s):
        n = int(float(s))
        return False, EXCEL_EPOCH + dt.timedelta(days=n), s
    for fmt in ("%d-%m-%Y", "%d/%m/%Y", "%Y-%m-%d"):
        try:
            return False, dt.datetime.strptime(s, fmt).date(), s
        except ValueError:
            pass
    return False, None, s


def _norm_header(v) -> str:
    return re.sub(r"\s+", " ", str(v)).strip().lower() if v is not None else ""


def load_stores(path: str, sheet: str | None = None) -> LoadResult:
    if not os.path.isfile(path):
        raise FileNotFoundError(f"File Excel tidak ada: {path}")
    st = os.stat(path)
    res = LoadResult(path=path, mtime=st.st_mtime, size=st.st_size)

    fd, tmp = tempfile.mkstemp(suffix=".xlsx", prefix="listtoko_")
    os.close(fd)
    try:
        shutil.copy2(path, tmp)
        wb = openpyxl.load_workbook(tmp, read_only=True, data_only=True)
        try:
            if sheet and sheet in wb.sheetnames:
                ws = wb[sheet]
            elif sheet:
                raise ExcelFormatError(f"Sheet '{sheet}' tidak ada. Sheet: {wb.sheetnames}")
            else:
                ws = wb.worksheets[0]

            col: dict[str, int] = {}
            header_row = 0
            kosong = 0
            seen: dict[str, int] = {}
            for i, row in enumerate(ws.iter_rows(values_only=True), 1):
                if i > MAX_BARIS:
                    res.warnings.append(f"Berhenti di baris {MAX_BARIS} (pengaman).")
                    break
                if not header_row:
                    names = [_norm_header(c) for c in row]
                    if "kode toko baru" in names:
                        header_row = i
                        for j, n in enumerate(names):
                            if n in HEADERS and HEADERS[n] not in col:
                                col[HEADERS[n]] = j
                        hilang = [w for w in WAJIB if w not in col]
                        if hilang:
                            raise ExcelFormatError(f"Kolom wajib tidak ada: {hilang}")
                    elif i >= HEADER_SCAN_ROWS:
                        raise ExcelFormatError("Header 'Kode Toko Baru' tidak ketemu di 30 baris pertama.")
                    continue

                if all(c is None or str(c).strip() == "" for c in row):
                    kosong += 1
                    if kosong >= MAX_BARIS_KOSONG:
                        break
                    continue
                kosong = 0

                def g(name):
                    j = col.get(name)
                    return row[j] if j is not None and j < len(row) else None

                kode = _kode(g("kode"))
                nama = _text(g("nama_baru"))
                if not kode:
                    if nama:
                        res.warnings.append(f"Baris {i}: ada nama '{nama}' tapi Kode Toko Baru kosong.")
                    continue
                if not KODE_RE.match(kode):
                    res.warnings.append(f"Baris {i}: kode '{kode}' bukan 7 digit, dilewati.")
                    continue
                if kode in seen:
                    res.warnings.append(f"Baris {i}: kode {kode} dobel (sudah di baris {seen[kode]}), dilewati.")
                    continue
                seen[kode] = i
                aktif, tgl, raw = _tutup(g("tanggal_tutup"))
                res.stores.append(Store(
                    kode=kode,
                    kode_lama=_text(g("kode_lama")),
                    nama_baru=nama,
                    nama_lama=_text(g("nama_lama")),
                    rh=_text(g("rh")),
                    ac=_text(g("ac")),
                    tahun_go=_text(g("tahun_go")),
                    kota=_text(g("kota")),
                    kecamatan=_text(g("kecamatan")),
                    jenis=_text(g("jenis")),
                    alamat=_text(g("alamat")),
                    tutup_ada=not aktif, tanggal_tutup=tgl, tutup_raw=raw, baris=i,
                ))
                if not nama:
                    res.warnings.append(f"Baris {i}: kode {kode} tanpa Nama Toko Baru.")
            if not header_row:
                raise ExcelFormatError("Header 'Kode Toko Baru' tidak ketemu.")
        finally:
            wb.close()
    finally:
        try:
            os.remove(tmp)
        except OSError:
            pass
    res.loaded_at = dt.datetime.now()
    return res


class StoreRepository:
    """Sumber data toko. Panggil refresh() sebelum dipakai: baca ulang bila Excel berubah."""

    def __init__(self, path: str, sheet: str | None = None):
        self.path = path
        self.sheet = sheet
        self.data: LoadResult | None = None
        self._by_kode: dict[str, Store] = {}

    def set_path(self, path: str, sheet: str | None = None):
        self.path, self.sheet, self.data = path, sheet, None

    def changed(self) -> bool:
        if self.data is None:
            return True
        try:
            st = os.stat(self.path)
        except OSError:
            return False
        return (st.st_mtime, st.st_size) != (self.data.mtime, self.data.size)

    def refresh(self, force: bool = False) -> bool:
        """True bila data dibaca ulang."""
        if not force and not self.changed():
            return False
        self.data = load_stores(self.path, self.sheet)
        self._by_kode = self.data.by_kode
        return True

    @property
    def stores(self) -> list[Store]:
        return self.data.stores if self.data else []

    def get(self, kode: str) -> Store | None:
        self.refresh()
        return self._by_kode.get(_kode(kode))

    def search(self, text: str) -> list[Store]:
        toks = [t for t in re.split(r"\s+", text.lower().strip()) if t]
        out = []
        for s in self.stores:
            hay = f"{s.kode} {s.kode_lama} {s.nama_baru} {s.nama_lama}".lower()
            if all(t in hay for t in toks):
                out.append(s)
        return sorted(out, key=lambda s: s.kode)
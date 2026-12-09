"""Tema gelap 'Arsip Malam': arang hangat + kuningan, huruf Bahnschrift (DIN) untuk antarmuka, Consolas untuk data.

Satu aksen saja (kuningan) untuk aksi utama dan pilihan. Warna status hanya untuk arti (ragu / cek / berhasil).
Tidak mengubah logika aplikasi, hanya tampilan.
"""
import ctypes
import sys
import tkinter as tk
from tkinter import font as tkfont
from tkinter import ttk

# ---------------------------------------------------------------- palet
BG = "#161412"          # dasar: arang hangat
PANEL = "#1e1b18"       # panel / tabel
NAIK = "#272320"        # tombol, kolom isian
GARIS = "#36302a"       # garis tipis
GARIS_TERANG = "#4a4239"
TEKS = "#ebe3d4"        # kertas
REDUP = "#9b917f"       # teks kedua
SAMAR = "#6c6458"
AKSEN = "#c9a24a"       # kuningan
AKSEN_TERANG = "#dcb862"
AKSEN_GELAP = "#3a3020"  # baris terpilih
DI_AKSEN = "#1a1610"    # teks di atas kuningan

OK = "#93b46f"          # hijau lumut
RAGU = "#e0b04a"
RAGU_BG = "#2a2416"
CEK = "#d56a52"         # bata
CEK_BG = "#311d18"
BARU_BG = "#1d2719"
INFO = "#7fa9b0"        # teal pudar (FRC)

KEPALA = "#1b1815"      # bilah kepala, sedikit lebih terang dari dasar
HOVER = "#231f1b"       # baris tabel saat dilewati kursor
BINGKAI_KARTU = "#3a3226"

UI = "Bahnschrift"
MONO = "Consolas"
TTD = ("Ink Free", "Segoe Script")       # huruf tanda pembuat (bawaan Windows), sama seperti Survei Lokasi Toko
_AKTIF = {"ui": "Segoe UI", "mono": "Courier New", "ttd": "Segoe UI"}     # diisi terapkan()


def campur(warna: str, latar: str, kuat: float) -> str:
    """Campur warna ke latar. kuat=0.45 -> terlihat seperti tulisan dengan opacity 45%."""
    a = [int(warna[i:i + 2], 16) for i in (1, 3, 5)]
    b = [int(latar[i:i + 2], 16) for i in (1, 3, 5)]
    return "#" + "".join(f"{round(y + (x - y) * kuat):02x}" for x, y in zip(a, b))


def huruf_ttd(ukuran: int):
    return (_AKTIF["ttd"], ukuran, "bold")


def _font(root, keluarga, cadangan):
    return keluarga if keluarga in tkfont.families(root) else cadangan


def gelapkan_judul(win):
    """Windows 10/11: bilah judul gelap + warna sama dengan latar."""
    if sys.platform != "win32":
        return
    try:
        win.update_idletasks()
        hwnd = ctypes.windll.user32.GetParent(win.winfo_id())
        dwm = ctypes.windll.dwmapi
        on = ctypes.c_int(1)
        for attr in (20, 19):                               # DWMWA_USE_IMMERSIVE_DARK_MODE (baru / lama)
            if dwm.DwmSetWindowAttribute(hwnd, attr, ctypes.byref(on), ctypes.sizeof(on)) == 0:
                break
        r, g, b = (int(BG[i:i + 2], 16) for i in (1, 3, 5))
        warna = ctypes.c_int(r | (g << 8) | (b << 16))
        dwm.DwmSetWindowAttribute(hwnd, 35, ctypes.byref(warna), ctypes.sizeof(warna))   # DWMWA_CAPTION_COLOR
    except Exception:
        pass


def terapkan(root: tk.Tk):
    ui = _font(root, UI, "Segoe UI")
    mono = _font(root, MONO, "Courier New")
    ada = set(tkfont.families(root))
    _AKTIF.update(ui=ui, mono=mono, ttd=next((f for f in TTD if f in ada), ui))
    root.configure(bg=BG)
    for nama, kel, uk in (("TkDefaultFont", ui, 10), ("TkTextFont", ui, 10), ("TkMenuFont", ui, 10),
                          ("TkHeadingFont", ui, 9), ("TkFixedFont", mono, 10)):
        try:
            tkfont.nametofont(nama).configure(family=kel, size=uk)
        except tk.TclError:
            pass
    # Combobox dropdown & dialog Tk biasa
    root.option_add("*TCombobox*Listbox.background", NAIK)
    root.option_add("*TCombobox*Listbox.foreground", TEKS)
    root.option_add("*TCombobox*Listbox.selectBackground", AKSEN_GELAP)
    root.option_add("*TCombobox*Listbox.selectForeground", AKSEN_TERANG)
    root.option_add("*TCombobox*Listbox.font", (ui, 10))

    s = ttk.Style(root)
    s.theme_use("clam")
    s.configure(".", background=BG, foreground=TEKS, fieldbackground=NAIK, bordercolor=GARIS,
                lightcolor=GARIS, darkcolor=GARIS, troughcolor=PANEL, focuscolor=AKSEN,
                selectbackground=AKSEN_GELAP, selectforeground=AKSEN_TERANG, insertcolor=AKSEN,
                font=(ui, 10))
    s.configure("TFrame", background=BG)
    s.configure("Panel.TFrame", background=PANEL)
    s.configure("Kepala.TFrame", background=BG)
    s.configure("TLabel", background=BG, foreground=TEKS)
    s.configure("Redup.TLabel", foreground=REDUP)
    s.configure("Samar.TLabel", foreground=SAMAR, font=(ui, 9))
    s.configure("Judul.TLabel", font=(ui, 14, "bold"), foreground=TEKS)
    s.configure("Sub.TLabel", font=(ui, 10), foreground=REDUP)
    s.configure("Bagian.TLabel", font=(ui, 9, "bold"), foreground=AKSEN)
    s.configure("Panel.TLabel", background=PANEL, foreground=TEKS)
    s.configure("PanelBagian.TLabel", background=PANEL, foreground=AKSEN, font=(ui, 9, "bold"))
    s.configure("PanelRedup.TLabel", background=PANEL, foreground=REDUP, font=(ui, 9))
    s.configure("PanelNilai.TLabel", background=PANEL, foreground=TEKS, font=(ui, 10, "bold"))
    s.configure("Status.TLabel", background=PANEL, foreground=REDUP, font=(ui, 9))
    s.configure("StatusErr.TLabel", background=PANEL, foreground=CEK, font=(ui, 9, "bold"))
    s.configure("Titik.TLabel", background=PANEL, foreground=AKSEN, font=(ui, 9))
    s.configure("TitikErr.TLabel", background=PANEL, foreground=CEK, font=(ui, 9))
    s.configure("TitikOk.TLabel", background=PANEL, foreground=OK, font=(ui, 9))
    # bilah kepala
    s.configure("Kepala.TFrame", background=KEPALA)
    s.configure("KepalaJudul.TLabel", background=KEPALA, foreground=TEKS, font=(ui, 14, "bold"))
    s.configure("KepalaSub.TLabel", background=KEPALA, foreground=REDUP, font=(ui, 9))
    s.configure("KepalaPil.TLabel", background=NAIK, foreground=REDUP, font=(ui, 9), padding=(10, 2))
    s.configure("KepalaPilOk.TLabel", background="#1f2619", foreground=OK, font=(ui, 9), padding=(10, 2))
    s.configure("KepalaPilErr.TLabel", background=CEK_BG, foreground=CEK, font=(ui, 9), padding=(10, 2))
    s.configure("Kosong.TLabel", background=PANEL, foreground=SAMAR, font=(ui, 11), justify="center")
    s.configure("Persen.TLabel", foreground=AKSEN_TERANG, font=(ui, 9, "bold"))

    # tombol: semua berbentuk tombol (kotak + bingkai). Utama = kuningan penuh.
    s.configure("TButton", background=NAIK, foreground=TEKS, bordercolor=GARIS_TERANG, lightcolor="#332e29",
                darkcolor=NAIK, padding=(10, 3), relief="raised", focusthickness=0)
    s.map("TButton", background=[("disabled", BG), ("pressed", GARIS), ("active", "#352f29")],
          foreground=[("disabled", SAMAR), ("active", AKSEN_TERANG)],
          bordercolor=[("active", AKSEN), ("focus", AKSEN)])
    s.configure("Utama.TButton", background=AKSEN, foreground=DI_AKSEN, bordercolor=AKSEN, lightcolor=AKSEN,
                darkcolor=AKSEN, font=(ui, 10, "bold"), padding=(14, 3))
    s.map("Utama.TButton", background=[("disabled", "#5b4c2c"), ("pressed", "#b08b3a"), ("active", AKSEN_TERANG)],
          foreground=[("disabled", "#2b2418"), ("active", DI_AKSEN)], bordercolor=[("active", AKSEN_TERANG)])
    s.configure("Bahaya.TButton", foreground=CEK)
    s.map("Bahaya.TButton", bordercolor=[("active", CEK)], foreground=[("disabled", SAMAR), ("active", CEK)])
    # tombol kecil (alat tabel, ganti/buka folder): tetap kotak bertepi, hanya lebih kecil
    s.configure("Tipis.TButton", font=(ui, 9), padding=(8, 1))
    s.configure("PanelTipis.TButton", background=NAIK, font=(ui, 9), padding=(8, 0))

    s.configure("TEntry", fieldbackground=NAIK, foreground=TEKS, bordercolor=GARIS_TERANG, lightcolor=NAIK,
                darkcolor=NAIK, padding=(6, 2), insertcolor=AKSEN)
    s.map("TEntry", bordercolor=[("focus", AKSEN)], fieldbackground=[("readonly", PANEL)],
          foreground=[("readonly", TEKS)])
    s.configure("Cari.TEntry", padding=(8, 3))
    s.configure("TCombobox", fieldbackground=NAIK, background=NAIK, foreground=TEKS, arrowcolor=REDUP,
                bordercolor=GARIS_TERANG, padding=(6, 2))
    s.map("TCombobox", fieldbackground=[("readonly", NAIK)], foreground=[("readonly", TEKS)],
          bordercolor=[("focus", AKSEN)], arrowcolor=[("active", AKSEN)])
    for w in ("TCheckbutton", "TRadiobutton"):
        s.configure(w, background=BG, foreground=TEKS, indicatorbackground=NAIK, indicatorforeground=AKSEN,
                    indicatormargin=(0, 0, 6, 0), focusthickness=0)
        s.map(w, background=[("active", BG)], foreground=[("active", AKSEN_TERANG)],
              indicatorbackground=[("selected", AKSEN), ("active", GARIS)],
              indicatorforeground=[("selected", DI_AKSEN)])

    s.configure("Treeview", background=PANEL, fieldbackground=PANEL, foreground=TEKS, bordercolor=GARIS,
                lightcolor=PANEL, darkcolor=PANEL, rowheight=22, font=(ui, 10))
    s.map("Treeview", background=[("selected", AKSEN_GELAP)], foreground=[("selected", AKSEN_TERANG)])
    s.configure("Treeview.Heading", background=BG, foreground=REDUP, bordercolor=GARIS, lightcolor=BG,
                darkcolor=BG, relief="flat", font=(ui, 9, "bold"), padding=(6, 3))
    s.map("Treeview.Heading", background=[("active", NAIK)], foreground=[("active", AKSEN)])
    s.layout("Treeview", [("Treeview.treearea", {"sticky": "nswe"})])          # tanpa bingkai 3D

    # scrollbar tipis tanpa panah (gaya aplikasi modern)
    for o, sisi in (("Vertical", "ns"), ("Horizontal", "ew")):
        s.layout(f"{o}.TScrollbar", [(f"{o}.Scrollbar.trough", {"sticky": sisi, "children": [
            (f"{o}.Scrollbar.thumb", {"expand": "1", "sticky": "nswe"})]})])
        s.configure(f"{o}.TScrollbar", background=GARIS_TERANG, troughcolor=PANEL, bordercolor=PANEL,
                    lightcolor=GARIS_TERANG, darkcolor=GARIS_TERANG, gripcount=0, arrowsize=9)
        s.map(f"{o}.TScrollbar", background=[("active", AKSEN), ("pressed", AKSEN_TERANG)],
              lightcolor=[("active", AKSEN)], darkcolor=[("active", AKSEN)])
    s.configure("Horizontal.TProgressbar", background=AKSEN, troughcolor=NAIK, bordercolor=NAIK,
                lightcolor=AKSEN, darkcolor=AKSEN, thickness=6)
    s.configure("TPanedwindow", background=BG)
    s.configure("Sash", sashthickness=8, gripcount=0, background=BG, lightcolor=BG, bordercolor=BG)
    s.configure("TSeparator", background=GARIS)
    s.configure("TLabelframe", background=BG, bordercolor=GARIS)
    s.configure("TLabelframe.Label", background=BG, foreground=AKSEN, font=(ui, 9, "bold"))
    gelapkan_judul(root)
    return ui, mono


def gaya_text(w: tk.Text, mono: str):
    w.configure(bg=PANEL, fg=REDUP, insertbackground=AKSEN, selectbackground=AKSEN_GELAP,
                selectforeground=AKSEN_TERANG, relief="flat", bd=0, highlightthickness=1,
                highlightbackground=GARIS, highlightcolor=GARIS_TERANG, padx=8, pady=4, font=(mono, 9))
    w.tag_configure("ok", foreground=OK)
    w.tag_configure("err", foreground=CEK)
    w.tag_configure("ringkas", foreground=AKSEN_TERANG)


def pohon_path(rel: str) -> str:
    """'A\\B\\C.pdf' -> baris bertingkat supaya path panjang mudah dibaca."""
    bag = [b for b in rel.split("\\") if b]
    return "\n".join(("   " * (i - 1) + "└ " if i else "") + b for i, b in enumerate(bag))


class TooltipSel:
    """Tampilkan isi penuh sel Treeview saat kursor diam di atasnya.

    teks_fn(iid, kolom_id) -> str | (judul, isi) | None.
    """

    def __init__(self, tree: ttk.Treeview, teks_fn, jeda: int = 350):
        self.tree, self.fn, self.jeda = tree, teks_fn, jeda
        self.win = None
        self.job = None
        self.kunci = None
        tree.bind("<Motion>", self._gerak, add="+")
        for ev in ("<Leave>", "<ButtonPress>", "<MouseWheel>", "<KeyPress>"):
            tree.bind(ev, self._tutup, add="+")

    def _gerak(self, e):
        t = self.tree
        kunci = None
        if t.identify_region(e.x, e.y) == "cell":
            iid, col = t.identify_row(e.y), t.identify_column(e.x)
            if iid and col:
                kunci = (iid, t.column(col, "id"))
        if kunci == self.kunci:
            return
        self._tutup()
        self.kunci = kunci
        if kunci:
            self.job = t.after(self.jeda, lambda: self._tampil(e.x_root, e.y_root))

    def _tampil(self, x, y):
        self.job = None
        if not self.kunci:
            return
        try:
            isi = self.fn(*self.kunci)
        except Exception:
            isi = None
        if not isi:
            return
        judul, teks = isi if isinstance(isi, tuple) else ("", isi)
        w = tk.Toplevel(self.tree)
        w.wm_overrideredirect(True)
        w.attributes("-topmost", True)
        bingkai = tk.Frame(w, bg=PANEL, highlightthickness=1, highlightbackground=AKSEN, bd=0)
        bingkai.pack()
        if judul:
            tk.Label(bingkai, text=judul, bg=PANEL, fg=AKSEN, font=(_AKTIF["ui"], 8, "bold"),
                     anchor="w", padx=10, pady=0).pack(fill="x", pady=(6, 0))
        tk.Label(bingkai, text=teks, justify="left", anchor="w", bg=PANEL, fg=TEKS, wraplength=900,
                 font=(_AKTIF["mono"], 10), padx=10).pack(fill="x", pady=(2, 8))
        w.update_idletasks()
        lw, lh = w.winfo_reqwidth(), w.winfo_reqheight()
        sw, sh = w.winfo_screenwidth(), w.winfo_screenheight()
        x = max(4, min(x + 14, sw - lw - 8))
        y = y + 20 if y + 20 + lh < sh - 40 else max(4, y - lh - 12)
        w.geometry(f"+{x}+{y}")
        self.win = w

    def _tutup(self, *_):
        if self.job:
            self.tree.after_cancel(self.job)
            self.job = None
        if self.win:
            self.win.destroy()
            self.win = None
        self.kunci = None


def kartu(parent, padding=(12, 8)) -> tuple:
    """Panel bergaya kartu: bingkai kuningan pudar 1 px. Kembalikan (luar, isi)."""
    luar = tk.Frame(parent, bg=PANEL, highlightthickness=1, highlightbackground=BINGKAI_KARTU, bd=0)
    isi = ttk.Frame(luar, style="Panel.TFrame", padding=padding)
    isi.pack(fill="both", expand=True)
    return luar, isi


def garis_aksen(parent, kuat=0.35):
    """Garis tipis kuningan pudar (pemisah kepala)."""
    return tk.Frame(parent, bg=campur(AKSEN, BG, kuat), height=1)


class HoverBaris:
    """Baris Treeview menyala saat kursor lewat. Baris berwarna arti (ragu/cek/toko/...) dibiarkan."""

    def __init__(self, tree: ttk.Treeview, jangan=("ragu", "cek", "toko", "baru", "belum", "tanpa")):
        self.tree, self.jangan, self.akhir = tree, set(jangan), None
        tree.tag_configure("hover", background=HOVER)
        tree.bind("<Motion>", self._gerak, add="+")
        tree.bind("<Leave>", lambda e: self._set(None), add="+")

    def _set(self, iid):
        t = self.tree
        if self.akhir and t.exists(self.akhir):
            t.item(self.akhir, tags=tuple(x for x in t.item(self.akhir, "tags") if x != "hover"))
        self.akhir = None
        if iid and t.exists(iid):
            tags = t.item(iid, "tags")
            if not (set(tags) & self.jangan):
                t.item(iid, tags=tuple(tags) + ("hover",))
                self.akhir = iid

    def _gerak(self, e):
        iid = self.tree.identify_row(e.y)
        if iid != self.akhir:
            self._set(iid)


def toast(root, judul: str, isi: str, warna: str = OK, lama_ms: int = 5000):
    """Notifikasi kecil di pojok kanan bawah jendela, hilang sendiri (klik = tutup)."""
    w = tk.Toplevel(root)
    w.wm_overrideredirect(True)
    w.attributes("-topmost", True)
    try:
        w.attributes("-alpha", 0.0)
    except tk.TclError:
        pass
    b = tk.Frame(w, bg=PANEL, highlightthickness=1, highlightbackground=warna)
    b.pack()
    tk.Frame(b, bg=warna, width=4).pack(side="left", fill="y")
    k = tk.Frame(b, bg=PANEL)
    k.pack(side="left", padx=(12, 16), pady=10)
    tk.Label(k, text=judul, bg=PANEL, fg=warna, font=(_AKTIF["ui"], 10, "bold"), anchor="w").pack(fill="x")
    tk.Label(k, text=isi, bg=PANEL, fg=TEKS, font=(_AKTIF["ui"], 9), justify="left", anchor="w",
             wraplength=380).pack(fill="x", pady=(2, 0))
    w.update_idletasks()
    x = root.winfo_rootx() + root.winfo_width() - w.winfo_reqwidth() - 24
    y = root.winfo_rooty() + root.winfo_height() - w.winfo_reqheight() - 48
    w.geometry(f"+{max(x, 0)}+{max(y, 0)}")

    def alpha(a, arah):
        try:
            if not w.winfo_exists():
                return
            w.attributes("-alpha", a)
        except tk.TclError:
            return
        if arah > 0 and a < 0.97:
            w.after(20, alpha, min(a + 0.12, 0.97), 1)
        elif arah < 0 and a > 0.05:
            w.after(20, alpha, a - 0.1, -1)
        elif arah < 0:
            w.destroy()
    alpha(0.1, 1)
    w.after(lama_ms, alpha, 0.97, -1)
    for x_ in (w, b, k, *k.winfo_children()):
        x_.bind("<Button-1>", lambda e: w.destroy())
    return w


def toplevel(win: tk.Toplevel):
    win.configure(bg=BG)
    gelapkan_judul(win)


def tanya_teks(parent, judul: str, pesan: str, contoh: str, awal: str = "") -> str | None:
    """Kotak isian satu baris bertema gelap. None = batal."""
    w = tk.Toplevel(parent)
    w.title(judul)
    w.transient(parent)
    w.resizable(False, False)
    toplevel(w)
    hasil = {"v": None}
    f = ttk.Frame(w, padding=(22, 18))
    f.pack(fill="both", expand=True)
    ttk.Label(f, text=pesan.upper(), style="Bagian.TLabel").pack(anchor="w")
    v = tk.StringVar(value=awal)
    e = ttk.Entry(f, textvariable=v, width=48, style="Cari.TEntry", font=(MONO, 11))
    e.pack(fill="x", pady=(8, 4))
    ttk.Label(f, text=contoh, style="Samar.TLabel").pack(anchor="w")
    tb = ttk.Frame(f)
    tb.pack(fill="x", pady=(16, 0))

    def ok(*_):
        hasil["v"] = v.get()
        w.destroy()
    ttk.Button(tb, text="Simpan", command=ok, style="Utama.TButton").pack(side="right")
    ttk.Button(tb, text="Batal", command=w.destroy).pack(side="right", padx=8)
    e.bind("<Return>", ok)
    w.bind("<Escape>", lambda *_: w.destroy())
    e.focus_set()
    e.select_range(0, "end")
    w.update_idletasks()
    x = parent.winfo_rootx() + (parent.winfo_width() - w.winfo_width()) // 2
    y = parent.winfo_rooty() + (parent.winfo_height() - w.winfo_height()) // 3
    w.geometry(f"+{max(x, 0)}+{max(y, 0)}")
    w.grab_set()
    parent.wait_window(w)
    return hasil["v"]

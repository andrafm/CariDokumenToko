"""Cari Dokumen Toko Surabaya - aplikasi GUI (tkinter).

1. Pilih satu / beberapa toko (Ctrl/Shift + klik).
2. Klik "Cari dokumen" -> tabel kandidat dari G (opsi: baca PDF untuk tahun & jenis).
3. Centang / hapus centang, ubah nama folder tujuan bila perlu (klik dua kali kolom Tujuan).
4. Klik "Copy terpilih" -> copy ke folder tujuan (default D:\\SD\\DATA TOKO SURABAYA, bisa diganti).
   File sudah ada di tujuan: Skip (default) atau Replace kalau beda (file lama disimpan di _CADANGAN FILE LAMA).
5. Tombol "Laporan sinkron": cari dokumen di G yang belum ada di folder tujuan. Hanya laporan, tanpa copy.
G hanya dibaca. Log: log\\<kode>_<tanggal>.csv, laporan sinkron: log\\sinkron_<tanggal>.csv
"""
import os
import queue
import sys
import threading
import time
import traceback
import tkinter as tk
from tkinter import filedialog, messagebox, ttk

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

# APP_DIR = folder data (config, cache, log): di samping exe saat jalan sebagai exe
from core.config import (APLIKASI, APP_DIR, ASET_DIR, PEMBUAT, TAHUN, VERSI, load_config,  # noqa: E402
                         path_data, save_config)  # noqa: E402
from core.copier import NAMA_TIDAK_VALID, Copier, TugasCopy  # noqa: E402
from core.excel_reader import StoreRepository  # noqa: E402
from core.finder import LEPAS_RE, Finder  # noqa: E402
from core.g_index import GIndex  # noqa: E402
from core.ingatan import HASIL_DIINGAT, muat_pengetahuan  # noqa: E402
from core.ingatan import catat as catat_ingatan  # noqa: E402
import tema  # noqa: E402

POLL_MS = 3000
CACHE_G = os.path.join(APP_DIR, "cache", "g_index.json")
CACHE_PDF = os.path.join(APP_DIR, "cache", "periode.json")
CACHE_SINKRON = os.path.join(APP_DIR, "cache", "sinkron_snapshot.json")
LOG_DIR = os.path.join(APP_DIR, "log")
INGATAN = os.path.join(APP_DIR, "ingatan.csv")      # dicatat otomatis setelah copy
DEFAULT_TUJUAN = r"D:\SD\DATA TOKO SURABAYA"
CENTANG, KOSONG = "☑", "☐"

INFO_FIELDS = [
    ("Kode baru / lama", lambda s: f"{s.kode} / {s.kode_lama or '-'}"),
    ("Status", lambda s: s.status + ("  (FRC)" if s.frc else "")),
    ("Kota / Kec.", lambda s: f"{s.kota} / {s.kecamatan}"),
    ("Folder tujuan", lambda s: s.nama_folder),
]


class App(tk.Tk):
    def __init__(self):
        try:   # ikon taskbar sendiri (bukan ikon Python)
            import ctypes
            ctypes.windll.shell32.SetCurrentProcessExplicitAppUserModelID("AndraFM.CariDokumenToko")
        except Exception:
            pass
        super().__init__()
        self.title(f"{APLIKASI}  ·  v{VERSI}")
        # ukuran awal menyesuaikan layar (sisakan ruang taskbar), posisi di tengah
        sw, sh = self.winfo_screenwidth(), self.winfo_screenheight()
        lw, lt = min(1350, sw - 40), min(860, sh - 90)
        self.geometry(f"{lw}x{lt}+{max((sw - lw) // 2, 0)}+{max((sh - 50 - lt) // 2, 0)}")
        self.minsize(min(1000, lw), min(650, lt))
        try:
            self._ikon = tk.PhotoImage(file=os.path.join(ASET_DIR, "ikon.png"))
            self.iconphoto(True, self._ikon)
        except tk.TclError:
            self._ikon = None
        self._t_mulai = None
        self.cfg = load_config()
        if not self.cfg.get("tujuan_copy"):
            self.cfg["tujuan_copy"] = self.cfg.get("tujuan_d") or DEFAULT_TUJUAN
        self.repo = StoreRepository(self.cfg["excel_path"], self.cfg.get("excel_sheet"))
        self.g = None
        self.finder = None
        self.pem = {}
        self.items = {}          # iid -> dict(kode, store, k=Kandidat, centang, tujuan, hasil)
        self.q = queue.Queue()
        self.sibuk = False
        self.batal = threading.Event()
        self._build()
        self.after(100, lambda: self.reload(force=True))
        self.after(200, self._muat_g)
        self.after(POLL_MS, self._poll)
        self.after(100, self._pump)

    # ================================================================ UI
    def _build(self):
        ui, mono = tema.terapkan(self)
        self.font_ui, self.font_mono = ui, mono
        # --- bilah kepala: ikon, nama, versi, tanda pembuat | status G
        kep = ttk.Frame(self, style="Kepala.TFrame", padding=(14, 7))
        kep.pack(fill="x")
        tema.garis_aksen(self).pack(fill="x")
        klik = []
        try:
            self._ikon_kecil = tk.PhotoImage(file=os.path.join(ASET_DIR, "ikon_32.png"))
            klik.append(tk.Label(kep, image=self._ikon_kecil, bg=tema.KEPALA))
            klik[-1].pack(side="left", padx=(0, 10))
        except tk.TclError:
            pass
        klik.append(ttk.Label(kep, text=APLIKASI, style="KepalaJudul.TLabel"))
        klik[-1].pack(side="left")
        ttk.Label(kep, text=f"v{VERSI}  ·  by", style="KepalaSub.TLabel").pack(side="left", padx=(10, 5),
                                                                             pady=(5, 0))
        klik.append(tk.Label(kep, text=PEMBUAT, bg=tema.KEPALA, fg=tema.campur(tema.AKSEN, tema.KEPALA, 0.6),
                             font=tema.huruf_ttd(11)))
        klik[-1].pack(side="left", pady=(2, 0))
        for w in klik:
            w.configure(cursor="hand2")
            w.bind("<Button-1>", lambda e: self.tentang())
        self.pil_g = ttk.Label(kep, text="●  Membaca G…", style="KepalaPil.TLabel")
        self.pil_g.pack(side="right")
        ttk.Label(kep, text="Cabang Surabaya   ·   G hanya dibaca", style="KepalaSub.TLabel").pack(
            side="right", padx=(0, 14))

        luar = ttk.Frame(self, padding=(12, 8, 12, 4))
        luar.pack(fill="both", expand=True)
        src = ttk.Frame(luar)
        src.pack(fill="x")
        src.columnconfigure(1, weight=1)
        self.path_var = tk.StringVar(value=self.cfg["excel_path"])
        self.tujuan_var = tk.StringVar(value=self.cfg["tujuan_copy"])
        for r, (judul, var, tombol) in enumerate((
                ("EXCEL", self.path_var, (("Ganti", self.pick_excel), ("Muat ulang", lambda: self.reload(force=True)))),
                ("TUJUAN COPY", self.tujuan_var, (("Pilih folder", self.pilih_tujuan),
                                                  ("Default", lambda: self.set_tujuan(
                                                      self.cfg.get("tujuan_d") or DEFAULT_TUJUAN)),
                                                  ("Buka", lambda: self.buka(self.tujuan_var.get())))))):
            ttk.Label(src, text=judul, style="Bagian.TLabel").grid(row=r, column=0, sticky="w", padx=(0, 10), pady=1)
            ttk.Entry(src, textvariable=var, state="readonly", width=40,
                      font=(mono, 10) if r == 0 else (mono, 10, "bold")).grid(row=r, column=1, sticky="ew", pady=1)
            for c, (t, cmd) in enumerate(tombol):
                ttk.Button(src, text=t, command=cmd, style="Tipis.TButton").grid(row=r, column=2 + c, sticky="ew",
                                                                                padx=(6, 0), pady=1)

        ttk.Separator(luar).pack(fill="x", pady=(8, 6))

        # --- cari toko
        r3 = ttk.Frame(luar)
        r3.pack(fill="x", pady=(0, 4))
        ttk.Label(r3, text="TOKO", style="Bagian.TLabel").pack(side="left", padx=(0, 10))
        self.qv = tk.StringVar()
        ent = ttk.Entry(r3, textvariable=self.qv, font=(ui, 11), width=32, style="Cari.TEntry")
        ent.pack(side="left")
        ent.bind("<Return>", lambda e: self.cari_toko())
        ent.focus_set()
        self.qv.trace_add("write", lambda *a: self.fill_list())
        ttk.Label(r3, text="kode atau nama   ·   Ctrl / Shift + klik untuk pilih banyak toko",
                  style="Samar.TLabel").pack(side="left", padx=14)
        self.count_lbl = ttk.Label(r3, text="", style="Redup.TLabel")
        self.count_lbl.pack(side="right")

        main = ttk.PanedWindow(luar, orient="vertical")
        main.pack(fill="both", expand=True)

        # --- atas: daftar toko + info
        atas = ttk.PanedWindow(main, orient="horizontal")
        left = ttk.Frame(atas)
        cols = ("kode", "nama_baru", "nama_lama", "status")
        self.tree = ttk.Treeview(left, columns=cols, show="headings", selectmode="extended", height=7)
        for c, t, w in (("kode", "KODE", 80), ("nama_baru", "NAMA TOKO BARU", 250),
                        ("nama_lama", "NAMA TOKO LAMA", 230), ("status", "STATUS", 150)):
            self.tree.heading(c, text=t, anchor="w")
            self.tree.column(c, width=w, anchor="w")
        self.tree.tag_configure("tutup", foreground=tema.SAMAR)
        self.tree.tag_configure("frc", foreground=tema.INFO)
        sb = ttk.Scrollbar(left, orient="vertical", command=self.tree.yview)
        self.tree.configure(yscrollcommand=sb.set)
        self.tree.pack(side="left", fill="both", expand=True)
        sb.pack(side="left", fill="y")
        self.tree.bind("<<TreeviewSelect>>", lambda e: self.show_selected())
        self.tree.bind("<Double-1>", lambda e: self.cari_dokumen())
        tema.TooltipSel(self.tree, lambda iid, c: self._teks_panjang(self.tree, iid, c, 28))
        tema.HoverBaris(self.tree)
        atas.add(left, weight=3)
        info_luar, info = tema.kartu(atas, (12, 8))
        ttk.Label(info, text="INFO TOKO", style="PanelBagian.TLabel").grid(row=0, column=0, columnspan=2,
                                                                          sticky="w", pady=(0, 4))
        self.info = {}
        nilai = []
        info.columnconfigure(1, weight=1)
        info.bind("<Configure>", lambda e: [n.configure(wraplength=max(e.width - 190, 120)) for n in nilai])
        for r, (label, _) in enumerate(INFO_FIELDS, start=1):
            ttk.Label(info, text=label, style="PanelRedup.TLabel").grid(row=r, column=0, sticky="nw",
                                                                         padx=(0, 14), pady=1)
            v = tk.StringVar(value="-")
            n = ttk.Label(info, textvariable=v, wraplength=260, style="PanelNilai.TLabel")
            n.grid(row=r, column=1, sticky="nw", pady=1)
            nilai.append(n)
            self.info[label] = v
        atas.add(info_luar, weight=2)
        main.add(atas, weight=2)

        # --- tengah: kandidat
        tengah = ttk.Frame(main, padding=(0, 8, 0, 0))
        ab = ttk.Frame(tengah)
        ab.pack(fill="x", pady=(0, 4))
        ttk.Label(ab, text="DOKUMEN DI G", style="Bagian.TLabel").pack(side="left", padx=(0, 12))
        self.btn_cari = ttk.Button(ab, text="Cari dokumen", command=self.cari_dokumen, style="Utama.TButton")
        self.btn_cari.pack(side="left")
        self.pdf_var = tk.BooleanVar(value=True)
        ttk.Checkbutton(ab, text="Baca PDF (tahun & jenis)", variable=self.pdf_var).pack(side="left", padx=12)
        ttk.Button(ab, text="Scan ulang G", command=lambda: self._muat_g(paksa=True)).pack(side="left")
        self.btn_sinkron = ttk.Button(ab, text="Laporan sinkron", command=self.laporan_sinkron)
        self.btn_sinkron.pack(side="left", padx=6)
        # alat tabel: baris sendiri, tombol teks saja
        alat = ttk.Frame(tengah)
        alat.pack(fill="x", pady=(0, 4))
        ttk.Label(alat, text="Klik kolom pertama / Spasi = centang   ·   arahkan kursor ke sel = lihat isi penuh",
                  style="Samar.TLabel").pack(side="left")
        for t, cmd in reversed((("Centang YAKIN", self.centang_yakin),
                                ("Kosongkan centang", lambda: self.set_centang_semua(False)),
                                ("Ubah nama tujuan", self.ubah_tujuan), ("Buka sumber di G", self.buka_sumber),
                                ("Bersihkan tabel", self.bersihkan_tabel))):
            ttk.Button(alat, text=t, command=cmd, style="Tipis.TButton").pack(side="right", padx=(6, 0))

        kc = ("pilih", "kode", "bagian", "tujuan", "status", "file", "sumber", "catatan", "hasil")
        frame_k = ttk.Frame(tengah)
        frame_k.pack(fill="both", expand=True)
        self.kt = ttk.Treeview(frame_k, columns=kc, show="headings", selectmode="extended")
        for c, t, w, st in (("pilih", "", 36, False), ("kode", "KODE", 76, False),
                            ("bagian", "BAGIAN", 104, False),
                            ("tujuan", "FOLDER TUJUAN  (klik 2x = ubah)", 300, False),
                            ("status", "YAKIN?", 112, False), ("file", "FILE", 50, False),
                            ("sumber", "SUMBER DI G", 420, False), ("catatan", "CATATAN", 380, False),
                            ("hasil", "HASIL COPY", 150, False)):
            self.kt.heading(c, text=t, anchor="center" if c in ("pilih", "file") else "w")
            self.kt.column(c, width=w, anchor="center" if c in ("pilih", "file") else "w", stretch=st)
        self.kt.tag_configure("ragu", background=tema.RAGU_BG, foreground=tema.RAGU)
        self.kt.tag_configure("cek", background=tema.CEK_BG, foreground="#e9a493")
        self.kt.tag_configure("toko", background=tema.BG, foreground=tema.AKSEN, font=(ui, 10, "bold"))
        self.kt.tag_configure("ok", foreground=tema.OK)
        self.kt.tag_configure("err", foreground=tema.CEK)
        ky = ttk.Scrollbar(frame_k, orient="vertical", command=self.kt.yview)
        kx = ttk.Scrollbar(frame_k, orient="horizontal", command=self.kt.xview)
        self.kt.configure(yscrollcommand=ky.set, xscrollcommand=kx.set)
        self.kt.grid(row=0, column=0, sticky="nsew")
        ky.grid(row=0, column=1, sticky="ns")
        kx.grid(row=1, column=0, sticky="ew")
        frame_k.rowconfigure(0, weight=1)
        frame_k.columnconfigure(0, weight=1)
        self.kt.bind("<Button-1>", self._klik_kandidat)
        self.kt.bind("<Double-1>", self._dobel_kandidat)
        self.kt.bind("<space>", lambda e: self.toggle_terpilih())
        tema.TooltipSel(self.kt, self._teks_tooltip)
        tema.HoverBaris(self.kt)
        self.kosong_lbl = ttk.Label(frame_k, style="Kosong.TLabel", anchor="center",
                                    text="Belum ada dokumen.\n\nPilih toko di daftar atas, lalu klik  Cari dokumen  (F5).\n"
                                         "Bisa pilih banyak toko sekaligus dengan Ctrl / Shift + klik.")
        main.add(tengah, weight=5)

        # --- bawah: copy + log
        bawah = ttk.Frame(main, padding=(0, 8, 0, 0))
        cb = ttk.Frame(bawah)
        cb.pack(fill="x", pady=(0, 4))
        ttk.Label(cb, text="COPY", style="Bagian.TLabel").pack(side="left", padx=(0, 12))
        self.btn_copy = ttk.Button(cb, text="Copy terpilih (0)", command=self.copy_terpilih, style="Utama.TButton")
        self.btn_copy.pack(side="left")
        self.btn_batal = ttk.Button(cb, text="Batal", command=self.batal.set, state="disabled",
                                    style="Bahaya.TButton")
        self.btn_batal.pack(side="left", padx=6)
        ttk.Label(cb, text="File sudah ada:", style="Redup.TLabel").pack(side="left", padx=(16, 8))
        self.mode_var = tk.StringVar(value="skip")       # selalu mulai 'skip' (aman)
        ttk.Radiobutton(cb, text="Skip", value="skip", variable=self.mode_var).pack(side="left")
        ttk.Radiobutton(cb, text="Replace kalau beda  (lama ke _CADANGAN)", value="replace",
                        variable=self.mode_var).pack(side="left", padx=10)
        ttk.Button(cb, text="Folder data", command=lambda: self.buka(APP_DIR), style="Tipis.TButton").pack(
            side="right")
        ttk.Button(cb, text="Ingatan", command=self.buka_ingatan, style="Tipis.TButton").pack(side="right",
                                                                                           padx=(0, 6))
        self.persen_lbl = ttk.Label(cb, text="", style="Persen.TLabel", width=18)
        self.persen_lbl.pack(side="right", padx=(0, 8))
        self.prog = ttk.Progressbar(cb, mode="determinate")
        self.prog.pack(side="left", fill="x", expand=True, padx=12)
        # log + tanda pembuat di kanan (warna dicampur ke latar = terlihat seperti opacity ±45%)
        logk = tk.Frame(bawah, bg=tema.PANEL, highlightthickness=1, highlightbackground=tema.GARIS)
        logk.pack(fill="both", expand=True)
        ttd = tk.Frame(logk, bg=tema.PANEL)
        ttd.pack(side="right", padx=(10, 20))
        tk.Label(ttd, text=PEMBUAT, bg=tema.PANEL, fg=tema.campur(tema.AKSEN, tema.PANEL, 0.45),
                 font=tema.huruf_ttd(22)).pack(anchor="e")
        tk.Label(ttd, text=f"{APLIKASI}  ·  v{VERSI}  ·  © {TAHUN}", bg=tema.PANEL,
                 fg=tema.campur(tema.REDUP, tema.PANEL, 0.55), font=(ui, 8)).pack(anchor="e")
        self.log_txt = tk.Text(logk, height=4, wrap="none")
        tema.gaya_text(self.log_txt, mono)
        self.log_txt.configure(highlightthickness=0)
        self.log_txt.pack(side="left", fill="both", expand=True)
        main.add(bawah, weight=2)

        st = ttk.Frame(self, style="Panel.TFrame", padding=(12, 3))
        st.pack(fill="x", side="bottom", before=luar)
        self.titik = ttk.Label(st, text="●", style="Titik.TLabel")
        self.titik.pack(side="left", padx=(0, 8))
        self.status = tk.StringVar(value="Memuat...")
        self.status_lbl = ttk.Label(st, textvariable=self.status, style="Status.TLabel")
        self.status_lbl.pack(side="left")
        self.warn_btn = ttk.Button(st, text="Peringatan Excel (0)", command=self.show_warnings,
                                   style="PanelTipis.TButton")
        self.warn_btn.pack(side="right")
        ttk.Button(st, text="Tentang", command=self.tentang, style="PanelTipis.TButton").pack(side="right",
                                                                                                padx=(0, 6))
        ttk.Label(st, text="F5 cari  ·  Ctrl+Enter copy  ·  Ctrl+F cari toko", style="Status.TLabel").pack(
            side="right", padx=(0, 14))

        # shortcut keyboard
        self.bind("<F5>", lambda e: self.cari_dokumen())
        self.bind("<Control-Return>", lambda e: self.copy_terpilih())
        self.bind("<Control-f>", lambda e: (ent.focus_set(), ent.select_range(0, "end")))
        self.bind("<F1>", lambda e: self.tentang())
        self._cek_kosong()

    # ================================================================ thread helper
    def _jalan(self, fn, *args):
        """Jalankan fn di thread latar. fn boleh kirim pesan lewat self.q.put((jenis, data))."""
        def wrap():
            try:
                fn(*args)
            except Exception as e:
                with open(os.path.join(APP_DIR, "error.log"), "a", encoding="utf-8") as f:
                    f.write(traceback.format_exc() + "\n")
                self.q.put(("error", f"{type(e).__name__}: {e}"))
            finally:
                self.q.put(("selesai", None))
        self.set_sibuk(True)
        threading.Thread(target=wrap, daemon=True).start()

    def _pump(self):
        try:
            while True:
                jenis, data = self.q.get_nowait()
                if jenis == "status":
                    self.set_status(data)
                elif jenis == "log":
                    self.tulis_log_layar(data)
                elif jenis == "prog":
                    i, n = data
                    self.prog.configure(maximum=max(n, 1), value=i)
                    self._tampil_persen(i, n)
                elif jenis == "toast":
                    tema.toast(self, *data)
                elif jenis == "ingatan_baru":
                    self.pem = self._muat_pengetahuan()
                    if self.g:
                        self.finder = Finder(self.g, self.repo.stores, self.pem)
                elif jenis == "pil_g":
                    self.pil_g.configure(text="●  Membaca G…", style="KepalaPil.TLabel")
                elif jenis == "error":
                    self.set_status("Gagal: " + data, error=True)
                    messagebox.showerror("Gagal", data)
                elif jenis == "g_siap":
                    self._g_siap()
                elif jenis == "hasil_cari":
                    self._tampil_hasil(*data)
                elif jenis == "hasil_copy":
                    self._tandai_hasil(*data)
                elif jenis == "hasil_sinkron":
                    self._tampil_sinkron(data)
                elif jenis == "selesai":
                    self.set_sibuk(False)
        except queue.Empty:
            pass
        self.after(100, self._pump)

    def set_sibuk(self, b):
        self.sibuk = b
        s = "disabled" if b else "normal"
        self.btn_cari.configure(state=s)
        self.btn_copy.configure(state=s)
        self.btn_sinkron.configure(state=s)
        self.btn_batal.configure(state="normal" if b else "disabled")
        self.configure(cursor="watch" if b else "")
        self._t_mulai = None
        if not b:
            self.prog.configure(value=0)
            self.persen_lbl.configure(text="")
            self.update_hitung()

    def _tampil_persen(self, i, n):
        """'42%  ·  sisa ±1 mnt' di samping bilah progres."""
        if i == 0 or self._t_mulai is None:
            self._t_mulai = time.time()
        pct = int(i * 100 / max(n, 1))
        teks = f"{pct}%"
        if i >= 2:
            sisa = (time.time() - self._t_mulai) / i * (n - i)
            teks += "  ·  sisa ±" + (f"{int(sisa)} dtk" if sisa < 90 else f"{round(sisa / 60)} mnt")
        self.persen_lbl.configure(text=teks)

    # ================================================================ Excel
    def reload(self, force=False):
        try:
            changed = self.repo.refresh(force=force)
        except Exception as e:
            self.set_status(f"Gagal baca Excel: {e}", error=True)
            return
        if changed or force:
            d = self.repo.data
            self.fill_list()
            self.warn_btn.configure(text=f"Peringatan Excel ({len(d.warnings)})")
            if self.finder:
                self.finder.set_stores(d.stores)
            self.set_status(f"{len(d.stores)} toko terbaca dari Excel ({d.loaded_at:%H:%M:%S}).")

    def _poll(self):
        try:
            if self.repo.changed():
                self.reload(force=True)
        finally:
            self.after(POLL_MS, self._poll)

    def fill_list(self):
        keep = set(self.tree.selection())
        self.tree.delete(*self.tree.get_children())
        hasil = self.repo.search(self.qv.get())
        for s in hasil:
            tags = ("tutup",) if not s.aktif else (("frc",) if s.frc else ())
            self.tree.insert("", "end", iid=s.kode, values=(s.kode, s.nama_baru, s.nama_lama, s.status), tags=tags)
        self.count_lbl.configure(text=f"{len(hasil)} dari {len(self.repo.stores)} toko")
        keep = [k for k in keep if self.tree.exists(k)]
        if keep:
            self.tree.selection_set(keep)
        elif len(hasil) == 1:
            self.tree.selection_set(hasil[0].kode)

    def cari_toko(self):
        t = self.qv.get().strip()
        if t.isdigit() and len(t) == 7:
            s = self.repo.get(t)
            if s is None:
                self.set_status(f"Kode {t} tidak ada di Excel. Tambah barisnya di Excel lalu simpan.", error=True)
                return
            self.fill_list()
            self.tree.selection_set(s.kode)
            self.tree.see(s.kode)
        elif self.tree.get_children():
            self.tree.selection_set(self.tree.get_children()[0])

    def show_selected(self):
        sel = self.tree.selection()
        self.btn_cari.configure(text=f"Cari dokumen ({len(sel)} toko)" if sel else "Cari dokumen")
        if not sel:
            return
        s = self.repo.get(sel[-1])
        if s:
            for label, fn in INFO_FIELDS:
                self.info[label].set(fn(s) or "-")

    def show_warnings(self):
        w = self.repo.data.warnings if self.repo.data else []
        messagebox.showinfo("Peringatan Excel", "\n".join(w[:60]) if w else "Tidak ada peringatan.")

    def pick_excel(self):
        p = filedialog.askopenfilename(title="Pilih List Data Toko", filetypes=[("Excel", "*.xlsx *.xlsm")],
                                       initialdir=os.path.dirname(self.cfg["excel_path"]))
        if not p:
            return
        p = os.path.normpath(p)
        self.cfg["excel_path"] = p
        save_config(self.cfg)
        self.path_var.set(p)
        self.repo.set_path(p, self.cfg.get("excel_sheet"))
        self.reload(force=True)

    # ================================================================ tujuan
    def pilih_tujuan(self):
        p = filedialog.askdirectory(title="Pilih folder tujuan copy", initialdir=self.tujuan_var.get(),
                                    mustexist=False)
        if p:
            self.set_tujuan(os.path.normpath(p))

    def set_tujuan(self, p):
        c = Copier(self.cfg["basis_g"], p, self.cfg.get("folder_dilarang", []), LOG_DIR)
        masalah = c.masalah_tujuan()
        if masalah:
            messagebox.showerror("Folder tujuan ditolak", masalah)
            return
        self.cfg["tujuan_copy"] = p
        save_config(self.cfg)
        self.tujuan_var.set(p)
        self.set_status(f"Tujuan copy: {p}")

    # ================================================================ G + cari
    def _muat_g(self, paksa=False):
        if self.sibuk:
            return

        def kerja():
            self.q.put(("status", "Membaca daftar folder G..." + (" (scan ulang)" if paksa else "")))
            self.q.put(("pil_g", None))
            base = self.cfg["basis_g"]
            if paksa:
                g = GIndex(base).scan()
                g.save(CACHE_G)
            else:
                g = GIndex.load_or_scan(base, CACHE_G, max_umur_jam=12)
            self.g = g
            self.pem = self._muat_pengetahuan()
            self.q.put(("g_siap", None))
        self._jalan(kerja)

    def _muat_pengetahuan(self):
        """CSV pemetaan (kalau ada) + ingatan otomatis dari copy sebelumnya."""
        return muat_pengetahuan(path_data(self.cfg.get("pemetaan_csv")), INGATAN, self.cfg["basis_g"])

    def buka_ingatan(self):
        if not os.path.exists(INGATAN):
            messagebox.showinfo("Ingatan", "Belum ada ingatan. Setiap baris yang berhasil di-copy akan dicatat "
                                           "otomatis, lalu dipakai sebagai YAKIN (INGAT) di pencarian berikutnya.\n\n"
                                           f"File: {INGATAN}")
            return
        self.buka(INGATAN)

    def _g_siap(self):
        self.finder = Finder(self.g, self.repo.stores, self.pem)
        self.pil_g.configure(text=f"●  G siap  ·  {len(self.g.nodes):,} folder".replace(",", "."),
                             style="KepalaPilOk.TLabel")
        self.set_status(f"G siap: {len(self.g.nodes)} folder (dibaca {self.g.scanned_at:%d-%m-%Y %H:%M}). "
                        "Pilih toko lalu klik 'Cari dokumen'.")

    def cari_dokumen(self):
        if self.sibuk:
            return
        if not self.finder:
            messagebox.showinfo("Tunggu", "Daftar folder G belum siap. Tunggu sebentar.")
            return
        kode = list(self.tree.selection())
        if not kode:
            messagebox.showinfo("Pilih toko", "Pilih toko dulu di daftar (Ctrl/Shift + klik untuk banyak toko).")
            return
        baca_pdf = self.pdf_var.get()

        def kerja():
            penentu = None
            if baca_pdf:
                from core.periode import PenentuPeriode
                penentu = PenentuPeriode(self.g, CACHE_PDF)
            for i, k in enumerate(kode):
                self.q.put(("status", f"Mencari toko {k} ({i + 1}/{len(kode)})..."))
                h = self.finder.cari(k)
                if penentu:
                    def prog(j, n, rel, k=k):
                        self.q.put(("status", f"Toko {k}: baca isi file {j + 1}/{n} ...{rel[-50:]}"))
                        self.q.put(("prog", (j, n)))
                    self.finder.lengkapi_periode(h, penentu, prog)
                self.q.put(("hasil_cari", (k, h)))
            self.q.put(("status", f"Selesai cari {len(kode)} toko. Periksa centang & nama, lalu 'Copy terpilih'."))
        self._jalan(kerja)

    def _tampil_hasil(self, kode, h):
        for iid in [i for i, it in self.items.items() if it["kode"] == kode]:
            self.items.pop(iid)
            if self.kt.exists(iid):
                self.kt.delete(iid)
        if self.kt.exists("toko_" + kode):
            self.kt.delete("toko_" + kode)
        store = h.store
        nama = (store.nama_baru.upper() if store else "(tidak ada di Excel)")
        ket = f"{len(h.kandidat)} kandidat   ·   folder: {store.nama_folder if store else '-'}"
        if h.info:
            ket += "   ·   " + " | ".join(h.info)[:200]
        self.kt.insert("", "end", iid="toko_" + kode, tags=("toko",),
                       values=("", kode, "", nama, "", "", ket, "", ""))
        for i, k in enumerate(h.kandidat):
            iid = f"{kode}|{i}"
            self.items[iid] = {"kode": kode, "store": store, "k": k, "centang": k.centang, "tujuan": k.tujuan,
                               "hasil": ""}
            self.kt.insert("", "end", iid=iid, values=self._nilai(iid), tags=self._tag(iid))
        self.update_hitung()

    def _status_teks(self, k):
        if k.template:
            return "TEMPLATE"
        if k.cek_nama:
            return "CEK NAMA"
        if k.dari_csv and k.asal_csv == "INGATAN":
            return "YAKIN (INGAT)"
        if k.dari_csv:
            return "YAKIN (CSV)" if k.yakin else "CSV"
        return f"YAKIN {k.skor:.2f}" if k.yakin else f"RAGU {k.skor:.2f}"

    def _nilai(self, iid):
        it = self.items[iid]
        k = it["k"]
        return (CENTANG if it["centang"] else KOSONG, it["kode"], k.bagian, it["tujuan"], "•  " + self._status_teks(k),
                k.jumlah_file, k.rel, " | ".join(k.catatan + k.dasar), it["hasil"])

    def _tag(self, iid):
        it = self.items[iid]
        k = it["k"]
        tags = []
        if k.cek_nama or k.template or NAMA_TIDAK_VALID.search(it["tujuan"]) or not k.ada:
            tags.append("cek")
        elif not k.yakin:
            tags.append("ragu")
        if it["hasil"].startswith("copied"):
            tags.append("ok")
        elif it["hasil"].startswith(("error", "batal")):
            tags.append("err")
        return tuple(tags)

    @staticmethod
    def _teks_panjang(tree, iid, col, batas):
        """Isi sel apa adanya, hanya kalau panjang (kemungkinan terpotong)."""
        try:
            v = str(tree.set(iid, col))
        except tk.TclError:
            return None
        return v if len(v) > batas else None

    def _isi_sumber(self, k, maks=12):
        """Daftar file yang ikut ter-copy (dari indeks G, tanpa membuka G lagi)."""
        if k.kind == "file" or not self.g:
            return ""
        if k.kind == "lepas":
            n = self.g.get(k.rel)
            files = [f for f in (n.files if n else []) if LEPAS_RE.search(f)]
        else:
            files = [f[len(k.rel) + 1:] for f in self.g.files_recursive(k.rel)]
        if not files:
            return "\n\n(kosong)"
        baris = ["  · " + f for f in files[:maks]]
        if len(files) > maks:
            baris.append(f"  … dan {len(files) - maks} file lagi")
        return f"\n\n{len(files)} file:\n" + "\n".join(baris)

    def _teks_tooltip(self, iid, col):
        it = self.items.get(iid)
        if not it:
            return self._teks_panjang(self.kt, iid, col, 40)
        k = it["k"]
        if col == "sumber":
            return ("SUMBER DI G   ·   klik 2x = buka folder", tema.pohon_path(k.rel) + self._isi_sumber(k))
        if col == "catatan":
            isi = k.catatan + k.dasar
            return ("CATATAN", "\n".join("• " + c for c in isi)) if isi else None
        if col == "tujuan":
            return ("FOLDER TUJUAN   ·   klik 2x = ubah", it["tujuan"])
        if col == "hasil":
            return ("HASIL COPY", it["hasil"]) if it["hasil"] else None
        return self._teks_panjang(self.kt, iid, col, 16)

    def _refresh(self, iid):
        self.kt.item(iid, values=self._nilai(iid), tags=self._tag(iid))

    def _klik_kandidat(self, e):
        if self.kt.identify_region(e.x, e.y) == "cell" and self.kt.identify_column(e.x) == "#1":
            iid = self.kt.identify_row(e.y)
            if iid in self.items:
                self.items[iid]["centang"] = not self.items[iid]["centang"]
                self._refresh(iid)
                self.update_hitung()
                return "break"

    def _dobel_kandidat(self, e):
        iid = self.kt.identify_row(e.y)
        if iid not in self.items:
            return
        col = self.kt.identify_column(e.x)
        if col == "#4":
            self.ubah_tujuan(iid)
        elif col == "#7":
            self.buka_sumber(iid)

    def toggle_terpilih(self):
        for iid in self.kt.selection():
            if iid in self.items:
                self.items[iid]["centang"] = not self.items[iid]["centang"]
                self._refresh(iid)
        self.update_hitung()

    def set_centang_semua(self, nilai):
        for iid in self.items:
            self.items[iid]["centang"] = nilai
            self._refresh(iid)
        self.update_hitung()

    def centang_yakin(self):
        for iid, it in self.items.items():
            k = it["k"]
            it["centang"] = k.yakin and k.ada and not NAMA_TIDAK_VALID.search(it["tujuan"])
            self._refresh(iid)
        self.update_hitung()

    def bersihkan_tabel(self):
        self.items.clear()
        self.kt.delete(*self.kt.get_children())
        self.update_hitung()

    def ubah_tujuan(self, iid=None):
        sel = [iid] if iid else [i for i in self.kt.selection() if i in self.items]
        if not sel:
            messagebox.showinfo("Ubah nama", "Pilih baris di tabel dulu.")
            return
        awal = self.items[sel[0]]["tujuan"]
        baru = tema.tanya_teks(self, "Ubah nama folder tujuan", f"Nama folder tujuan untuk {len(sel)} baris",
                               "contoh: 2024 REKONTRAK  ·  2026 RETERMIN + RENOVASI  ·  1. LEGALITAS", awal)
        if baru is None:
            return
        baru = " ".join(baru.split())
        if not baru or NAMA_TIDAK_VALID.search(baru):
            messagebox.showerror("Nama tidak valid", 'Nama tidak boleh kosong atau berisi  < > : " / \\ | ? *')
            return
        for i in sel:
            self.items[i]["tujuan"] = baru
            self.items[i]["k"].cek_nama = False
            self._refresh(i)

    def buka_sumber(self, iid=None):
        sel = [iid] if iid else [i for i in self.kt.selection() if i in self.items]
        if not sel:
            messagebox.showinfo("Buka sumber", "Pilih baris di tabel dulu.")
            return
        self.buka(os.path.join(self.cfg["basis_g"], self.items[sel[0]]["k"].rel))

    def buka(self, path):
        try:
            os.startfile(path)        # hanya membuka (Explorer / PDF viewer), tidak mengubah
        except OSError as e:
            messagebox.showerror("Tidak bisa dibuka", str(e))

    def update_hitung(self):
        n = sum(1 for it in self.items.values() if it["centang"])
        t = len({it["kode"] for it in self.items.values() if it["centang"]})
        self.btn_copy.configure(text=f"Copy terpilih ({n} item, {t} toko)")
        self._cek_kosong()

    def _cek_kosong(self):
        """Tabel kandidat kosong -> tampilkan petunjuk di tengah tabel."""
        if self.kt.get_children():
            self.kosong_lbl.place_forget()
        else:
            self.kosong_lbl.place(relx=0.5, rely=0.5, anchor="center")

    def tentang(self):
        w = tk.Toplevel(self)
        w.title(f"Tentang {APLIKASI}")
        w.transient(self)
        w.resizable(False, False)
        tema.toplevel(w)
        luar, isi = tema.kartu(w, (40, 26))
        luar.pack(padx=14, pady=14)
        try:
            self._ikon_besar = tk.PhotoImage(file=os.path.join(ASET_DIR, "ikon.png")).subsample(3)
            tk.Label(isi, image=self._ikon_besar, bg=tema.PANEL).pack()
        except tk.TclError:
            pass
        ttk.Label(isi, text=APLIKASI, style="PanelNilai.TLabel", font=(self.font_ui, 15, "bold")).pack(pady=(10, 0))
        ttk.Label(isi, text=f"Versi {VERSI}   ·   Cabang Surabaya", style="PanelRedup.TLabel").pack()
        tk.Label(isi, text=PEMBUAT, bg=tema.PANEL, fg=tema.campur(tema.AKSEN, tema.PANEL, 0.85),
                 font=tema.huruf_ttd(24)).pack(pady=(12, 0))
        ttk.Label(isi, text=f"© {TAHUN} {PEMBUAT}. Hak cipta dilindungi.", style="PanelRedup.TLabel").pack()
        tk.Frame(isi, bg=tema.GARIS, height=1).pack(fill="x", pady=14)
        ttk.Label(isi, style="PanelRedup.TLabel", justify="center",
                  text="Mencari dokumen toko di Google Drive (G) dan meng-copy ke folder tujuan.\n"
                       "G hanya dibaca: tidak ada yang dipindah, diubah, atau dihapus di G.\n\n"
                       "F5  cari dokumen     ·     Ctrl+Enter  copy terpilih\n"
                       "Ctrl+F  cari toko     ·     Spasi  centang baris     ·     F1  kotak ini").pack()
        ttk.Label(isi, style="PanelRedup.TLabel", justify="center", wraplength=520,
                  text="Data di laptop ini:\n" + APP_DIR).pack(pady=(12, 0))
        ttk.Button(isi, text="Buka folder data", command=lambda: self.buka(APP_DIR)).pack(pady=(6, 0))
        ttk.Button(isi, text="Tutup", command=w.destroy, style="Utama.TButton").pack(pady=(18, 0))
        w.bind("<Escape>", lambda e: w.destroy())
        w.update_idletasks()
        x = self.winfo_rootx() + (self.winfo_width() - w.winfo_width()) // 2
        y = self.winfo_rooty() + (self.winfo_height() - w.winfo_height()) // 3
        w.geometry(f"+{max(x, 0)}+{max(y, 0)}")
        w.grab_set()

    # ================================================================ copy
    def copy_terpilih(self):
        if self.sibuk:
            return
        pilih = [(iid, it) for iid, it in self.items.items() if it["centang"]]
        if not pilih:
            messagebox.showinfo("Copy", "Belum ada yang dicentang.")
            return
        root = self.tujuan_var.get()
        mode = self.mode_var.get()
        copier = Copier(self.cfg["basis_g"], root, self.cfg.get("folder_dilarang", []), LOG_DIR, mode=mode)
        masalah = copier.masalah_tujuan()
        if masalah:
            messagebox.showerror("Folder tujuan ditolak", masalah)
            return
        tanpa_toko = [it["kode"] for _, it in pilih if it["store"] is None]
        if tanpa_toko:
            messagebox.showerror("Toko tidak ada", "Kode tidak ada di Excel: " + ", ".join(sorted(set(tanpa_toko))))
            return
        invalid = [it["tujuan"] for _, it in pilih if NAMA_TIDAK_VALID.search(it["tujuan"])]
        if invalid:
            messagebox.showerror("Nama tidak valid", "Ubah dulu nama folder tujuan:\n" + "\n".join(invalid[:10]))
            return
        ragu = [it for _, it in pilih if not it["k"].yakin or it["k"].cek_nama]
        toko = sorted({it["kode"] for _, it in pilih})
        pesan = f"Copy {len(pilih)} item dari {len(toko)} toko ke:\n{root}\n\nG hanya dibaca. File baru selalu dicopy.\n"
        if mode == "replace":
            pesan += ("MODE REPLACE: file nama sama yang BEDA (ukuran beda / versi G lebih baru) DIGANTI versi G.\n"
                      f"File lama tidak dihapus, dipindah ke:\n{copier.folder_cadangan}\n"
                      "File yang sama persis tetap dilewati.")
        else:
            pesan += "MODE SKIP: file yang sudah ada di tujuan TIDAK ditimpa (dilewati & dicatat)."
        if ragu:
            pesan += f"\n\nPERHATIAN: {len(ragu)} item RAGU / CEK NAMA ikut dicentang."
        if not messagebox.askyesno("Konfirmasi copy", pesan + "\n\nLanjut?"):
            return
        tugas = [(iid, TugasCopy(it["kode"], it["store"].nama_folder, it["k"].bagian, it["k"].rel, it["k"].kind,
                                 it["tujuan"])) for iid, it in pilih]
        self.batal.clear()

        def kerja():
            logs = []
            ingat = []
            tot = {"copied": 0, "replace": 0, "skip": 0, "error": 0}
            for n, (iid, t) in enumerate(tugas):
                if self.batal.is_set():
                    break
                self.q.put(("status", f"Copy {n + 1}/{len(tugas)}: {t.kode} -> {t.tujuan}"))
                self.q.put(("prog", (n, len(tugas))))
                lg = copier.copy_satu(t, self.batal)
                logs.append(lg)
                for k in tot:
                    tot[k] += getattr(lg, k)
                self.q.put(("hasil_copy", (iid, lg)))
                if lg.hasil in HASIL_DIINGAT:
                    ingat.append({"kode": t.kode, "toko": t.folder_toko, "bagian": t.bagian, "kind": t.kind,
                                  "sumber": t.rel, "tujuan": t.tujuan})
                self.q.put(("log", f"{lg.kode} | {lg.hasil:16} | {lg.copied} copy, {lg.replace} replace, "
                                   f"{lg.skip} lewati, "
                                   f"{lg.error} error | {t.tujuan} <- {t.rel}" +
                            (f" | {lg.catatan}" if lg.catatan else "")))
            paths = copier.tulis_log(logs)
            try:
                if catat_ingatan(INGATAN, ingat):
                    self.q.put(("log", f"  ingatan: {len(ingat)} baris dicatat -> pencarian berikutnya YAKIN (INGAT)"))
                    self.q.put(("ingatan_baru", None))
            except OSError as e:
                self.q.put(("log", f"  ingatan gagal dicatat: {e}"))
            ringkas = (f"SELESAI: {len(logs)} item, {tot['copied']} file baru dicopy, {tot['replace']} diganti, "
                       f"{tot['skip']} dilewati (sudah ada), {tot['error']} error."
                       + ("  (DIBATALKAN)" if self.batal.is_set() else ""))
            if tot["replace"]:
                ringkas += f"  File lama: {copier.folder_cadangan}"
            self.q.put(("log", ringkas))
            for p in paths:
                self.q.put(("log", "  log: " + p))
            self.q.put(("status", ringkas))
            gagal = tot["error"] or self.batal.is_set()
            self.q.put(("toast", ("Copy dibatalkan" if self.batal.is_set() else
                                  "Copy selesai, ada error" if tot["error"] else "Copy selesai",
                                  f"{len(logs)} item  ·  {tot['copied']} file baru  ·  {tot['replace']} diganti  ·  "
                                  f"{tot['skip']} dilewati  ·  {tot['error']} error",
                                  tema.CEK if gagal else tema.OK)))
        self._jalan(kerja)

    def _tandai_hasil(self, iid, lg):
        if iid in self.items:
            self.items[iid]["hasil"] = f"{lg.hasil} ({lg.copied + lg.replace}/{lg.jumlah_file})"
            if lg.hasil in ("copied", "replaced", "skip (sudah ada)"):
                self.items[iid]["centang"] = False
            self._refresh(iid)

    # ================================================================ tahap 6: sinkron
    def laporan_sinkron(self):
        if self.sibuk:
            return
        root = self.tujuan_var.get()
        if not messagebox.askyesno(
                "Laporan sinkron",
                "Pindai ulang G, lalu cek dokumen mana yang belum ada di:\n" + root +
                "\n\nHanya LAPORAN. Tidak ada file yang di-copy, diubah, atau dihapus.\n"
                "Bisa makan waktu beberapa menit. Lanjut?"):
            return

        def kerja():
            from core.sinkron import simpan_snapshot, sinkron, tulis_laporan
            self.q.put(("status", "Sinkron: pindai ulang G..."))
            g = GIndex(self.cfg["basis_g"]).scan()
            g.save(CACHE_G)
            self.g = g
            self.pem = self._muat_pengetahuan()
            finder = Finder(g, self.repo.stores, self.pem)
            self.finder = finder

            def prog(i, n):
                self.q.put(("status", f"Sinkron: cek dokumen {i}/{n} ..."))
                self.q.put(("prog", (i, n)))
            h = sinkron(finder, root, CACHE_SINKRON, progress=prog)
            tulis_laporan(h, LOG_DIR)
            simpan_snapshot(CACHE_SINKRON, h.files, h.waktu)
            self.q.put(("hasil_sinkron", h))
            r = h.ringkas()
            self.q.put(("status", f"Sinkron selesai: {sum(1 for b in h.baris if b.perlu_tindakan)} perlu dicek. "
                                  f"Laporan: {h.path_csv}"))
            self.q.put(("log", "SINKRON " + ", ".join(f"{k}: {v}" for k, v in r.items()) + f"  -> {h.path_csv}"))
        self._jalan(kerja)

    def _tampil_sinkron(self, h):
        w = tk.Toplevel(self)
        w.title(f"Laporan sinkron {h.waktu:%d-%m-%Y %H:%M}  (hanya laporan, tidak copy)")
        w.geometry("1300x680")
        tema.toplevel(w)
        r = h.ringkas()
        sejak = (f"File baru dihitung sejak sinkron {h.snapshot_lama.replace('T', ' ')}" if h.snapshot_lama
                 else "Sinkron pertama: kolom 'Baru di G' mulai terisi pada sinkron berikutnya")
        kp = ttk.Frame(w, padding=(12, 8, 12, 2))
        kp.pack(fill="x")
        ttk.Label(kp, text="Laporan sinkron", style="Judul.TLabel").pack(anchor="w")
        ttk.Label(kp, text=f"{h.file_g:,} file di G   ·   {sejak}   ·   hanya laporan, tidak ada yang di-copy"
                  .replace(",", "."), style="Sub.TLabel").pack(anchor="w", pady=(0, 6))
        angka = ttk.Frame(kp)
        angka.pack(fill="x")
        for k, v in r.items():
            if k == "KOSONG":
                continue
            kotak = ttk.Frame(angka, style="Panel.TFrame", padding=(10, 4))
            kotak.pack(side="left", padx=(0, 6))
            ttk.Label(kotak, text=f"{v:,}".replace(",", "."), style="PanelNilai.TLabel",
                      font=(self.font_ui, 13, "bold")).pack(anchor="w")
            ttk.Label(kotak, text=k, style="PanelRedup.TLabel").pack(anchor="w")
        bar = ttk.Frame(w, padding=(12, 8, 12, 0))
        bar.pack(fill="x")
        ttk.Label(bar, text="TAMPILKAN", style="Bagian.TLabel").pack(side="left", padx=(0, 8))
        pilihan = ["Perlu dicek", "Baru di G", "Semua", "BELUM DI D", "SEBAGIAN DI D", "ADA VERSI BEDA",
                   "FOLDER TOKO BELUM ADA", "TANPA TOKO", "SUDAH DI D", "LUAR CABANG"]
        fv = tk.StringVar(value=pilihan[0])
        cb = ttk.Combobox(bar, textvariable=fv, values=pilihan, state="readonly", width=24)
        cb.pack(side="left", padx=4)
        ttk.Label(bar, text="CARI", style="Bagian.TLabel").pack(side="left", padx=(18, 8))
        qv = tk.StringVar()
        ttk.Entry(bar, textvariable=qv, width=28).pack(side="left")
        n_lbl = ttk.Label(bar, text="", style="Redup.TLabel")
        n_lbl.pack(side="right")

        cols = ("status", "baru", "kode", "toko", "bagian", "file", "belum", "beda", "yakin", "usulan", "sumber",
                "catatan")
        fr = ttk.Frame(w, padding=(12, 6, 12, 0))
        fr.pack(fill="both", expand=True)
        t = ttk.Treeview(fr, columns=cols, show="headings", selectmode="extended")
        for c, judul, lebar in (("status", "STATUS", 224), ("baru", "BARU DI G", 92), ("kode", "KODE", 76),
                                ("toko", "TOKO", 200), ("bagian", "BAGIAN", 100), ("file", "FILE", 50),
                                ("belum", "BELUM DI D", 96), ("beda", "VERSI BEDA", 96), ("yakin", "YAKIN?", 100),
                                ("usulan", "USULAN FOLDER", 180), ("sumber", "SUMBER DI G", 450),
                                ("catatan", "CATATAN", 300)):
            tengah_ = c in ("baru", "file", "belum", "beda")
            t.heading(c, text=judul, anchor="center" if tengah_ else "w")
            t.column(c, width=lebar, stretch=False, anchor="center" if tengah_ else "w")
        t.tag_configure("baru", background=tema.BARU_BG, foreground=tema.OK)
        t.tag_configure("belum", background=tema.RAGU_BG, foreground="#e8cf94")
        t.tag_configure("tanpa", background=tema.CEK_BG, foreground="#e9a493")
        ys = ttk.Scrollbar(fr, orient="vertical", command=t.yview)
        xs = ttk.Scrollbar(fr, orient="horizontal", command=t.xview)
        t.configure(yscrollcommand=ys.set, xscrollcommand=xs.set)
        t.grid(row=0, column=0, sticky="nsew")
        ys.grid(row=0, column=1, sticky="ns")
        xs.grid(row=1, column=0, sticky="ew")
        fr.rowconfigure(0, weight=1)
        fr.columnconfigure(0, weight=1)
        data = {}

        def isi(*_):
            t.delete(*t.get_children())
            data.clear()
            f, q = fv.get(), qv.get().strip().lower()
            for i, b in enumerate(h.baris):
                if b.status == "KOSONG":
                    continue
                if f == "Perlu dicek" and not b.perlu_tindakan:
                    continue
                if f == "Baru di G" and not b.baru_di_g:
                    continue
                if f not in ("Perlu dicek", "Baru di G", "Semua") and b.status != f:
                    continue
                if q and q not in f"{b.kode} {b.toko} {b.rel}".lower():
                    continue
                tag = ("baru",) if b.baru_di_g else ("tanpa",) if b.status == "TANPA TOKO" else \
                    ("belum",) if b.status in ("BELUM DI D", "SEBAGIAN DI D", "ADA VERSI BEDA") else ()
                iid = str(i)
                data[iid] = b
                t.insert("", "end", iid=iid, tags=tag,
                         values=(b.status, b.baru_di_g or "", b.kode, b.toko, b.bagian, b.jumlah_file, b.belum_di_d,
                                 b.versi_beda or "", b.yakin, b.usulan_tujuan, b.rel, " | ".join(b.catatan)))
            n_lbl.configure(text=f"{len(data)} baris")

        def terpilih():
            return [data[i] for i in t.selection() if i in data]

        def cari_toko():
            kode = sorted({b.kode for b in terpilih() if b.kode})
            if not kode:
                messagebox.showinfo("Cari dokumen", "Pilih baris yang ada kode tokonya.", parent=w)
                return
            self.qv.set("")
            ada = [k for k in kode if self.tree.exists(k)]
            self.tree.selection_set(ada)
            if ada:
                self.tree.see(ada[0])
            self.lift()
            self.cari_dokumen()

        def buka_sumber():
            b = terpilih()
            if b:
                self.buka(os.path.join(self.cfg["basis_g"], b[0].rel))

        tb = ttk.Frame(w, padding=(12, 8, 12, 10))
        tb.pack(fill="x")
        ttk.Button(tb, text="Cari dokumen toko ini", command=cari_toko, style="Utama.TButton").pack(side="left")
        ttk.Button(tb, text="Buka sumber di G", command=buka_sumber).pack(side="left", padx=8)
        ttk.Button(tb, text="Buka laporan CSV", command=lambda: self.buka(h.path_csv)).pack(side="left")
        ttk.Label(tb, text="hijau = baru di G   ·   kuning = folder toko ada tapi belum lengkap   ·   merah = tanpa toko",
                  style="Samar.TLabel").pack(side="right")
        t.bind("<Double-1>", lambda e: cari_toko())

        def teks_sel(iid, col):
            b = data.get(iid)
            if not b:
                return None
            if col == "sumber":
                return ("SUMBER DI G", tema.pohon_path(b.rel) + f"\n\n{b.jumlah_file} file")
            if col == "catatan":
                return ("CATATAN", "\n".join("• " + c for c in b.catatan)) if b.catatan else None
            return self._teks_panjang(t, iid, col, 20)
        tema.TooltipSel(t, teks_sel)
        cb.bind("<<ComboboxSelected>>", isi)
        qv.trace_add("write", isi)
        isi()
        self._jendela_sinkron = w

    def tulis_log_layar(self, teks):
        tag = ()
        if teks.startswith(("SELESAI", "SINKRON")):
            tag = ("ringkas",)
        elif "| error" in teks or "| batal" in teks:
            tag = ("err",)
        elif "| copied" in teks or "| replaced" in teks:
            tag = ("ok",)
        self.log_txt.insert("end", teks + "\n", tag)
        self.log_txt.see("end")

    def set_status(self, text, error=False):
        self.status.set(text)
        self.status_lbl.configure(style="StatusErr.TLabel" if error else "Status.TLabel")
        self.titik.configure(style="TitikErr.TLabel" if error else
                             "TitikOk.TLabel" if text.startswith(("Selesai", "SELESAI", "G siap")) else "Titik.TLabel")


def uji_tanpa_layar(kode: str):
    """CariDokumenToko.exe --uji <kode>: cari + baca PDF tanpa jendela, hasil ke uji_exe.txt di samping exe.
    Untuk memastikan exe lengkap (pdfplumber, openpyxl, dll). BACA SAJA, tidak copy apa pun."""
    from core.periode import PenentuPeriode
    t0 = time.time()
    cfg = load_config()
    out = [f"{APLIKASI} v{VERSI}  ·  uji {kode}  ·  APP_DIR={APP_DIR}"]
    try:
        repo = StoreRepository(cfg["excel_path"], cfg.get("excel_sheet"))
        repo.refresh(force=True)
        g = GIndex.load_or_scan(cfg["basis_g"], CACHE_G, max_umur_jam=12)
        out.append(f"excel {len(repo.stores)} toko  ·  G {len(g.nodes)} folder  ·  {time.time() - t0:.1f} dtk")
        f = Finder(g, repo.stores, muat_pengetahuan(path_data(cfg.get("pemetaan_csv")), INGATAN, cfg["basis_g"]))
        h = f.cari(kode)
        f.lengkapi_periode(h, PenentuPeriode(g, CACHE_PDF))
        for k in h.kandidat:
            out.append(f"{'X' if k.centang else ' '} {k.bagian:9} {k.tujuan:32} | {k.rel}")
        out.append(f"SELESAI {len(h.kandidat)} kandidat dalam {time.time() - t0:.1f} dtk")
    except Exception:
        out.append("GAGAL\n" + traceback.format_exc())
    with open(os.path.join(APP_DIR, "uji_exe.txt"), "w", encoding="utf-8") as fh:
        fh.write("\n".join(out) + "\n")


def main():
    if len(sys.argv) >= 3 and sys.argv[1] == "--uji":
        uji_tanpa_layar(sys.argv[2])
        return
    try:
        App().mainloop()
    except Exception:
        with open(os.path.join(APP_DIR, "error.log"), "a", encoding="utf-8") as f:
            f.write(traceback.format_exc() + "\n")
        raise


if __name__ == "__main__":
    main()

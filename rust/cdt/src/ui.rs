//! Tampilan egui (ganti app.py + tema.py, ADR-001). Logika ada di modul core; di sini hanya tampilan,
//! thread latar, dan dialog. G hanya dibaca; copy hanya lewat `copier`.

use crate::config::{self, APLIKASI, Config, PEMBUAT, TAHUN, VERSI};
use crate::copier::{Copier, TugasCopy};
use crate::excel_reader::{Store, StoreRepository};
use crate::finder::{Finder, HasilCari, Kandidat, LEPAS_RE, NAMA_TIDAK_VALID};
use crate::g_index::GIndex;
use crate::pemetaan::{HASIL_DIINGAT, catat, muat_pengetahuan};
use crate::periode::PenentuPeriode;
use crate::sinkron::{self, BarisSinkron, HasilSinkron};
use crate::{cache_g, cache_pdf, cache_sinkron, ingatan_path, log_dir};
use eframe::egui::{self, Color32, FontFamily, FontId, Key, RichText, Sense};
use egui_extras::{Column, TableBuilder};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// ---------------------------------------------------------------- palet "Arsip Malam" (tema.py)
const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
const BG: Color32 = rgb(0x161412);
const PANEL: Color32 = rgb(0x1e1b18);
const NAIK: Color32 = rgb(0x272320);
const GARIS: Color32 = rgb(0x36302a);
const TEKS: Color32 = rgb(0xebe3d4);
const REDUP: Color32 = rgb(0x9b917f);
const SAMAR: Color32 = rgb(0x6c6458);
const AKSEN: Color32 = rgb(0xc9a24a);
const AKSEN_TERANG: Color32 = rgb(0xdcb862);
const AKSEN_GELAP: Color32 = rgb(0x3a3020);
const DI_AKSEN: Color32 = rgb(0x1a1610);
const OK: Color32 = rgb(0x93b46f);
const RAGU: Color32 = rgb(0xe0b04a);
const RAGU_BG: Color32 = rgb(0x2a2416);
const CEK: Color32 = rgb(0xd56a52);
const CEK_TEKS: Color32 = rgb(0xe9a493);
const CEK_BG: Color32 = rgb(0x311d18);
const BARU_BG: Color32 = rgb(0x1d2719);
const INFO: Color32 = rgb(0x7fa9b0);
const KEPALA: Color32 = rgb(0x1b1815);
const BINGKAI: Color32 = rgb(0x3a3226);

fn campur(w: Color32, latar: Color32, kuat: f32) -> Color32 {
    let c = |a: u8, b: u8| (b as f32 + (a as f32 - b as f32) * kuat).round() as u8;
    Color32::from_rgb(
        c(w.r(), latar.r()),
        c(w.g(), latar.g()),
        c(w.b(), latar.b()),
    )
}

const CENTANG: &str = "☑";
const KOSONG: &str = "☐";
const POLL: Duration = Duration::from_secs(3);
const DEFAULT_TUJUAN: &str = r"D:\SD\DATA TOKO SURABAYA";

fn pohon_path(rel: &str) -> String {
    rel.split('\\')
        .filter(|b| !b.is_empty())
        .enumerate()
        .map(|(i, b)| {
            if i == 0 {
                b.to_string()
            } else {
                format!("{}└ {b}", "   ".repeat(i - 1))
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn buka(path: &str) {
    // hanya membuka (Explorer / aplikasi bawaan), tidak mengubah apa pun
    if let Err(e) = std::process::Command::new("explorer").arg(path).spawn() {
        pesan_error("Tidak bisa dibuka", &e.to_string());
    }
}

fn pesan_info(judul: &str, isi: &str) {
    rfd::MessageDialog::new()
        .set_title(judul)
        .set_description(isi)
        .set_level(rfd::MessageLevel::Info)
        .show();
}
fn pesan_error(judul: &str, isi: &str) {
    rfd::MessageDialog::new()
        .set_title(judul)
        .set_description(isi)
        .set_level(rfd::MessageLevel::Error)
        .show();
}
fn tanya(judul: &str, isi: &str) -> bool {
    matches!(
        rfd::MessageDialog::new()
            .set_title(judul)
            .set_description(isi)
            .set_level(rfd::MessageLevel::Warning)
            .set_buttons(rfd::MessageButtons::YesNo)
            .show(),
        rfd::MessageDialogResult::Yes
    )
}

fn ribuan(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    out
}

fn label_bagian(t: &str) -> RichText {
    RichText::new(t).color(AKSEN).size(12.0).strong()
}

fn tombol_utama(t: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(RichText::new(t.into()).color(DI_AKSEN).strong()).fill(AKSEN)
}

// ---------------------------------------------------------------- pesan dari thread latar
enum Pesan {
    Status(String),
    Log(String),
    Prog(usize, usize),
    Toast(String, String, bool),
    PilG,
    Error(String),
    GSiap(usize, String),
    HasilCari(String, Box<HasilCari>, Vec<String>),
    HasilCopy(u64, String),
    HasilSinkron(Box<HasilSinkron>),
    Selesai,
}

struct Item {
    id: u64,
    kode: String,
    store: Option<Store>,
    k: Kandidat,
    centang: bool,
    tujuan: String,
    hasil: String,
    /// Isi folder sumber untuk tooltip, disiapkan saat hasil cari masuk.
    isi: String,
}

struct Toast {
    judul: String,
    isi: String,
    gagal: bool,
    mulai: Instant,
}

struct EditTujuan {
    ids: Vec<u64>,
    teks: String,
    fokus: bool,
}

struct JendelaSinkron {
    h: HasilSinkron,
    filter: String,
    cari: String,
    pilih: HashSet<usize>,
}

enum Aksi {
    CariDokumen,
    CopyTerpilih,
    Sinkron,
    ScanUlangG,
    GantiExcel,
    MuatUlang,
    PilihTujuan,
    DefaultTujuan,
    Buka(String),
    CentangYakin,
    KosongkanCentang,
    UbahTujuan(Option<u64>),
    BukaSumber(Option<u64>),
    Bersihkan,
    Tentang,
    Peringatan,
    BukaIngatan,
    ToggleCentang(u64),
    ToggleTerpilih,
    CariToko,
    PilihKandidat(u64, bool),
    PilihToko(String, bool, bool),
    SinkronCariToko(Vec<String>),
}

pub struct App {
    cfg: Config,
    repo: StoreRepository,
    finder: Arc<Mutex<Option<Finder>>>,
    stores_kotor: bool,
    g_info: Option<(usize, String)>,
    items: Vec<Item>,
    urutan: Vec<String>,
    judul_toko: std::collections::HashMap<String, (String, String)>,
    pilih_kandidat: HashSet<u64>,
    id_berikut: u64,
    tx: Sender<Pesan>,
    rx: Receiver<Pesan>,
    sibuk: bool,
    batal: Arc<AtomicBool>,
    status: String,
    status_err: bool,
    log: Vec<String>,
    prog: (usize, usize),
    t_mulai: Option<Instant>,
    toasts: Vec<Toast>,
    q: String,
    pilih_toko: Vec<String>,
    jangkar_toko: Option<String>,
    baca_pdf: bool,
    mode: String,
    terakhir_poll: Instant,
    edit: Option<EditTujuan>,
    tentang: bool,
    peringatan: bool,
    sinkron_w: Option<JendelaSinkron>,
    fokus_cari: bool,
    ikon: Option<egui::TextureHandle>,
}

fn atur_tampilan(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let dir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let mut tambah = |nama: &str, file: &str, keluarga: FontFamily, depan: bool| {
        if let Ok(b) = std::fs::read(format!("{dir}\\Fonts\\{file}")) {
            fonts
                .font_data
                .insert(nama.into(), Arc::new(egui::FontData::from_owned(b)));
            let v = fonts.families.entry(keluarga).or_default();
            if depan {
                v.insert(0, nama.into());
            } else {
                v.push(nama.into());
            }
        }
    };
    tambah(
        "bahnschrift",
        "bahnschrift.ttf",
        FontFamily::Proportional,
        true,
    );
    tambah("consolas", "consola.ttf", FontFamily::Monospace, true);
    tambah("simbol", "seguisym.ttf", FontFamily::Proportional, false);
    tambah("simbol2", "seguisym.ttf", FontFamily::Monospace, false);
    tambah("ttd", "Inkfree.ttf", FontFamily::Name("ttd".into()), true);
    let cadangan: Vec<String> = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    fonts
        .families
        .entry(FontFamily::Name("ttd".into()))
        .or_default()
        .extend(cadangan);
    ctx.set_fonts(fonts);

    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.extreme_bg_color = NAIK;
    v.faint_bg_color = PANEL;
    v.override_text_color = Some(TEKS);
    v.selection.bg_fill = AKSEN_GELAP;
    v.selection.stroke = egui::Stroke::new(1.0, AKSEN_TERANG);
    v.hyperlink_color = AKSEN;
    v.window_stroke = egui::Stroke::new(1.0, GARIS);
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, GARIS);
    v.widgets.inactive.weak_bg_fill = NAIK;
    v.widgets.inactive.bg_fill = NAIK;
    v.widgets.hovered.weak_bg_fill = campur(AKSEN, NAIK, 0.18);
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, AKSEN);
    v.widgets.active.weak_bg_fill = AKSEN_GELAP;
    ctx.set_visuals(v);
    ctx.all_styles_mut(|s| {
        s.interaction.tooltip_delay = 0.15;
        s.interaction.show_tooltips_only_when_still = false;
        s.spacing.item_spacing = egui::vec2(8.0, 5.0);
        s.spacing.button_padding = egui::vec2(10.0, 4.0);
        s.text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(14.0));
        s.text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(14.0));
        s.text_styles
            .insert(egui::TextStyle::Small, FontId::proportional(12.0));
        s.text_styles
            .insert(egui::TextStyle::Monospace, FontId::monospace(13.0));
    });
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        atur_tampilan(&cc.egui_ctx);
        let (mut cfg, err) = match config::load_config() {
            Ok(c) => (c, None),
            Err(e) => (Config(config::default_config()), Some(e)),
        };
        if cfg.s("tujuan_copy").is_empty() {
            let d = if cfg.s("tujuan_d").is_empty() {
                DEFAULT_TUJUAN.to_string()
            } else {
                cfg.s("tujuan_d")
            };
            cfg.set("tujuan_copy", &d);
        }
        let ikon = eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/ikon_32.png"))
            .ok()
            .map(|d| {
                let img = egui::ColorImage::from_rgba_unmultiplied(
                    [d.width as usize, d.height as usize],
                    &d.rgba,
                );
                cc.egui_ctx.load_texture("ikon", img, Default::default())
            });
        let (tx, rx) = channel();
        let repo = StoreRepository::new(&cfg.s("excel_path"), Some(&cfg.s("excel_sheet")));
        let mut app = App {
            cfg,
            repo,
            finder: Arc::new(Mutex::new(None)),
            stores_kotor: false,
            g_info: None,
            items: Vec::new(),
            urutan: Vec::new(),
            judul_toko: Default::default(),
            pilih_kandidat: HashSet::new(),
            id_berikut: 1,
            tx,
            rx,
            sibuk: false,
            batal: Arc::new(AtomicBool::new(false)),
            status: "Memuat...".into(),
            status_err: false,
            log: Vec::new(),
            prog: (0, 0),
            t_mulai: None,
            toasts: Vec::new(),
            q: String::new(),
            pilih_toko: Vec::new(),
            jangkar_toko: None,
            baca_pdf: true,
            mode: "skip".into(),
            terakhir_poll: Instant::now(),
            edit: None,
            tentang: false,
            peringatan: false,
            sinkron_w: None,
            fokus_cari: true,
            ikon,
        };
        app.reload(true);
        if let Some(e) = err {
            app.set_status(
                &format!("config.json tidak terbaca, pakai bawaan: {e}"),
                true,
            );
        }
        app.muat_g(&cc.egui_ctx, false);
        app
    }

    fn set_status(&mut self, t: &str, err: bool) {
        self.status = t.to_string();
        self.status_err = err;
    }

    // ============================================================ thread
    fn jalan(
        &mut self,
        ctx: &egui::Context,
        kerja: impl FnOnce(&Sender<Pesan>) -> Result<(), String> + Send + 'static,
    ) {
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.sibuk = true;
        self.t_mulai = None;
        self.prog = (0, 0);
        std::thread::spawn(move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| kerja(&tx)));
            let err = match r {
                Ok(Ok(())) => None,
                Ok(Err(e)) => Some(e),
                Err(p) => Some(
                    p.downcast_ref::<String>()
                        .cloned()
                        .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
                        .unwrap_or_else(|| "panic".into()),
                ),
            };
            if let Some(e) = err {
                let p = format!("{}\\error.log", config::app_dir());
                let _ = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(p)
                    .and_then(|mut f| {
                        use std::io::Write;
                        writeln!(
                            f,
                            "{} {e}",
                            chrono::Local::now().format("%Y-%m-%d %H:%M:%S")
                        )
                    });
                let _ = tx.send(Pesan::Error(e));
            }
            let _ = tx.send(Pesan::Selesai);
            ctx.request_repaint();
        });
    }

    fn terima(&mut self) {
        while let Ok(p) = self.rx.try_recv() {
            match p {
                Pesan::Status(s) => self.set_status(&s, false),
                Pesan::Log(s) => self.log.push(s),
                Pesan::Prog(i, n) => {
                    if i == 0 || self.t_mulai.is_none() {
                        self.t_mulai = Some(Instant::now());
                    }
                    self.prog = (i, n);
                }
                Pesan::Toast(j, i, g) => self.toasts.push(Toast {
                    judul: j,
                    isi: i,
                    gagal: g,
                    mulai: Instant::now(),
                }),
                Pesan::PilG => self.g_info = None,
                Pesan::Error(e) => {
                    self.set_status(&format!("Gagal: {e}"), true);
                    pesan_error("Gagal", &e);
                }
                Pesan::GSiap(n, waktu) => {
                    self.g_info = Some((n, waktu.clone()));
                    self.set_status(&format!("G siap: {n} folder (dibaca {waktu}). Pilih toko lalu klik 'Cari dokumen'."), false);
                }
                Pesan::HasilCari(kode, h, isi) => self.tampil_hasil(&kode, *h, isi),
                Pesan::HasilCopy(id, hasil) => {
                    if let Some(it) = self.items.iter_mut().find(|x| x.id == id) {
                        if ["copied", "replaced", "skip (sudah ada)"]
                            .iter()
                            .any(|h| hasil.starts_with(h))
                        {
                            it.centang = false;
                        }
                        it.hasil = hasil;
                    }
                }
                Pesan::HasilSinkron(h) => {
                    self.sinkron_w = Some(JendelaSinkron {
                        h: *h,
                        filter: "Perlu dicek".into(),
                        cari: String::new(),
                        pilih: HashSet::new(),
                    })
                }
                Pesan::Selesai => {
                    self.sibuk = false;
                    self.prog = (0, 0);
                    self.t_mulai = None;
                }
            }
        }
    }

    // ============================================================ Excel
    fn reload(&mut self, force: bool) {
        match self.repo.refresh(force) {
            Err(e) => self.set_status(&format!("Gagal baca Excel: {e}"), true),
            Ok(changed) => {
                if changed || force {
                    self.stores_kotor = true;
                    self.kirim_stores();
                    let n = self.repo.stores().len();
                    let t = chrono::Local::now().format("%H:%M:%S");
                    self.set_status(&format!("{n} toko terbaca dari Excel ({t})."), false);
                    let ada: HashSet<String> =
                        self.repo.stores().iter().map(|s| s.kode.clone()).collect();
                    self.pilih_toko.retain(|k| ada.contains(k));
                }
            }
        }
    }

    /// Daftar toko baru ke finder (dicoba lagi bila finder sedang dipakai thread latar).
    fn kirim_stores(&mut self) {
        if !self.stores_kotor {
            return;
        }
        if let Ok(mut g) = self.finder.try_lock()
            && let Some(f) = g.as_mut()
        {
            f.set_stores(self.repo.stores());
            self.stores_kotor = false;
        }
    }

    fn poll(&mut self) {
        if self.terakhir_poll.elapsed() >= POLL {
            self.terakhir_poll = Instant::now();
            if self.repo.changed() {
                self.reload(true);
            }
        }
        if !self.sibuk {
            self.kirim_stores();
        }
    }

    fn hasil_cari_toko(&self) -> Vec<Store> {
        self.repo.search(&self.q).into_iter().cloned().collect()
    }

    fn pick_excel(&mut self) {
        let mut d = rfd::FileDialog::new()
            .set_title("Pilih List Data Toko")
            .add_filter("Excel", &["xlsx", "xlsm"]);
        if let Some(p) = std::path::Path::new(&self.cfg.s("excel_path")).parent() {
            d = d.set_directory(p);
        }
        let Some(p) = d.pick_file() else { return };
        let p = p.to_string_lossy().into_owned();
        self.cfg.set("excel_path", &p);
        let _ = config::save_config(&self.cfg);
        self.repo = StoreRepository::new(&p, Some(&self.cfg.s("excel_sheet")));
        self.reload(true);
    }

    fn pilih_tujuan(&mut self) {
        let mut d = rfd::FileDialog::new().set_title("Pilih folder tujuan copy");
        if std::path::Path::new(&self.cfg.s("tujuan_copy")).is_dir() {
            d = d.set_directory(self.cfg.s("tujuan_copy"));
        }
        if let Some(p) = d.pick_folder() {
            self.set_tujuan(&p.to_string_lossy());
        }
    }

    fn copier(&self, root: &str, mode: &str) -> Result<Copier, String> {
        Copier::new(
            &self.cfg.s("basis_g"),
            root,
            &self.cfg.daftar("folder_dilarang"),
            &log_dir(),
            mode,
        )
    }

    fn set_tujuan(&mut self, p: &str) {
        let masalah = match self.copier(p, "skip") {
            Ok(c) => c.masalah_tujuan(),
            Err(e) => Some(e),
        };
        if let Some(m) = masalah {
            pesan_error("Folder tujuan ditolak", &m);
            return;
        }
        self.cfg.set("tujuan_copy", p);
        let _ = config::save_config(&self.cfg);
        self.set_status(&format!("Tujuan copy: {p}"), false);
    }

    // ============================================================ G + cari
    fn muat_g(&mut self, ctx: &egui::Context, paksa: bool) {
        if self.sibuk {
            return;
        }
        let base = self.cfg.s("basis_g");
        let csv = config::path_data(&self.cfg.s("pemetaan_csv"));
        let stores: Vec<Store> = self.repo.stores().to_vec();
        let shared = self.finder.clone();
        self.jalan(ctx, move |tx| {
            let _ = tx.send(Pesan::Status(format!(
                "Membaca daftar folder G...{}",
                if paksa { " (scan ulang)" } else { "" }
            )));
            let _ = tx.send(Pesan::PilG);
            let g = if paksa {
                let g = GIndex::new(&base).scan()?;
                let _ = g.save(&cache_g());
                g
            } else {
                GIndex::load_or_scan(&base, Some(&cache_g()), 12.0)?
            };
            let pem = muat_pengetahuan(&csv, &ingatan_path(), &base)?;
            let n = g.nodes.len();
            let waktu = g
                .scanned_at
                .map(|t| t.format("%d-%m-%Y %H:%M").to_string())
                .unwrap_or_default();
            let mut f = Finder::new(g, &stores, pem);
            f.units();
            if let Ok(mut s) = shared.lock() {
                *s = Some(f);
            }
            let _ = tx.send(Pesan::GSiap(n, waktu));
            Ok(())
        });
        self.stores_kotor = true;
    }

    fn cari_dokumen(&mut self, ctx: &egui::Context) {
        if self.sibuk {
            return;
        }
        if self.g_info.is_none() {
            pesan_info("Tunggu", "Daftar folder G belum siap. Tunggu sebentar.");
            return;
        }
        let kode = self.pilih_toko.clone();
        if kode.is_empty() {
            pesan_info(
                "Pilih toko",
                "Pilih toko dulu di daftar (Ctrl/Shift + klik untuk banyak toko).",
            );
            return;
        }
        self.kirim_stores();
        let baca_pdf = self.baca_pdf;
        let shared = self.finder.clone();
        self.jalan(ctx, move |tx| {
            let mut g = shared.lock().map_err(|_| "finder terkunci".to_string())?;
            let f = g.as_mut().ok_or("Daftar folder G belum siap.")?;
            let mut penentu = if baca_pdf {
                Some(PenentuPeriode::new(
                    Some(&cache_pdf()),
                    crate::pdf::pembaca(),
                ))
            } else {
                None
            };
            for (i, k) in kode.iter().enumerate() {
                let _ = tx.send(Pesan::Status(format!(
                    "Mencari toko {k} ({}/{})...",
                    i + 1,
                    kode.len()
                )));
                let mut h = f.cari(k, true);
                if let Some(p) = penentu.as_mut() {
                    let mut prog = |j: usize, n: usize, rel: &str| {
                        let c: Vec<char> = rel.chars().collect();
                        let ekor: String = c[c.len().saturating_sub(50)..].iter().collect();
                        let _ = tx.send(Pesan::Status(format!(
                            "Toko {k}: baca isi file {}/{n} ...{ekor}",
                            j + 1
                        )));
                        let _ = tx.send(Pesan::Prog(j, n));
                    };
                    f.lengkapi_periode(&mut h, p, &mut prog);
                }
                let isi: Vec<String> = h.kandidat.iter().map(|x| isi_sumber(f, x)).collect();
                let _ = tx.send(Pesan::HasilCari(k.clone(), Box::new(h), isi));
            }
            let _ = tx.send(Pesan::Status(format!(
                "Selesai cari {} toko. Periksa centang & nama, lalu 'Copy terpilih'.",
                kode.len()
            )));
            Ok(())
        });
    }

    fn tampil_hasil(&mut self, kode: &str, h: HasilCari, isi: Vec<String>) {
        self.items.retain(|it| it.kode != kode);
        self.urutan.retain(|k| k != kode);
        self.urutan.push(kode.to_string());
        let mut ket = format!(
            "{} kandidat   ·   folder: {}",
            h.kandidat.len(),
            h.store
                .as_ref()
                .map(|s| s.nama_folder())
                .unwrap_or_else(|| "-".into())
        );
        if !h.info.is_empty() {
            let i: String = h.info.join(" | ").chars().take(200).collect();
            ket.push_str(&format!("   ·   {i}"));
        }
        let nama = match &h.store {
            Some(s) => s.nama_baru.to_uppercase(),
            None => "(tidak ada di Excel)".into(),
        };
        self.judul_toko.insert(kode.to_string(), (nama, ket));
        let mut isi = isi.into_iter();
        for k in h.kandidat {
            let id = self.id_berikut;
            self.id_berikut += 1;
            self.items.push(Item {
                id,
                kode: kode.to_string(),
                store: h.store.clone(),
                centang: k.centang,
                tujuan: k.tujuan.clone(),
                k,
                hasil: String::new(),
                isi: isi.next().unwrap_or_default(),
            });
        }
    }

    fn status_teks(k: &Kandidat) -> String {
        if k.template {
            "TEMPLATE".into()
        } else if k.cek_nama {
            "CEK NAMA".into()
        } else if k.dari_csv && k.asal_csv == "INGATAN" {
            "YAKIN (INGAT)".into()
        } else if k.dari_csv {
            if k.yakin { "YAKIN (CSV)" } else { "CSV" }.into()
        } else if k.yakin {
            format!("YAKIN {:.2}", k.skor)
        } else {
            format!("RAGU {:.2}", k.skor)
        }
    }

    /// (latar, teks) baris kandidat.
    fn warna_item(it: &Item) -> (Option<Color32>, Color32) {
        let k = &it.k;
        let (mut bg, mut fg) = (None, TEKS);
        if k.cek_nama || k.template || NAMA_TIDAK_VALID.is_match(&it.tujuan) || !k.ada {
            bg = Some(CEK_BG);
            fg = CEK_TEKS;
        } else if !k.yakin {
            bg = Some(RAGU_BG);
            fg = RAGU;
        }
        if it.hasil.starts_with("copied") || it.hasil.starts_with("replaced") {
            fg = OK;
        } else if it.hasil.starts_with("error") || it.hasil.starts_with("batal") {
            fg = CEK;
        }
        (bg, fg)
    }

    fn centang_yakin(&mut self) {
        for it in &mut self.items {
            it.centang = it.k.yakin
                && it.k.ada
                && !it.k.cek_nama
                && !it.k.template
                && !NAMA_TIDAK_VALID.is_match(&it.tujuan);
        }
    }

    fn ubah_tujuan(&mut self, id: Option<u64>) {
        let ids: Vec<u64> = match id {
            Some(i) => vec![i],
            None => self
                .items
                .iter()
                .filter(|x| self.pilih_kandidat.contains(&x.id))
                .map(|x| x.id)
                .collect(),
        };
        if ids.is_empty() {
            pesan_info("Ubah nama", "Pilih baris di tabel dulu.");
            return;
        }
        let awal = self
            .items
            .iter()
            .find(|x| x.id == ids[0])
            .map(|x| x.tujuan.clone())
            .unwrap_or_default();
        self.edit = Some(EditTujuan {
            ids,
            teks: awal,
            fokus: true,
        });
    }

    fn simpan_edit(&mut self) -> bool {
        let Some(e) = &self.edit else { return true };
        let baru = crate::pyutil::rapikan_spasi(&e.teks);
        if baru.is_empty() || NAMA_TIDAK_VALID.is_match(&baru) {
            pesan_error(
                "Nama tidak valid",
                "Nama tidak boleh kosong atau berisi  < > : \" / \\ | ? *",
            );
            return false;
        }
        let ids = e.ids.clone();
        for it in self.items.iter_mut().filter(|x| ids.contains(&x.id)) {
            it.tujuan = baru.clone();
            it.k.cek_nama = false;
        }
        true
    }

    fn buka_sumber(&self, id: Option<u64>) {
        let id = id.or_else(|| {
            self.items
                .iter()
                .find(|x| self.pilih_kandidat.contains(&x.id))
                .map(|x| x.id)
        });
        let Some(it) = id.and_then(|i| self.items.iter().find(|x| x.id == i)) else {
            pesan_info("Buka sumber", "Pilih baris di tabel dulu.");
            return;
        };
        buka(&crate::pyutil::join(&self.cfg.s("basis_g"), &it.k.rel));
    }

    // ============================================================ copy
    fn copy_terpilih(&mut self, ctx: &egui::Context) {
        if self.sibuk {
            return;
        }
        let pilih: Vec<&Item> = self.items.iter().filter(|x| x.centang).collect();
        if pilih.is_empty() {
            pesan_info("Copy", "Belum ada yang dicentang.");
            return;
        }
        let root = self.cfg.s("tujuan_copy");
        let copier = match self.copier(&root, &self.mode) {
            Ok(c) => c,
            Err(e) => {
                pesan_error("Folder tujuan ditolak", &e);
                return;
            }
        };
        if let Some(m) = copier.masalah_tujuan() {
            pesan_error("Folder tujuan ditolak", &m);
            return;
        }
        let mut tanpa: Vec<String> = pilih
            .iter()
            .filter(|x| x.store.is_none())
            .map(|x| x.kode.clone())
            .collect();
        if !tanpa.is_empty() {
            tanpa.sort();
            tanpa.dedup();
            pesan_error(
                "Toko tidak ada",
                &format!("Kode tidak ada di Excel: {}", tanpa.join(", ")),
            );
            return;
        }
        let invalid: Vec<String> = pilih
            .iter()
            .filter(|x| NAMA_TIDAK_VALID.is_match(&x.tujuan))
            .map(|x| x.tujuan.clone())
            .collect();
        if !invalid.is_empty() {
            let daftar: Vec<String> = invalid.into_iter().take(10).collect();
            pesan_error(
                "Nama tidak valid",
                &format!("Ubah dulu nama folder tujuan:\n{}", daftar.join("\n")),
            );
            return;
        }
        let ragu = pilih.iter().filter(|x| !x.k.yakin || x.k.cek_nama).count();
        let toko: std::collections::BTreeSet<&str> =
            pilih.iter().map(|x| x.kode.as_str()).collect();
        let mut pesan = format!(
            "Copy {} item dari {} toko ke:\n{root}\n\nG hanya dibaca. File baru selalu dicopy.\n",
            pilih.len(),
            toko.len()
        );
        if self.mode == "replace" {
            pesan.push_str(&format!(
                "MODE REPLACE: file nama sama yang BEDA (ukuran beda / versi G lebih baru) DIGANTI versi G.\nFile lama tidak dihapus, dipindah ke:\n{}\nFile yang sama persis tetap dilewati.",
                copier.folder_cadangan
            ));
        } else {
            pesan.push_str(
                "MODE SKIP: file yang sudah ada di tujuan TIDAK ditimpa (dilewati & dicatat).",
            );
        }
        if ragu > 0 {
            pesan.push_str(&format!(
                "\n\nPERHATIAN: {ragu} item RAGU / CEK NAMA ikut dicentang."
            ));
        }
        if !tanya("Konfirmasi copy", &format!("{pesan}\n\nLanjut?")) {
            return;
        }
        let tugas: Vec<(u64, TugasCopy)> = pilih
            .iter()
            .map(|it| {
                (
                    it.id,
                    TugasCopy {
                        kode: it.kode.clone(),
                        folder_toko: it
                            .store
                            .as_ref()
                            .map(|s| s.nama_folder())
                            .unwrap_or_default(),
                        bagian: it.k.bagian.clone(),
                        rel: it.k.rel.clone(),
                        kind: it.k.kind.clone(),
                        tujuan: it.tujuan.clone(),
                    },
                )
            })
            .collect();
        self.batal.store(false, Ordering::Relaxed);
        let batal = self.batal.clone();
        let shared = self.finder.clone();
        let base = self.cfg.s("basis_g");
        let csv = config::path_data(&self.cfg.s("pemetaan_csv"));
        self.jalan(ctx, move |tx| {
            let mut logs = Vec::new();
            let mut ingat: Vec<[String; 6]> = Vec::new();
            let (mut c, mut r, mut s, mut e) = (0, 0, 0, 0);
            for (n, (id, t)) in tugas.iter().enumerate() {
                if batal.load(Ordering::Relaxed) {
                    break;
                }
                let _ = tx.send(Pesan::Status(format!("Copy {}/{}: {} -> {}", n + 1, tugas.len(), t.kode, t.tujuan)));
                let _ = tx.send(Pesan::Prog(n, tugas.len()));
                let lg = copier.copy_satu(t, Some(&batal), &mut |_, _, _| {});
                c += lg.copied;
                r += lg.replace;
                s += lg.skip;
                e += lg.error;
                if HASIL_DIINGAT.contains(&lg.hasil.as_str()) {
                    ingat.push([t.kode.clone(), t.folder_toko.clone(), t.bagian.clone(), t.kind.clone(), t.rel.clone(), t.tujuan.clone()]);
                }
                let _ = tx.send(Pesan::Log(format!(
                    "{} | {:16} | {} copy, {} replace, {} lewati, {} error | {} <- {}{}",
                    lg.kode,
                    lg.hasil,
                    lg.copied,
                    lg.replace,
                    lg.skip,
                    lg.error,
                    t.tujuan,
                    t.rel,
                    if lg.catatan.is_empty() { String::new() } else { format!(" | {}", lg.catatan) }
                )));
                let _ = tx.send(Pesan::HasilCopy(*id, format!("{} ({}/{})", lg.hasil, lg.copied + lg.replace, lg.jumlah_file)));
                logs.push(lg);
            }
            let paths = copier.tulis_log(&logs).map_err(|x| format!("log copy gagal ditulis: {x}"))?;
            match catat(&ingatan_path(), &ingat) {
                Ok(n) if n > 0 => {
                    let _ = tx.send(Pesan::Log(format!("  ingatan: {n} baris dicatat -> pencarian berikutnya YAKIN (INGAT)")));
                    if let Ok(pem) = muat_pengetahuan(&csv, &ingatan_path(), &base)
                        && let Ok(mut g) = shared.lock()
                            && let Some(f) = g.as_mut() {
                                f.set_pemetaan(pem);
                            }
                }
                Ok(_) => {}
                Err(x) => {
                    let _ = tx.send(Pesan::Log(format!("  ingatan gagal dicatat: {x}")));
                }
            }
            let dibatal = batal.load(Ordering::Relaxed);
            let mut ringkas = format!(
                "SELESAI: {} item, {c} file baru dicopy, {r} diganti, {s} dilewati (sudah ada), {e} error.{}",
                logs.len(),
                if dibatal { "  (DIBATALKAN)" } else { "" }
            );
            if r > 0 {
                ringkas.push_str(&format!("  File lama: {}", copier.folder_cadangan));
            }
            let _ = tx.send(Pesan::Log(ringkas.clone()));
            for p in paths {
                let _ = tx.send(Pesan::Log(format!("  log: {p}")));
            }
            let _ = tx.send(Pesan::Status(ringkas));
            let judul = if dibatal {
                "Copy dibatalkan"
            } else if e > 0 {
                "Copy selesai, ada error"
            } else {
                "Copy selesai"
            };
            let _ = tx.send(Pesan::Toast(
                judul.into(),
                format!("{} item  ·  {c} file baru  ·  {r} diganti  ·  {s} dilewati  ·  {e} error", logs.len()),
                e > 0 || dibatal,
            ));
            Ok(())
        });
    }

    // ============================================================ sinkron
    fn laporan_sinkron(&mut self, ctx: &egui::Context) {
        if self.sibuk {
            return;
        }
        let root = self.cfg.s("tujuan_copy");
        if !tanya(
            "Laporan sinkron",
            &format!(
                "Pindai ulang G, lalu cek dokumen mana yang belum ada di:\n{root}\n\nHanya LAPORAN. Tidak ada file yang di-copy, diubah, atau dihapus.\nBisa makan waktu beberapa menit. Lanjut?"
            ),
        ) {
            return;
        }
        let base = self.cfg.s("basis_g");
        let csv = config::path_data(&self.cfg.s("pemetaan_csv"));
        let stores: Vec<Store> = self.repo.stores().to_vec();
        let shared = self.finder.clone();
        self.jalan(ctx, move |tx| {
            let _ = tx.send(Pesan::Status("Sinkron: pindai ulang G...".into()));
            let g = GIndex::new(&base).scan()?;
            let _ = g.save(&cache_g());
            let n = g.nodes.len();
            let waktu = g
                .scanned_at
                .map(|t| t.format("%d-%m-%Y %H:%M").to_string())
                .unwrap_or_default();
            let pem = muat_pengetahuan(&csv, &ingatan_path(), &base)?;
            let mut f = Finder::new(g, &stores, pem);
            let mut prog = |i: usize, n: usize| {
                let _ = tx.send(Pesan::Status(format!("Sinkron: cek dokumen {i}/{n} ...")));
                let _ = tx.send(Pesan::Prog(i, n));
            };
            let mut h = sinkron::sinkron(&mut f, &root, Some(&cache_sinkron()), true, &mut prog);
            sinkron::tulis_laporan(&mut h, &log_dir())
                .map_err(|e| format!("laporan gagal ditulis: {e}"))?;
            let _ = sinkron::simpan_snapshot(&cache_sinkron(), &h.files, &h.waktu);
            if let Ok(mut s) = shared.lock() {
                *s = Some(f);
            }
            let _ = tx.send(Pesan::GSiap(n, waktu));
            let perlu = h.baris.iter().filter(|b| b.perlu_tindakan()).count();
            let r: Vec<String> = h
                .ringkas()
                .iter()
                .map(|(k, v)| format!("{k}: {v}"))
                .collect();
            let _ = tx.send(Pesan::Status(format!(
                "Sinkron selesai: {perlu} perlu dicek. Laporan: {}",
                h.path_csv
            )));
            let _ = tx.send(Pesan::Log(format!(
                "SINKRON {}  -> {}",
                r.join(", "),
                h.path_csv
            )));
            let _ = tx.send(Pesan::HasilSinkron(Box::new(h)));
            Ok(())
        });
    }

    // ============================================================ aksi
    fn jalankan_aksi(&mut self, ctx: &egui::Context, aksi: Vec<Aksi>) {
        for a in aksi {
            match a {
                Aksi::CariDokumen => self.cari_dokumen(ctx),
                Aksi::CopyTerpilih => self.copy_terpilih(ctx),
                Aksi::Sinkron => self.laporan_sinkron(ctx),
                Aksi::ScanUlangG => self.muat_g(ctx, true),
                Aksi::GantiExcel => self.pick_excel(),
                Aksi::MuatUlang => self.reload(true),
                Aksi::PilihTujuan => self.pilih_tujuan(),
                Aksi::DefaultTujuan => {
                    let d = if self.cfg.s("tujuan_d").is_empty() {
                        DEFAULT_TUJUAN.to_string()
                    } else {
                        self.cfg.s("tujuan_d")
                    };
                    self.set_tujuan(&d);
                }
                Aksi::Buka(p) => buka(&p),
                Aksi::CentangYakin => self.centang_yakin(),
                Aksi::KosongkanCentang => self.items.iter_mut().for_each(|x| x.centang = false),
                Aksi::UbahTujuan(id) => self.ubah_tujuan(id),
                Aksi::BukaSumber(id) => self.buka_sumber(id),
                Aksi::Bersihkan => {
                    self.items.clear();
                    self.urutan.clear();
                    self.pilih_kandidat.clear();
                }
                Aksi::Tentang => self.tentang = true,
                Aksi::Peringatan => self.peringatan = true,
                Aksi::BukaIngatan => {
                    if std::path::Path::new(&ingatan_path()).exists() {
                        buka(&ingatan_path());
                    } else {
                        pesan_info(
                            "Ingatan",
                            &format!(
                                "Belum ada ingatan. Setiap baris yang berhasil di-copy akan dicatat otomatis, lalu dipakai sebagai YAKIN (INGAT) di pencarian berikutnya.\n\nFile: {}",
                                ingatan_path()
                            ),
                        );
                    }
                }
                Aksi::ToggleCentang(id) => {
                    if let Some(it) = self.items.iter_mut().find(|x| x.id == id) {
                        it.centang = !it.centang;
                    }
                }
                Aksi::ToggleTerpilih => {
                    let sel = self.pilih_kandidat.clone();
                    self.items
                        .iter_mut()
                        .filter(|x| sel.contains(&x.id))
                        .for_each(|x| x.centang = !x.centang);
                }
                Aksi::CariToko => {
                    let t = self.q.trim().to_string();
                    if t.len() == 7
                        && t.chars().all(|c| c.is_ascii_digit())
                        && self.repo.get(&t).is_none()
                    {
                        self.set_status(
                            &format!(
                                "Kode {t} tidak ada di Excel. Tambah barisnya di Excel lalu simpan."
                            ),
                            true,
                        );
                    } else if let Some(s) = self.hasil_cari_toko().first() {
                        self.pilih_toko = vec![s.kode.clone()];
                    }
                }
                Aksi::PilihKandidat(id, ctrl) => {
                    if ctrl {
                        if !self.pilih_kandidat.remove(&id) {
                            self.pilih_kandidat.insert(id);
                        }
                    } else {
                        self.pilih_kandidat = HashSet::from([id]);
                    }
                }
                Aksi::PilihToko(kode, ctrl, shift) => {
                    if shift {
                        let daftar: Vec<String> =
                            self.hasil_cari_toko().into_iter().map(|s| s.kode).collect();
                        let a = self
                            .jangkar_toko
                            .as_ref()
                            .and_then(|j| daftar.iter().position(|k| k == j));
                        let b = daftar.iter().position(|k| *k == kode);
                        if let (Some(a), Some(b)) = (a, b) {
                            self.pilih_toko = daftar[a.min(b)..=a.max(b)].to_vec();
                        }
                    } else if ctrl {
                        if let Some(i) = self.pilih_toko.iter().position(|k| *k == kode) {
                            self.pilih_toko.remove(i);
                        } else {
                            self.pilih_toko.push(kode.clone());
                        }
                        self.jangkar_toko = Some(kode);
                    } else {
                        self.pilih_toko = vec![kode.clone()];
                        self.jangkar_toko = Some(kode);
                    }
                }
                Aksi::SinkronCariToko(kode) => {
                    if kode.is_empty() {
                        pesan_info("Cari dokumen", "Pilih baris yang ada kode tokonya.");
                        continue;
                    }
                    self.q.clear();
                    let ada: HashSet<String> =
                        self.repo.stores().iter().map(|s| s.kode.clone()).collect();
                    self.pilih_toko = kode.into_iter().filter(|k| ada.contains(k)).collect();
                    self.cari_dokumen(ctx);
                }
            }
        }
    }

    // ============================================================ tampilan
    fn kepala(&mut self, ui: &mut egui::Ui, aksi: &mut Vec<Aksi>) {
        ui.horizontal(|ui| {
            if let Some(t) = &self.ikon
                && ui
                    .add(
                        egui::Image::new(t)
                            .fit_to_exact_size(egui::vec2(28.0, 28.0))
                            .sense(Sense::click()),
                    )
                    .clicked()
            {
                aksi.push(Aksi::Tentang);
            }
            if ui
                .add(
                    egui::Label::new(RichText::new(APLIKASI).size(19.0).strong())
                        .sense(Sense::click()),
                )
                .clicked()
            {
                aksi.push(Aksi::Tentang);
            }
            ui.label(
                RichText::new(format!("v{VERSI}  ·  by"))
                    .color(REDUP)
                    .size(12.0),
            );
            let ttd = RichText::new(PEMBUAT)
                .family(FontFamily::Name("ttd".into()))
                .size(17.0)
                .color(campur(AKSEN, KEPALA, 0.6));
            if ui
                .add(egui::Label::new(ttd).sense(Sense::click()))
                .clicked()
            {
                aksi.push(Aksi::Tentang);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (teks, warna) = match &self.g_info {
                    Some((n, _)) => (format!("●  G siap  ·  {} folder", ribuan(*n)), OK),
                    None => ("●  Membaca G…".to_string(), AKSEN),
                };
                egui::Frame::new()
                    .fill(NAIK)
                    .corner_radius(10.0)
                    .inner_margin(egui::Margin::symmetric(10, 3))
                    .show(ui, |ui| {
                        ui.label(RichText::new(teks).color(warna).size(12.0))
                    });
                ui.label(
                    RichText::new("Cabang Surabaya   ·   G hanya dibaca")
                        .color(REDUP)
                        .size(12.0),
                );
            });
        });
    }

    fn baris_sumber(&mut self, ui: &mut egui::Ui, aksi: &mut Vec<Aksi>) {
        let tujuan = self.cfg.s("tujuan_copy");
        let excel = self.cfg.s("excel_path");
        egui::Grid::new("sumber")
            .num_columns(2)
            .spacing([10.0, 4.0])
            .show(ui, |ui| {
                ui.label(label_bagian("EXCEL"));
                ui.horizontal(|ui| {
                    let mut p = excel.clone();
                    let w = (ui.available_width() - 210.0).max(200.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut p)
                            .font(egui::TextStyle::Monospace)
                            .desired_width(w)
                            .interactive(false),
                    );
                    if ui.button("Ganti").clicked() {
                        aksi.push(Aksi::GantiExcel);
                    }
                    if ui.button("Muat ulang").clicked() {
                        aksi.push(Aksi::MuatUlang);
                    }
                });
                ui.end_row();
                ui.label(label_bagian("TUJUAN COPY"));
                ui.horizontal(|ui| {
                    let mut p = tujuan.clone();
                    let w = (ui.available_width() - 270.0).max(200.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut p)
                            .font(egui::TextStyle::Monospace)
                            .desired_width(w)
                            .interactive(false),
                    );
                    if ui.button("Pilih folder").clicked() {
                        aksi.push(Aksi::PilihTujuan);
                    }
                    if ui.button("Default").clicked() {
                        aksi.push(Aksi::DefaultTujuan);
                    }
                    if ui.button("Buka").clicked() {
                        aksi.push(Aksi::Buka(tujuan.clone()));
                    }
                });
                ui.end_row();
            });
    }

    fn daftar_toko(&mut self, ui: &mut egui::Ui, aksi: &mut Vec<Aksi>) {
        let hasil = self.hasil_cari_toko();
        ui.horizontal(|ui| {
            ui.label(label_bagian("TOKO"));
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.q)
                    .desired_width(280.0)
                    .hint_text("kode atau nama"),
            );
            if self.fokus_cari {
                r.request_focus();
                self.fokus_cari = false;
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                aksi.push(Aksi::CariToko);
            }
            ui.label(
                RichText::new(
                    "Ctrl / Shift + klik = pilih banyak toko   ·   klik 2x = cari dokumen",
                )
                .color(SAMAR)
                .size(12.0),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!(
                        "{} dari {} toko",
                        hasil.len(),
                        self.repo.stores().len()
                    ))
                    .color(REDUP),
                );
            });
        });
        let lebar_info = (ui.available_width() * 0.34).max(280.0);
        let tinggi = ui.available_height();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width() - lebar_info - 10.0, tinggi),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    let pilih: HashSet<&String> = self.pilih_toko.iter().collect();
                    TableBuilder::new(ui)
                        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                        .id_salt("toko")
                        .striped(true)
                        .resizable(true)
                        .sense(Sense::click())
                        .min_scrolled_height(tinggi - 30.0)
                        .max_scroll_height(tinggi - 30.0)
                        .column(Column::initial(80.0))
                        .column(Column::initial(250.0).clip(true))
                        .column(Column::initial(230.0).clip(true))
                        .column(Column::remainder().clip(true))
                        .header(22.0, |mut h| {
                            for t in ["KODE", "NAMA TOKO BARU", "NAMA TOKO LAMA", "STATUS"] {
                                h.col(|ui| {
                                    ui.label(RichText::new(t).color(REDUP).size(12.0).strong());
                                });
                            }
                        })
                        .body(|body| {
                            body.rows(22.0, hasil.len(), |mut row| {
                                let s = &hasil[row.index()];
                                row.set_selected(pilih.contains(&s.kode));
                                let warna = if !s.aktif() {
                                    SAMAR
                                } else if s.frc() {
                                    INFO
                                } else {
                                    TEKS
                                };
                                let status = s.status();
                                for t in [&s.kode, &s.nama_baru, &s.nama_lama, &status] {
                                    row.col(|ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(t.as_str()).color(warna),
                                            )
                                            .selectable(false)
                                            .truncate(),
                                        );
                                    });
                                }
                                let r = row.response();
                                if r.double_clicked() {
                                    aksi.push(Aksi::PilihToko(s.kode.clone(), false, false));
                                    aksi.push(Aksi::CariDokumen);
                                } else if r.clicked() {
                                    let m = r.ctx.input(|i| i.modifiers);
                                    aksi.push(Aksi::PilihToko(s.kode.clone(), m.command, m.shift));
                                }
                            });
                        });
                },
            );
            // kartu info toko
            ui.vertical(|ui| {
                egui::Frame::new()
                    .fill(PANEL)
                    .stroke(egui::Stroke::new(1.0, BINGKAI))
                    .corner_radius(6.0)
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_width(lebar_info - 26.0);
                        ui.set_min_height(tinggi - 18.0);
                        ui.label(label_bagian("INFO TOKO"));
                        let s = self
                            .pilih_toko
                            .last()
                            .and_then(|k| self.repo.get(k))
                            .cloned();
                        egui::Grid::new("info")
                            .num_columns(2)
                            .spacing([14.0, 4.0])
                            .show(ui, |ui| {
                                let baris: [(&str, String); 5] = match &s {
                                    Some(s) => [
                                        (
                                            "Kode baru / lama",
                                            format!(
                                                "{} / {}",
                                                s.kode,
                                                if s.kode_lama.is_empty() {
                                                    "-"
                                                } else {
                                                    &s.kode_lama
                                                }
                                            ),
                                        ),
                                        ("Nama", s.nama_baru.clone()),
                                        (
                                            "Status",
                                            format!(
                                                "{}{}",
                                                s.status(),
                                                if s.frc() { "  (FRC)" } else { "" }
                                            ),
                                        ),
                                        ("Kota / Kec.", format!("{} / {}", s.kota, s.kecamatan)),
                                        ("Folder tujuan", s.nama_folder()),
                                    ],
                                    None => [
                                        ("Kode baru / lama", "-".into()),
                                        ("Nama", "-".into()),
                                        ("Status", "-".into()),
                                        ("Kota / Kec.", "-".into()),
                                        ("Folder tujuan", "-".into()),
                                    ],
                                };
                                for (l, v) in baris {
                                    ui.label(RichText::new(l).color(REDUP).size(12.0));
                                    ui.add(egui::Label::new(RichText::new(v).strong()).wrap());
                                    ui.end_row();
                                }
                            });
                        if self.pilih_toko.len() > 1 {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(format!("{} toko dipilih", self.pilih_toko.len()))
                                    .color(AKSEN),
                            );
                        }
                    });
            });
        });
    }

    fn tabel_dokumen(&mut self, ui: &mut egui::Ui, aksi: &mut Vec<Aksi>) {
        ui.horizontal(|ui| {
            ui.label(label_bagian("DOKUMEN DI G"));
            ui.add_space(6.0);
            let teks = if self.pilih_toko.len() > 1 {
                format!("Cari dokumen ({} toko)", self.pilih_toko.len())
            } else {
                "Cari dokumen".to_string()
            };
            if ui.add_enabled(!self.sibuk, tombol_utama(teks)).clicked() {
                aksi.push(Aksi::CariDokumen);
            }
            ui.checkbox(&mut self.baca_pdf, "Baca PDF (tahun & jenis)");
            if ui
                .add_enabled(!self.sibuk, egui::Button::new("Scan ulang G"))
                .clicked()
            {
                aksi.push(Aksi::ScanUlangG);
            }
            if ui
                .add_enabled(!self.sibuk, egui::Button::new("Laporan sinkron"))
                .clicked()
            {
                aksi.push(Aksi::Sinkron);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Bersihkan tabel").clicked() {
                    aksi.push(Aksi::Bersihkan);
                }
                if ui.small_button("Buka sumber di G").clicked() {
                    aksi.push(Aksi::BukaSumber(None));
                }
                if ui.small_button("Ubah nama tujuan").clicked() {
                    aksi.push(Aksi::UbahTujuan(None));
                }
                if ui.small_button("Kosongkan centang").clicked() {
                    aksi.push(Aksi::KosongkanCentang);
                }
                if ui.small_button("Centang YAKIN").clicked() {
                    aksi.push(Aksi::CentangYakin);
                }
            });
        });
        enum Baris {
            Toko(String),
            Item(usize),
        }
        let mut baris = Vec::new();
        for kode in &self.urutan {
            baris.push(Baris::Toko(kode.clone()));
            baris.extend(
                self.items
                    .iter()
                    .enumerate()
                    .filter(|(_, it)| &it.kode == kode)
                    .map(|(i, _)| Baris::Item(i)),
            );
        }
        if baris.is_empty() {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new("Belum ada dokumen.\n\nPilih toko di daftar atas, lalu klik  Cari dokumen  (F5).\nBisa pilih banyak toko sekaligus dengan Ctrl / Shift + klik.")
                        .color(SAMAR)
                        .size(15.0),
                );
            });
            return;
        }
        ui.label(RichText::new("Klik kolom ☐ / Spasi = centang   ·   klik 2x folder tujuan = ubah   ·   klik 2x sumber = buka di G   ·   arahkan kursor = isi penuh").color(SAMAR).size(12.0));
        let tinggi = ui.available_height();
        egui::ScrollArea::horizontal()
            .id_salt("dok_h")
            .show(ui, |ui| {
                TableBuilder::new(ui)
                    .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                    .id_salt("dokumen")
                    .resizable(true)
                    .sense(Sense::click())
                    .min_scrolled_height(tinggi - 24.0)
                    .max_scroll_height(tinggi - 24.0)
                    .column(Column::exact(32.0))
                    .column(Column::initial(76.0))
                    .column(Column::initial(100.0).clip(true))
                    .column(Column::initial(300.0).clip(true))
                    .column(Column::initial(115.0).clip(true))
                    .column(Column::initial(46.0))
                    .column(Column::initial(420.0).clip(true))
                    .column(Column::initial(380.0).clip(true))
                    .column(Column::initial(150.0).clip(true))
                    .header(22.0, |mut h| {
                        for t in [
                            "",
                            "KODE",
                            "BAGIAN",
                            "FOLDER TUJUAN",
                            "YAKIN?",
                            "FILE",
                            "SUMBER DI G",
                            "CATATAN",
                            "HASIL COPY",
                        ] {
                            h.col(|ui| {
                                ui.label(RichText::new(t).color(REDUP).size(12.0).strong());
                            });
                        }
                    })
                    .body(|body| {
                        body.rows(22.0, baris.len(), |mut row| match &baris[row.index()] {
                            Baris::Toko(kode) => {
                                let (nama, ket) =
                                    self.judul_toko.get(kode).cloned().unwrap_or_default();
                                let teks = [
                                    String::new(),
                                    kode.clone(),
                                    String::new(),
                                    nama,
                                    String::new(),
                                    String::new(),
                                    ket,
                                    String::new(),
                                    String::new(),
                                ];
                                for t in teks {
                                    row.col(|ui| {
                                        ui.painter().rect_filled(
                                            ui.max_rect().expand2(egui::vec2(4.0, 2.0)),
                                            0.0,
                                            KEPALA,
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&t).color(AKSEN).strong(),
                                            )
                                            .selectable(false)
                                            .truncate(),
                                        );
                                    });
                                }
                            }
                            Baris::Item(i) => {
                                let it = &self.items[*i];
                                let (bg, fg) = Self::warna_item(it);
                                row.set_selected(self.pilih_kandidat.contains(&it.id));
                                let catatan: Vec<String> =
                                    it.k.catatan
                                        .iter()
                                        .chain(it.k.dasar.iter())
                                        .cloned()
                                        .collect();
                                let sel = [
                                    if it.centang {
                                        CENTANG.to_string()
                                    } else {
                                        KOSONG.to_string()
                                    },
                                    it.kode.clone(),
                                    it.k.bagian.clone(),
                                    it.tujuan.clone(),
                                    format!("•  {}", Self::status_teks(&it.k)),
                                    it.k.jumlah_file.to_string(),
                                    it.k.rel.clone(),
                                    catatan.join(" | "),
                                    it.hasil.clone(),
                                ];
                                for (c, t) in sel.iter().enumerate() {
                                    let (_, resp) = row.col(|ui| {
                                        if let Some(b) = bg {
                                            ui.painter().rect_filled(
                                                ui.max_rect().expand2(egui::vec2(4.0, 2.0)),
                                                0.0,
                                                b,
                                            );
                                        }
                                        let mut rt = RichText::new(t.as_str()).color(fg);
                                        if c == 0 {
                                            rt = rt.size(16.0).color(if it.centang {
                                                AKSEN_TERANG
                                            } else {
                                                REDUP
                                            });
                                        }
                                        if c == 6 {
                                            rt = rt.family(FontFamily::Monospace).size(12.5);
                                        }
                                        // Kolom yang punya tooltip sendiri: matikan tooltip bawaan label terpotong.
                                        let elided = !matches!(c, 3 | 6 | 7 | 8);
                                        ui.add(
                                            egui::Label::new(rt)
                                                .selectable(false)
                                                .truncate()
                                                .show_tooltip_when_elided(elided),
                                        );
                                    });
                                    let resp = match c {
                                        6 => resp.on_hover_ui(|ui| {
                                            ui.label(
                                                RichText::new(
                                                    "SUMBER DI G   ·   klik 2x = buka folder",
                                                )
                                                .color(AKSEN)
                                                .strong(),
                                            );
                                            ui.label(
                                                RichText::new(format!(
                                                    "{}{}",
                                                    pohon_path(&it.k.rel),
                                                    it.isi
                                                ))
                                                .family(FontFamily::Monospace),
                                            );
                                        }),
                                        7 if !catatan.is_empty() => resp.on_hover_ui(|ui| {
                                            ui.label(
                                                RichText::new("CATATAN").color(AKSEN).strong(),
                                            );
                                            ui.label(
                                                catatan
                                                    .iter()
                                                    .map(|c| format!("• {c}"))
                                                    .collect::<Vec<_>>()
                                                    .join("\n"),
                                            );
                                        }),
                                        3 => resp.on_hover_text(format!(
                                            "FOLDER TUJUAN   ·   klik 2x = ubah\n{}",
                                            it.tujuan
                                        )),
                                        8 if !it.hasil.is_empty() => resp.on_hover_text(&it.hasil),
                                        _ => resp,
                                    };
                                    if resp.double_clicked() {
                                        if c == 3 {
                                            aksi.push(Aksi::UbahTujuan(Some(it.id)));
                                        } else if c == 6 {
                                            aksi.push(Aksi::BukaSumber(Some(it.id)));
                                        }
                                    } else if resp.clicked() {
                                        if c == 0 {
                                            aksi.push(Aksi::ToggleCentang(it.id));
                                        } else {
                                            let ctrl = resp.ctx.input(|i| i.modifiers.command);
                                            aksi.push(Aksi::PilihKandidat(it.id, ctrl));
                                        }
                                    }
                                }
                            }
                        });
                    });
            });
    }

    fn bagian_copy(&mut self, ui: &mut egui::Ui, aksi: &mut Vec<Aksi>) {
        let n = self.items.iter().filter(|x| x.centang).count();
        let t: HashSet<&str> = self
            .items
            .iter()
            .filter(|x| x.centang)
            .map(|x| x.kode.as_str())
            .collect();
        ui.horizontal(|ui| {
            ui.label(label_bagian("COPY"));
            ui.add_space(6.0);
            if ui
                .add_enabled(
                    !self.sibuk,
                    tombol_utama(format!("Copy terpilih ({n} item, {} toko)", t.len())),
                )
                .clicked()
            {
                aksi.push(Aksi::CopyTerpilih);
            }
            if ui
                .add_enabled(
                    self.sibuk,
                    egui::Button::new(RichText::new("Batal").color(CEK)),
                )
                .clicked()
            {
                self.batal.store(true, Ordering::Relaxed);
            }
            ui.add_space(10.0);
            ui.label(RichText::new("File sudah ada:").color(REDUP));
            ui.radio_value(&mut self.mode, "skip".to_string(), "Skip");
            ui.radio_value(
                &mut self.mode,
                "replace".to_string(),
                "Replace kalau beda  (lama ke _CADANGAN)",
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Folder data").clicked() {
                    aksi.push(Aksi::Buka(config::app_dir()));
                }
                if ui.small_button("Ingatan").clicked() {
                    aksi.push(Aksi::BukaIngatan);
                }
                let (i, n) = self.prog;
                let mut teks = String::new();
                if self.sibuk && n > 0 {
                    teks = format!("{}%", i * 100 / n.max(1));
                    if let (Some(t0), true) = (self.t_mulai, i >= 2) {
                        let sisa = t0.elapsed().as_secs_f64() / i as f64 * (n - i) as f64;
                        teks.push_str(&if sisa < 90.0 {
                            format!("  ·  sisa ±{} dtk", sisa as u64)
                        } else {
                            format!("  ·  sisa ±{} mnt", (sisa / 60.0).round() as u64)
                        });
                    }
                }
                ui.add_sized(
                    [150.0, 18.0],
                    egui::Label::new(RichText::new(teks).color(AKSEN)),
                );
                let f = if n > 0 { i as f32 / n as f32 } else { 0.0 };
                ui.add(
                    egui::ProgressBar::new(f)
                        .desired_width(ui.available_width())
                        .fill(AKSEN)
                        .animate(self.sibuk && n == 0),
                );
            });
        });
        egui::Frame::new()
            .fill(PANEL)
            .stroke(egui::Stroke::new(1.0, GARIS))
            .inner_margin(6)
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    let lebar = (ui.available_width() - 230.0).max(200.0);
                    let tinggi = ui.available_height();
                    ui.allocate_ui_with_layout(
                        egui::vec2(lebar, tinggi),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            egui::ScrollArea::both()
                                .id_salt("log")
                                .stick_to_bottom(true)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    for l in &self.log {
                                        let warna = if l.starts_with("SELESAI")
                                            || l.starts_with("SINKRON")
                                        {
                                            AKSEN
                                        } else if l.contains("| error") || l.contains("| batal") {
                                            CEK
                                        } else if l.contains("| copied") || l.contains("| replaced")
                                        {
                                            OK
                                        } else {
                                            REDUP
                                        };
                                        ui.label(
                                            RichText::new(l)
                                                .family(FontFamily::Monospace)
                                                .size(12.5)
                                                .color(warna),
                                        );
                                    }
                                });
                        },
                    );
                    ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(PEMBUAT)
                                .family(FontFamily::Name("ttd".into()))
                                .size(30.0)
                                .color(campur(AKSEN, PANEL, 0.45)),
                        );
                        ui.label(
                            RichText::new(format!("{APLIKASI}  ·  v{VERSI}  ·  © {TAHUN}"))
                                .size(11.0)
                                .color(campur(REDUP, PANEL, 0.55)),
                        );
                    });
                });
            });
    }

    fn bilah_status(&mut self, ui: &mut egui::Ui, aksi: &mut Vec<Aksi>) {
        ui.horizontal(|ui| {
            let titik = if self.status_err {
                CEK
            } else if self.status.starts_with("Selesai")
                || self.status.starts_with("SELESAI")
                || self.status.starts_with("G siap")
            {
                OK
            } else {
                AKSEN
            };
            ui.label(RichText::new("●").color(titik));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let n = self
                    .repo
                    .data
                    .as_ref()
                    .map(|d| d.warnings.len())
                    .unwrap_or(0);
                if ui.small_button(format!("Peringatan Excel ({n})")).clicked() {
                    aksi.push(Aksi::Peringatan);
                }
                if ui.small_button("Tentang").clicked() {
                    aksi.push(Aksi::Tentang);
                }
                ui.label(
                    RichText::new("F5 cari  ·  Ctrl+Enter copy  ·  Ctrl+F cari toko")
                        .color(REDUP)
                        .size(12.0),
                );
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(&self.status)
                                .color(if self.status_err { CEK } else { REDUP })
                                .size(12.5),
                        )
                        .truncate(),
                    );
                });
            });
        });
    }

    fn jendela(&mut self, ctx: &egui::Context, aksi: &mut Vec<Aksi>) {
        // ubah nama tujuan
        let (mut tutup_edit, mut simpan) = (false, false);
        if let Some(e) = &mut self.edit {
            let n = e.ids.len();
            egui::Modal::new(egui::Id::unique("edit_tujuan")).show(ctx, |ui| {
                ui.set_width(520.0);
                ui.label(RichText::new("Ubah nama folder tujuan").size(16.0).strong());
                ui.label(RichText::new(format!("Nama folder tujuan untuk {n} baris")).color(REDUP));
                let r =
                    ui.add(egui::TextEdit::singleline(&mut e.teks).desired_width(f32::INFINITY));
                if e.fokus {
                    r.request_focus();
                    e.fokus = false;
                }
                ui.label(
                    RichText::new(
                        "contoh: 2024 REKONTRAK  ·  2026 RETERMIN + RENOVASI  ·  1. LEGALITAS",
                    )
                    .color(SAMAR)
                    .size(12.0),
                );
                ui.horizontal(|ui| {
                    if ui.add(tombol_utama("Simpan")).clicked()
                        || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                    {
                        simpan = true;
                    }
                    if ui.button("Batal").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                        tutup_edit = true;
                    }
                });
            });
        }
        if simpan && self.simpan_edit() {
            tutup_edit = true;
        }
        if tutup_edit {
            self.edit = None;
        }

        if self.tentang {
            let r = egui::Modal::new(egui::Id::unique("tentang")).show(ctx, |ui| {
                ui.set_width(560.0);
                ui.vertical_centered(|ui| {
                    if let Some(t) = &self.ikon {
                        ui.add(egui::Image::new(t).fit_to_exact_size(egui::vec2(64.0, 64.0)));
                    }
                    ui.label(RichText::new(APLIKASI).size(20.0).strong());
                    ui.label(RichText::new(format!("Versi {VERSI} (Rust)   ·   Cabang Surabaya")).color(REDUP));
                    ui.label(RichText::new(PEMBUAT).family(FontFamily::Name("ttd".into())).size(32.0).color(campur(AKSEN, PANEL, 0.85)));
                    ui.label(RichText::new(format!("© {TAHUN} {PEMBUAT}. Hak cipta dilindungi.")).color(REDUP));
                    ui.separator();
                    ui.label(
                        RichText::new(
                            "Mencari dokumen toko di Google Drive (G) dan meng-copy ke folder tujuan.\nG hanya dibaca: tidak ada yang dipindah, diubah, atau dihapus di G.\n\nF5  cari dokumen     ·     Ctrl+Enter  copy terpilih\nCtrl+F  cari toko     ·     Spasi  centang baris     ·     F1  kotak ini",
                        )
                        .color(REDUP),
                    );
                    ui.add_space(8.0);
                    ui.label(RichText::new(format!("Data di laptop ini:\n{}", config::app_dir())).color(REDUP));
                    if ui.button("Buka folder data").clicked() {
                        aksi.push(Aksi::Buka(config::app_dir()));
                    }
                    ui.add_space(8.0);
                    ui.button("Tutup").clicked()
                })
                .inner
            });
            if r.inner || r.should_close() {
                self.tentang = false;
            }
        }

        if self.peringatan {
            let w: Vec<String> = self
                .repo
                .data
                .as_ref()
                .map(|d| d.warnings.iter().take(60).cloned().collect())
                .unwrap_or_default();
            let r = egui::Modal::new(egui::Id::unique("peringatan")).show(ctx, |ui| {
                ui.set_width(640.0);
                ui.label(RichText::new("Peringatan Excel").size(16.0).strong());
                egui::ScrollArea::vertical()
                    .max_height(420.0)
                    .show(ui, |ui| {
                        ui.label(if w.is_empty() {
                            "Tidak ada peringatan.".to_string()
                        } else {
                            w.join("\n")
                        });
                    });
                ui.button("Tutup").clicked()
            });
            if r.inner || r.should_close() {
                self.peringatan = false;
            }
        }

        let basis = self.cfg.s("basis_g");
        let mut tutup_sinkron = false;
        if let Some(js) = &mut self.sinkron_w {
            let mut buka_w = true;
            egui::Window::new(format!(
                "Laporan sinkron {}  (hanya laporan, tidak copy)",
                js.h.waktu.format("%d-%m-%Y %H:%M")
            ))
            .open(&mut buka_w)
            .default_size([1300.0, 680.0])
            .show(ctx, |ui| jendela_sinkron(ui, js, &basis, aksi));
            tutup_sinkron = !buka_w;
        }
        if tutup_sinkron {
            self.sinkron_w = None;
        }

        // toast
        self.toasts
            .retain(|t| t.mulai.elapsed() < Duration::from_secs(6));
        for (i, t) in self.toasts.iter().enumerate() {
            let warna = if t.gagal { CEK } else { OK };
            egui::Area::new(egui::Id::unique(("toast", i)))
                .anchor(
                    egui::Align2::RIGHT_BOTTOM,
                    egui::vec2(-20.0, -60.0 - 70.0 * i as f32),
                )
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(PANEL)
                        .stroke(egui::Stroke::new(2.0, warna))
                        .corner_radius(6.0)
                        .inner_margin(egui::Margin::symmetric(14, 10))
                        .show(ui, |ui| {
                            ui.label(RichText::new(&t.judul).strong().color(warna));
                            ui.label(RichText::new(&t.isi).color(REDUP));
                        });
                });
        }
        if !self.toasts.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    fn pintasan(&mut self, ctx: &egui::Context, aksi: &mut Vec<Aksi>) {
        if self.edit.is_some() || self.tentang || self.peringatan {
            if ctx.input(|i| i.key_pressed(Key::F1) || i.key_pressed(Key::Escape)) {
                self.tentang = false;
                self.peringatan = false;
            }
            return;
        }
        ctx.input(|i| {
            if i.key_pressed(Key::F5) {
                aksi.push(Aksi::CariDokumen);
            }
            if i.modifiers.command && i.key_pressed(Key::Enter) {
                aksi.push(Aksi::CopyTerpilih);
            }
            if i.modifiers.command && i.key_pressed(Key::F) {
                self.fokus_cari = true;
            }
            if i.key_pressed(Key::F1) {
                aksi.push(Aksi::Tentang);
            }
        });
        if !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_pressed(Key::Space)) {
            aksi.push(Aksi::ToggleTerpilih);
        }
    }
}

fn jendela_sinkron(ui: &mut egui::Ui, js: &mut JendelaSinkron, basis: &str, aksi: &mut Vec<Aksi>) {
    let sejak = match &js.h.snapshot_lama {
        Some(w) => format!("File baru dihitung sejak sinkron {}", w.replace('T', " ")),
        None => "Sinkron pertama: kolom 'Baru di G' mulai terisi pada sinkron berikutnya".into(),
    };
    ui.label(
        RichText::new(format!(
            "{} file di G   ·   {sejak}   ·   hanya laporan, tidak ada yang di-copy",
            ribuan(js.h.files.len())
        ))
        .color(REDUP),
    );
    ui.horizontal_wrapped(|ui| {
        for (k, v) in js.h.ringkas() {
            if k == "KOSONG" {
                continue;
            }
            egui::Frame::new()
                .fill(NAIK)
                .corner_radius(4.0)
                .inner_margin(egui::Margin::symmetric(10, 4))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(ribuan(v)).size(17.0).strong());
                        ui.label(RichText::new(k).color(REDUP).size(11.5));
                    });
                });
        }
    });
    let pilihan = [
        "Perlu dicek",
        "Baru di G",
        "Semua",
        "BELUM DI D",
        "SEBAGIAN DI D",
        "ADA VERSI BEDA",
        "FOLDER TOKO BELUM ADA",
        "TANPA TOKO",
        "SUDAH DI D",
        "LUAR CABANG",
    ];
    ui.horizontal(|ui| {
        ui.label(label_bagian("TAMPILKAN"));
        egui::ComboBox::from_id_salt("filter_sinkron")
            .selected_text(js.filter.clone())
            .width(220.0)
            .show_ui(ui, |ui| {
                for p in pilihan {
                    ui.selectable_value(&mut js.filter, p.to_string(), p);
                }
            });
        ui.label(label_bagian("CARI"));
        ui.add(egui::TextEdit::singleline(&mut js.cari).desired_width(240.0));
    });
    let q = js.cari.trim().to_lowercase();
    let data: Vec<(usize, &BarisSinkron)> =
        js.h.baris
            .iter()
            .enumerate()
            .filter(|(_, b)| {
                b.status != "KOSONG"
                    && match js.filter.as_str() {
                        "Perlu dicek" => b.perlu_tindakan(),
                        "Baru di G" => b.baru_di_g > 0,
                        "Semua" => true,
                        f => b.status == f,
                    }
                    && (q.is_empty()
                        || format!("{} {} {}", b.kode, b.toko, b.rel)
                            .to_lowercase()
                            .contains(&q))
            })
            .collect();
    ui.label(RichText::new(format!("{} baris", data.len())).color(REDUP));
    let tinggi = ui.available_height() - 40.0;
    let mut klik: Option<(usize, bool, bool)> = None;
    egui::ScrollArea::horizontal()
        .id_salt("sinkron_h")
        .max_height(tinggi)
        .show(ui, |ui| {
            TableBuilder::new(ui)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .id_salt("sinkron")
                .striped(true)
                .resizable(true)
                .sense(Sense::click())
                .min_scrolled_height(tinggi - 30.0)
                .max_scroll_height(tinggi - 30.0)
                .column(Column::initial(190.0).clip(true))
                .column(Column::initial(80.0))
                .column(Column::initial(76.0))
                .column(Column::initial(200.0).clip(true))
                .column(Column::initial(95.0).clip(true))
                .column(Column::initial(50.0))
                .column(Column::initial(90.0))
                .column(Column::initial(90.0))
                .column(Column::initial(100.0).clip(true))
                .column(Column::initial(180.0).clip(true))
                .column(Column::initial(450.0).clip(true))
                .column(Column::initial(300.0).clip(true))
                .header(22.0, |mut hd| {
                    for t in [
                        "STATUS",
                        "BARU DI G",
                        "KODE",
                        "TOKO",
                        "BAGIAN",
                        "FILE",
                        "BELUM DI D",
                        "VERSI BEDA",
                        "YAKIN?",
                        "USULAN FOLDER",
                        "SUMBER DI G",
                        "CATATAN",
                    ] {
                        hd.col(|ui| {
                            ui.label(RichText::new(t).color(REDUP).size(12.0).strong());
                        });
                    }
                })
                .body(|body| {
                    body.rows(22.0, data.len(), |mut row| {
                        let (ix, b) = data[row.index()];
                        row.set_selected(js.pilih.contains(&ix));
                        let (bg, fg) = if b.baru_di_g > 0 {
                            (Some(BARU_BG), OK)
                        } else if b.status == "TANPA TOKO" {
                            (Some(CEK_BG), CEK_TEKS)
                        } else if ["BELUM DI D", "SEBAGIAN DI D", "ADA VERSI BEDA"]
                            .contains(&b.status.as_str())
                        {
                            (Some(RAGU_BG), rgb(0xe8cf94))
                        } else {
                            (None, TEKS)
                        };
                        let nol = |n: usize| if n == 0 { String::new() } else { n.to_string() };
                        let sel = [
                            b.status.clone(),
                            nol(b.baru_di_g),
                            b.kode.clone(),
                            b.toko.clone(),
                            b.bagian.clone(),
                            b.jumlah_file.to_string(),
                            b.belum_di_d.to_string(),
                            nol(b.versi_beda),
                            b.yakin.clone(),
                            b.usulan_tujuan.clone(),
                            b.rel.clone(),
                            b.catatan.join(" | "),
                        ];
                        for (c, t) in sel.iter().enumerate() {
                            let (_, resp) = row.col(|ui| {
                                if let Some(x) = bg {
                                    ui.painter().rect_filled(
                                        ui.max_rect().expand2(egui::vec2(4.0, 2.0)),
                                        0.0,
                                        x,
                                    );
                                }
                                ui.add(
                                    egui::Label::new(RichText::new(t.as_str()).color(fg))
                                        .selectable(false)
                                        .truncate(),
                                );
                            });
                            let resp = match c {
                                10 => resp.on_hover_text(format!(
                                    "{}\n\n{} file",
                                    pohon_path(&b.rel),
                                    b.jumlah_file
                                )),
                                11 if !b.catatan.is_empty() => resp.on_hover_text(
                                    b.catatan
                                        .iter()
                                        .map(|c| format!("• {c}"))
                                        .collect::<Vec<_>>()
                                        .join("\n"),
                                ),
                                _ => resp,
                            };
                            if resp.double_clicked() {
                                klik = Some((ix, false, true));
                            } else if resp.clicked() {
                                klik = Some((ix, resp.ctx.input(|i| i.modifiers.command), false));
                            }
                        }
                    });
                });
        });
    let terpilih_kode = |js: &JendelaSinkron| -> Vec<String> {
        let mut k: Vec<String> = js
            .pilih
            .iter()
            .filter_map(|i| js.h.baris.get(*i))
            .filter(|b| !b.kode.is_empty())
            .map(|b| b.kode.clone())
            .collect();
        k.sort();
        k.dedup();
        k
    };
    if let Some((ix, ctrl, dobel)) = klik {
        if ctrl {
            if !js.pilih.remove(&ix) {
                js.pilih.insert(ix);
            }
        } else {
            js.pilih = HashSet::from([ix]);
        }
        if dobel {
            aksi.push(Aksi::SinkronCariToko(terpilih_kode(js)));
        }
    }
    ui.horizontal(|ui| {
        if ui.add(tombol_utama("Cari dokumen toko ini")).clicked() {
            aksi.push(Aksi::SinkronCariToko(terpilih_kode(js)));
        }
        if ui.button("Buka sumber di G").clicked()
            && let Some(b) = js.pilih.iter().min().and_then(|i| js.h.baris.get(*i)) {
                aksi.push(Aksi::Buka(crate::pyutil::join(basis, &b.rel)));
            }
        if ui.button("Buka laporan CSV").clicked() {
            aksi.push(Aksi::Buka(js.h.path_csv.clone()));
        }
        ui.label(RichText::new("hijau = baru di G   ·   kuning = folder toko ada tapi belum lengkap   ·   merah = tanpa toko").color(SAMAR).size(12.0));
    });
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.terima();
        self.poll();
        let mut aksi: Vec<Aksi> = Vec::new();
        self.pintasan(&ctx, &mut aksi);

        egui::Panel::top("kepala")
            .frame(
                egui::Frame::new()
                    .fill(KEPALA)
                    .inner_margin(egui::Margin::symmetric(14, 7)),
            )
            .show(ui, |ui| self.kepala(ui, &mut aksi));
        egui::Panel::bottom("status")
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .inner_margin(egui::Margin::symmetric(12, 3)),
            )
            .show(ui, |ui| self.bilah_status(ui, &mut aksi));
        egui::Panel::bottom("copy")
            .resizable(true)
            .default_size(130.0)
            .min_size(110.0)
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(12, 6)),
            )
            .show(ui, |ui| self.bagian_copy(ui, &mut aksi));
        egui::Panel::top("sumber")
            .frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin {
                left: 12,
                right: 12,
                top: 8,
                bottom: 2,
            }))
            .show(ui, |ui| self.baris_sumber(ui, &mut aksi));
        egui::Panel::top("toko")
            .resizable(true)
            .default_size(210.0)
            .min_size(150.0)
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(12, 4)),
            )
            .show(ui, |ui| self.daftar_toko(ui, &mut aksi));
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(12, 6)),
            )
            .show(ui, |ui| self.tabel_dokumen(ui, &mut aksi));
        self.jendela(&ctx, &mut aksi);
        self.jalankan_aksi(&ctx, aksi);

        ctx.request_repaint_after(if self.sibuk {
            Duration::from_millis(150)
        } else {
            POLL
        });
    }
}

pub fn jalankan() -> Result<(), String> {
    let mut vp = egui::ViewportBuilder::default()
        .with_title(format!("{APLIKASI}  ·  v{VERSI}"))
        .with_inner_size([1350.0, 820.0])
        .with_min_inner_size([1000.0, 650.0])
        .with_app_id("AndraFM.CariDokumenToko");
    if let Ok(ic) = eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/ikon.png")) {
        vp = vp.with_icon(Arc::new(ic));
    }
    let opsi = eframe::NativeOptions {
        viewport: vp,
        centered: true,
        ..Default::default()
    };
    eframe::run_native(APLIKASI, opsi, Box::new(|cc| Ok(Box::new(App::new(cc)))))
        .map_err(|e| e.to_string())
}

/// Daftar isi folder sumber untuk tooltip kolom Sumber G.
fn isi_sumber(f: &Finder, k: &Kandidat) -> String {
    if k.kind == "file" {
        return String::new();
    }
    let files: Vec<String> = if k.kind == "lepas" {
        f.g.get(&k.rel)
            .map(|n| {
                n.files
                    .iter()
                    .filter(|x| crate::finder::fcari(&LEPAS_RE, x))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    } else {
        let lewat = k.rel.chars().count() + 1;
        f.g.files_recursive(&k.rel)
            .iter()
            .map(|x| x.chars().skip(lewat).collect())
            .collect()
    };
    if files.is_empty() {
        return "\n\n(kosong)".into();
    }
    let mut baris: Vec<String> = files.iter().take(12).map(|f| format!("  · {f}")).collect();
    if files.len() > 12 {
        baris.push(format!("  … dan {} file lagi", files.len() - 12));
    }
    format!("\n\n{} file:\n{}", files.len(), baris.join("\n"))
}

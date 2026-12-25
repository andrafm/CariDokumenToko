//! Teks PDF (maks 12 halaman) untuk `periode`.
//!
//! ADR-002: pembaca PDF Rust diuji pada semua PDF yang pernah dibaca app; hasilnya tidak 100% sama
//! dengan pdfplumber, jadi teks PDF tetap diambil oleh pdfplumber lewat proses Python kecil yang
//! hidup selama app berjalan (`pdf_teks.py`, ditulis ke folder data). Tanpa Python/pdfplumber:
//! file dicatat "gagal dibaca: PdfplumberTidakAda" dan nama folder jadi CEK (tidak ditebak).

use crate::periode::PdfTeks;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};

const SKRIP: &str = r#"import json, sys
try:
    import pdfplumber
except Exception as e:
    sys.stdout.write(json.dumps({"siap": False, "err": type(e).__name__}) + "\n"); sys.stdout.flush(); sys.exit(0)
sys.stdout.write(json.dumps({"siap": True}) + "\n"); sys.stdout.flush()
for baris in sys.stdin:
    p = json.loads(baris)
    try:
        with pdfplumber.open(p) as pdf:
            r = {"teks": "\n".join((h.extract_text() or "") for h in pdf.pages[:12])}
    except Exception as e:
        r = {"err": type(e).__name__}
    sys.stdout.write(json.dumps(r) + "\n"); sys.stdout.flush()
"#;

struct Helper {
    _child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

fn mulai() -> Result<Helper, String> {
    let skrip = format!("{}\\program\\pdf_teks.py", crate::config::app_dir());
    if std::fs::read_to_string(&skrip).ok().as_deref() != Some(SKRIP) {
        crate::pyutil::tulis_atomik(&skrip, SKRIP)
            .map_err(|e| format!("PdfplumberTidakAda: {e}"))?;
    }
    let mut terakhir = String::new();
    for exe in ["pythonw", "python", "py"] {
        let mut cmd = Command::new(exe);
        if exe == "py" {
            cmd.arg("-3");
        }
        cmd.arg("-u")
            .arg(&skrip)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                terakhir = e.to_string();
                continue;
            }
        };
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            continue;
        };
        let mut stdout = BufReader::new(stdout);
        let mut baris = String::new();
        if stdout.read_line(&mut baris).is_ok() && baris.contains("\"siap\": true") {
            return Ok(Helper {
                _child: child,
                stdin,
                stdout,
            });
        }
        terakhir = baris.trim().to_string();
        let _ = child.kill();
    }
    Err(format!("PdfplumberTidakAda: {terakhir}"))
}

impl Helper {
    fn baca(&mut self, path: &str) -> Result<String, String> {
        let q = serde_json::to_string(path).map_err(|e| e.to_string())?;
        writeln!(self.stdin, "{q}").map_err(|e| format!("PdfplumberBerhenti: {e}"))?;
        let mut baris = String::new();
        self.stdout
            .read_line(&mut baris)
            .map_err(|e| format!("PdfplumberBerhenti: {e}"))?;
        let v: serde_json::Value = serde_json::from_str(&baris)
            .map_err(|_| "PdfplumberBerhenti: jawaban kosong".to_string())?;
        if let Some(t) = v.get("teks").and_then(|t| t.as_str()) {
            return Ok(t.to_string());
        }
        Err(format!(
            "{}: gagal",
            v.get("err").and_then(|e| e.as_str()).unwrap_or("Exception")
        ))
    }
}

/// Pembaca PDF bersama (satu proses pdfplumber untuk semua pencarian).
pub fn pembaca() -> PdfTeks {
    static BERSAMA: Mutex<Option<Arc<Mutex<Option<Helper>>>>> = Mutex::new(None);
    let h = BERSAMA
        .lock()
        .map(|mut g| g.get_or_insert_with(|| Arc::new(Mutex::new(None))).clone())
        .unwrap_or_else(|_| Arc::new(Mutex::new(None)));
    Box::new(move |path: &str| {
        let mut g = h
            .lock()
            .map_err(|_| "PdfplumberBerhenti: kunci".to_string())?;
        if g.is_none() {
            *g = Some(mulai()?);
        }
        let r = g
            .as_mut()
            .map(|x| x.baca(path))
            .unwrap_or_else(|| Err("PdfplumberTidakAda".into()));
        if matches!(&r, Err(e) if e.starts_with("PdfplumberBerhenti")) {
            *g = None; // dicoba hidupkan lagi di file berikutnya
        }
        r
    })
}

/// Cek cepat untuk tampilan: apakah pdfplumber bisa dipakai.
pub fn tersedia() -> bool {
    mulai().is_ok()
}

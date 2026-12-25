//! The Rust port of `core/ingatan.py`.
//!
//! Hanya `baca` di-bridge. `catat` (menulis file) dan fungsi yang memakai dataclass
//! `BarisPemetaan` tetap di Python untuk tahap ini dan ditulis ulang di app Rust.

#![forbid(unsafe_code)]

use serde_json::{Map, Value};
use std::path::Path;

/// Kunci yang dipakai rekaman sebagai penanda (salinan `MARKERS` di pyconv.rs).
const MARKERS: &str = "$bytes $codepoints $complex $cycle $date $datetime $decimal $dict $float $fraction $int $num $numpy $object $path $range $repr $set $time $timedelta $tuple $undefined $utf16 $uuid";
const FIELD_LIMIT: usize = 131_072;

/// Python `str.isspace()`.
fn py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

fn py_strip(s: &str) -> &str {
    s.trim_matches(py_space)
}

/// Baris dict Python: kunci `None` (restkey) mungkin ada; urutan sisip dijaga.
type Baris = Vec<(Option<String>, Value)>;

fn set(row: &mut Baris, key: Option<String>, v: Value) {
    match row.iter_mut().find(|(k, _)| *k == key) {
        Some(slot) => slot.1 = v,
        None => row.push((key, v)),
    }
}

fn get_str<'a>(row: &'a Baris, key: &str) -> &'a str {
    let v = row.iter().find(|(k, _)| k.as_deref() == Some(key));
    v.and_then(|(_, v)| v.as_str()).unwrap_or("")
}

/// Dict Python -> nilai rekaman: objek biasa, `$object` kalau mirip penanda, `$dict` kalau ada kunci bukan string.
fn ke_value(entries: Vec<(Option<String>, Value)>) -> Value {
    let one = |k: &str, v: Value| Value::Object(Map::from_iter([(k.to_string(), v)]));
    if entries.iter().any(|(k, _)| k.is_none()) {
        let pairs = entries
            .into_iter()
            .map(|(k, v)| Value::Array(vec![k.map_or(Value::Null, Value::String), v]));
        return one("$dict", Value::Array(pairs.collect()));
    }
    let map: Map<String, Value> = entries
        .into_iter()
        .map(|(k, v)| (k.unwrap_or_default(), v))
        .collect();
    let has = |a: &str, b: &str| map.contains_key(a) && map.contains_key(b);
    let mirip = map.len() == 1 && map.keys().all(|k| MARKERS.split(' ').any(|m| m == k))
        || map.len() == 2 && (has("$object", "attrs") || has("$repr", "text"));
    if mirip {
        one("$object", Value::Object(map))
    } else {
        Value::Object(map)
    }
}

/// Baris-baris teks seperti `open(newline="")`: dipisah pada `\n`, `\r` atau `\r\n`, terminator ikut.
fn pecah_baris(t: &str) -> Vec<&str> {
    let (b, mut out, mut awal) = (t.as_bytes(), Vec::new(), 0);
    for i in 0..b.len() {
        if b[i] == b'\n' || (b[i] == b'\r' && b.get(i + 1) != Some(&b'\n')) {
            out.push(&t[awal..=i]);
            awal = i + 1;
        }
    }
    if awal < b.len() {
        out.push(&t[awal..]);
    }
    out
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    StartRecord,
    StartField,
    InField,
    InQuotedField,
    QuoteInQuotedField,
    EatCrnl,
}

/// Mesin status `csv.reader` (Modules/_csv.c), dialek excel, Python 3.10, strict=False.
struct Parse {
    state: State,
    field: String,
    field_len: usize,
    fields: Vec<String>,
}

impl Parse {
    fn save(&mut self) {
        self.fields.push(std::mem::take(&mut self.field));
        self.field_len = 0;
    }

    fn add(&mut self, c: char) -> Result<(), String> {
        if self.field_len >= FIELD_LIMIT {
            return Err(format!(
                "csv.Error: field larger than field limit ({FIELD_LIMIT})"
            ));
        }
        self.field.push(c);
        self.field_len += 1;
        Ok(())
    }

    /// `c == None` adalah penanda akhir baris (EOL).
    fn proses(&mut self, c: Option<char>) -> Result<(), String> {
        use State::*;
        let eol = matches!(c, None | Some('\n' | '\r'));
        let akhir = if c.is_none() { StartRecord } else { EatCrnl };
        let state = match self.state {
            StartRecord if c.is_none() => return Ok(()),
            StartRecord if eol => {
                self.state = EatCrnl;
                return Ok(());
            }
            StartRecord => StartField,
            s => s,
        };
        self.state = match (state, c) {
            (StartField | InField | QuoteInQuotedField, _) if eol => {
                self.save();
                akhir
            }
            (StartField | InField | QuoteInQuotedField, Some(',')) => {
                self.save();
                StartField
            }
            (StartField, Some('"')) => InQuotedField,
            (InQuotedField, None) => InQuotedField,
            (InQuotedField, Some('"')) => QuoteInQuotedField,
            (QuoteInQuotedField, Some('"')) | (InQuotedField, Some(_)) => {
                self.add(c.unwrap_or('"'))?;
                InQuotedField
            }
            (EatCrnl, None) => StartRecord,
            (EatCrnl, _) if eol => EatCrnl,
            (EatCrnl, _) => return Err("csv.Error: new-line character seen in unquoted field - do you need to open the file in universal-newline mode?".into()),
            (_, Some(ch)) => {
                self.add(ch)?;
                InField
            }
            (s, None) => s,
        };
        Ok(())
    }
}

/// Satu record berikutnya dari baris-baris file, seperti `next(csv.reader(...))`.
fn next_record(lines: &mut std::vec::IntoIter<&str>) -> Result<Option<Vec<String>>, String> {
    let mut p = Parse {
        state: State::StartRecord,
        field: String::new(),
        field_len: 0,
        fields: Vec::new(),
    };
    loop {
        let Some(line) = lines.next() else {
            if p.field_len != 0 || p.state == State::InQuotedField {
                p.save();
                return Ok(Some(p.fields));
            }
            return Ok(None);
        };
        for c in line.chars() {
            if c == '\0' {
                return Err("csv.Error: line contains NUL".into());
            }
            p.proses(Some(c))?;
        }
        p.proses(None)?;
        if p.state == State::StartRecord {
            return Ok(Some(p.fields));
        }
    }
}

/// `csv.DictReader`: restkey `None`, restval `None`.
fn dict_reader(teks: &str) -> Result<Vec<Baris>, String> {
    let mut r = pecah_baris(teks).into_iter();
    let Some(nama) = next_record(&mut r)? else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    while let Some(row) = next_record(&mut r)? {
        if row.is_empty() {
            continue;
        }
        let mut d: Baris = Vec::new();
        for (k, v) in nama.iter().zip(row.iter()) {
            set(&mut d, Some(k.clone()), Value::String(v.clone()));
        }
        if nama.len() < row.len() {
            let sisa = row[nama.len()..]
                .iter()
                .cloned()
                .map(Value::String)
                .collect();
            set(&mut d, None, Value::Array(sisa));
        } else {
            for k in &nama[row.len()..] {
                set(&mut d, Some(k.clone()), Value::Null);
            }
        }
        out.push(d);
    }
    Ok(out)
}

/// `UnicodeDecodeError` seperti Python: posisi relatif ke buffer yang sedang di-decode.
fn decode_error(buf: &[u8], start: usize, end: usize, alasan: &str) -> String {
    let message = if end - start == 1 {
        format!(
            "'utf-8' codec can't decode byte 0x{:02x} in position {start}: {alasan}",
            buf[start]
        )
    } else {
        format!(
            "'utf-8' codec can't decode bytes in position {start}-{}: {alasan}",
            end - 1
        )
    };
    let args = serde_json::json!(["utf-8", {"$bytes": buf}, start, end, alasan]);
    serde_json::json!({"$error": {"type": "UnicodeDecodeError", "message": message, "args": args}})
        .to_string()
}

/// Isi file dibaca seperti `open(encoding="utf-8-sig")` + TextIOWrapper: potongan 8192 byte,
/// dekoder inkremental, BOM dibuang sekali di awal.
fn decode_utf8_sig(raw: &[u8]) -> Result<String, String> {
    const CHUNK: usize = 8192;
    const BOM: &[u8] = b"\xef\xbb\xbf";
    let mut out = String::new();
    let mut sisa: Vec<u8> = Vec::new();
    let mut awal_file = true;
    let mut pos = 0;
    loop {
        let chunk = &raw[pos..(pos + CHUNK).min(raw.len())];
        pos += chunk.len();
        if chunk.is_empty() {
            // Awalan BOM yang belum lengkap di akhir file dibuang diam-diam oleh utf-8-sig.
            if !sisa.is_empty() && !awal_file {
                return Err(decode_error(&sisa, 0, sisa.len(), "unexpected end of data"));
            }
            return Ok(out);
        }
        let mut buf = std::mem::take(&mut sisa);
        buf.extend_from_slice(chunk);
        if awal_file {
            if buf.len() < 3 && BOM.starts_with(&buf) {
                sisa = buf;
                continue;
            }
            awal_file = false;
            if buf.starts_with(BOM) {
                buf.drain(..3);
            }
        }
        match std::str::from_utf8(&buf) {
            Ok(s) => out.push_str(s),
            Err(e) => {
                let ok = e.valid_up_to();
                match e.error_len() {
                    None => {
                        // INFALLIBLE: valid_up_to menandai awal bagian yang belum lengkap
                        out.push_str(std::str::from_utf8(&buf[..ok]).unwrap_or_default());
                        sisa = buf[ok..].to_vec();
                    }
                    Some(n) => {
                        let b = buf[ok];
                        let alasan = if (0x80..=0xc1).contains(&b) || b >= 0xf5 {
                            "invalid start byte"
                        } else {
                            "invalid continuation byte"
                        };
                        return Err(decode_error(&buf, ok, ok + n, alasan));
                    }
                }
            }
        }
    }
}

/// Port of `baca` (`core/ingatan.py:36`).
pub fn baca(path: String) -> Result<Value, String> {
    if path.is_empty() || !Path::new(&path).is_file() {
        return Ok(Value::Object(Map::new()));
    }
    let bytes = std::fs::read(&path).map_err(|e| match e.kind() {
        std::io::ErrorKind::PermissionDenied => format!("PermissionError: {e}"),
        std::io::ErrorKind::NotFound => format!("FileNotFoundError: {e}"),
        _ => format!("OSError: {e}"),
    })?;
    let teks = decode_utf8_sig(&bytes)?;
    let teks = teks.as_str();

    // akhir: (kode, sumber kecil, kind) -> baris, urutan sisip pertama dijaga.
    let mut akhir: Vec<((String, String, String), Baris)> = Vec::new();
    for r in dict_reader(teks)? {
        let kode = py_strip(get_str(&r, "kode")).to_string();
        let src = py_strip(get_str(&r, "sumber"))
            .trim_matches('\\')
            .to_string();
        if kode.is_empty() || src.is_empty() || py_strip(get_str(&r, "tujuan")).is_empty() {
            continue;
        }
        let kind = py_strip(get_str(&r, "kind")).to_string();
        let kunci = (kode, src.to_lowercase(), kind);
        let mut baris = r;
        set(&mut baris, Some("sumber".into()), Value::String(src));
        match akhir.iter_mut().find(|(k, _)| *k == kunci) {
            Some(slot) => slot.1 = baris,
            None => akhir.push((kunci, baris)),
        }
    }
    let mut out: Vec<(String, Vec<Value>)> = Vec::new();
    for ((kode, _, _), r) in akhir {
        let v = ke_value(r);
        match out.iter_mut().find(|(k, _)| *k == kode) {
            Some(slot) => slot.1.push(v),
            None => out.push((kode, vec![v])),
        }
    }
    Ok(ke_value(
        out.into_iter()
            .map(|(k, v)| (Some(k), Value::Array(v)))
            .collect(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(t: &str) -> Vec<Vec<String>> {
        let mut r = pecah_baris(t).into_iter();
        let mut out = Vec::new();
        while let Some(x) = next_record(&mut r).unwrap() {
            out.push(x);
        }
        out
    }

    #[test]
    fn csv_seperti_python() {
        assert_eq!(rows("\"ab\"cd,e\n"), vec![vec!["abcd", "e"]]);
        assert_eq!(rows("\"a\nb"), vec![vec!["a\nb"]]);
        assert_eq!(
            rows("a\rb\r\n\r\nc"),
            vec![vec!["a"], vec!["b"], vec![], vec!["c"]]
        );
        assert_eq!(rows("x\"y\",z\n"), vec![vec!["x\"y\"", "z"]]);
        assert_eq!(rows(" \"a\",b\n"), vec![vec![" \"a\"", "b"]]);
    }

    #[test]
    fn nul_ditolak() {
        let mut r = pecah_baris("a,\0b\n").into_iter();
        assert!(next_record(&mut r).unwrap_err().starts_with("csv.Error"));
    }

    #[test]
    fn path_kosong_atau_tidak_ada() {
        assert_eq!(baca(String::new()).unwrap(), Value::Object(Map::new()));
        assert_eq!(
            baca("Z:\\tidak\\ada.csv".into()).unwrap(),
            Value::Object(Map::new())
        );
    }
}

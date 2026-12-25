//! Perilaku bawaan Python yang dipakai banyak modul: strip, csv (baca + tulis), utf-8-sig, json.
//! Csv reader disalin dari `rust/ingatan-rs/src/port.rs` (lulus gate, 246 kasus).

use std::collections::HashMap;

/// Python `str.isspace()`.
pub fn py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// Python `str.strip()`.
pub fn strip(s: &str) -> &str {
    s.trim_matches(py_space)
}

/// Python `s.split()` tanpa argumen.
pub fn split_ws(s: &str) -> Vec<&str> {
    s.split(py_space).filter(|x| !x.is_empty()).collect()
}

/// Python `" ".join(s.split())`.
pub fn rapikan_spasi(s: &str) -> String {
    split_ws(s).join(" ")
}

/// Python `s[:n]` (code point).
pub fn awal(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// Python `len(s)` (code point).
pub fn plen(s: &str) -> usize {
    s.chars().count()
}

/// `os.path.basename` (ntpath) untuk path relatif tanpa drive.
pub fn basename(p: &str) -> &str {
    p.rsplit(['\\', '/']).next().unwrap_or(p)
}

/// `os.path.dirname` (ntpath) untuk path relatif tanpa drive.
pub fn dirname(p: &str) -> &str {
    match p.rfind(['\\', '/']) {
        Some(i) => {
            let h = &p[..i + 1];
            let t = h.trim_end_matches(['\\', '/']);
            if t.is_empty() { h } else { t }
        }
        None => "",
    }
}

/// `os.path.join(a, b)` sederhana (b relatif).
pub fn join(a: &str, b: &str) -> String {
    if a.is_empty() {
        return b.to_string();
    }
    if a.ends_with(['\\', '/']) {
        format!("{a}{b}")
    } else {
        format!("{a}\\{b}")
    }
}

// ------------------------------------------------------------------ csv baca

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

struct Parse {
    state: State,
    field: String,
    field_len: usize,
    fields: Vec<String>,
}

const FIELD_LIMIT: usize = 131_072;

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
            (EatCrnl, _) => {
                return Err("csv.Error: new-line character seen in unquoted field".into());
            }
            (_, Some(ch)) => {
                self.add(ch)?;
                InField
            }
            (s, None) => s,
        };
        Ok(())
    }
}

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

/// Semua record (`csv.reader`).
pub fn csv_rows(teks: &str) -> Result<Vec<Vec<String>>, String> {
    let mut r = pecah_baris(teks).into_iter();
    let mut out = Vec::new();
    while let Some(x) = next_record(&mut r)? {
        out.push(x);
    }
    Ok(out)
}

/// Baris `csv.DictReader`: nilai `None` (restval) = kunci tidak ada di map.
pub type DictRow = HashMap<String, String>;

/// `csv.DictReader` (baris kosong dilewati, kolom kurang = None, kolom lebih diabaikan).
pub fn dict_reader(teks: &str) -> Result<Vec<DictRow>, String> {
    let mut r = pecah_baris(teks).into_iter();
    let Some(nama) = next_record(&mut r)? else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    while let Some(row) = next_record(&mut r)? {
        if row.is_empty() {
            continue;
        }
        let mut d = DictRow::new();
        for (k, v) in nama.iter().zip(row.iter()) {
            d.insert(k.clone(), v.clone());
        }
        out.push(d);
    }
    Ok(out)
}

/// Baca file seperti `open(encoding="utf-8-sig")`.
pub fn baca_utf8_sig(path: &str) -> Result<String, String> {
    let b = std::fs::read(path).map_err(|e| e.to_string())?;
    let b = b.strip_prefix(b"\xef\xbb\xbf".as_slice()).unwrap_or(&b);
    String::from_utf8(b.to_vec()).map_err(|e| format!("UnicodeDecodeError: {e}"))
}

// ------------------------------------------------------------------ csv tulis

/// Satu baris `csv.writer` (dialek excel, QUOTE_MINIMAL, akhir baris `\r\n`).
pub fn csv_line(fields: &[String]) -> String {
    let mut out = String::new();
    for (i, f) in fields.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let perlu = f.contains([',', '"', '\r', '\n']) || (fields.len() == 1 && f.is_empty());
        if perlu {
            out.push('"');
            out.push_str(&f.replace('"', "\"\""));
            out.push('"');
        } else {
            out.push_str(f);
        }
    }
    out.push_str("\r\n");
    out
}

/// Tambah baris ke csv seperti `open(p, "a", newline="", encoding="utf-8-sig" if baru else "utf-8")`.
pub fn csv_append(
    path: &str,
    header: Option<&[String]>,
    rows: &[Vec<String>],
) -> std::io::Result<()> {
    use std::io::Write;
    let baru = !std::path::Path::new(path).exists();
    let mut s = String::new();
    if baru {
        s.push('\u{feff}');
        if let Some(h) = header {
            s.push_str(&csv_line(h));
        }
    }
    for r in rows {
        s.push_str(&csv_line(r));
    }
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    f.write_all(s.as_bytes())
}

/// Tulis file lewat `.tmp` lalu ganti (seperti `os.replace`).
pub fn tulis_atomik(path: &str, isi: &str) -> std::io::Result<()> {
    if let Some(d) = std::path::Path::new(path).parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = format!("{path}.tmp");
    std::fs::write(&tmp, isi)?;
    std::fs::rename(&tmp, path)
}

/// `json.dumps(v, ensure_ascii=False[, indent])` dengan pemisah Python.
pub fn json_python(v: &serde_json::Value, indent: Option<usize>) -> String {
    fn tulis(v: &serde_json::Value, ind: Option<usize>, lvl: usize, out: &mut String) {
        use serde_json::Value;
        let nl = |out: &mut String, l: usize| {
            if let Some(n) = ind {
                out.push('\n');
                out.push_str(&" ".repeat(n * l));
            }
        };
        let sep = if ind.is_some() { "," } else { ", " };
        match v {
            Value::Array(a) if a.is_empty() => out.push_str("[]"),
            Value::Object(o) if o.is_empty() => out.push_str("{}"),
            Value::Array(a) => {
                out.push('[');
                for (i, x) in a.iter().enumerate() {
                    if i > 0 {
                        out.push_str(sep);
                    }
                    nl(out, lvl + 1);
                    tulis(x, ind, lvl + 1, out);
                }
                nl(out, lvl);
                out.push(']');
            }
            Value::Object(o) => {
                out.push('{');
                for (i, (k, x)) in o.iter().enumerate() {
                    if i > 0 {
                        out.push_str(sep);
                    }
                    nl(out, lvl + 1);
                    out.push_str(&serde_json::to_string(k).unwrap_or_default());
                    out.push_str(": ");
                    tulis(x, ind, lvl + 1, out);
                }
                nl(out, lvl);
                out.push('}');
            }
            x => out.push_str(&serde_json::to_string(x).unwrap_or_default()),
        }
    }
    let mut s = String::new();
    tulis(v, indent, 0, &mut s);
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_dasar() {
        assert_eq!(csv_rows("\"ab\"cd,e\n").unwrap(), vec![vec!["abcd", "e"]]);
        assert_eq!(csv_line(&["a,b".into(), "c".into()]), "\"a,b\",c\r\n");
    }

    #[test]
    fn path() {
        assert_eq!(dirname("a\\b\\c"), "a\\b");
        assert_eq!(dirname("a"), "");
        assert_eq!(basename("a\\b"), "b");
    }

    #[test]
    fn json_gaya_python() {
        let v = serde_json::json!({"a": [1, "x"], "b": {}});
        assert_eq!(json_python(&v, None), r#"{"a": [1, "x"], "b": {}}"#);
        assert_eq!(
            json_python(&v, Some(2)),
            "{\n  \"a\": [\n    1,\n    \"x\"\n  ],\n  \"b\": {}\n}"
        );
    }
}

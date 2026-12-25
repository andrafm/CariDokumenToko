//! Port `core/g_index.py`: indeks struktur folder G (BACA SAJA).

use crate::pyutil::{basename, dirname, json_python, tulis_atomik};
use chrono::NaiveDateTime;
use indexmap::IndexMap;
use serde_json::Value;

const ABAIKAN_FILE: [&str; 2] = ["desktop.ini", "thumbs.db"];

#[derive(Clone, Debug, Default)]
pub struct Node {
    pub rel: String,
    pub dirs: Vec<String>,
    pub files: Vec<String>,
}

impl Node {
    pub fn name(&self) -> &str {
        basename(&self.rel)
    }
}

pub fn join(rel: &str, name: &str) -> String {
    if rel.is_empty() {
        name.to_string()
    } else {
        format!("{rel}\\{name}")
    }
}

#[derive(Clone, Debug, Default)]
pub struct GIndex {
    pub base: String,
    pub nodes: IndexMap<String, Node>,
    pub errors: Vec<String>,
    pub scanned_at: Option<NaiveDateTime>,
}

/// `datetime.isoformat()` Python (mikrodetik hanya bila bukan nol).
pub fn iso(t: &NaiveDateTime) -> String {
    if t.and_utc().timestamp_subsec_micros() == 0 {
        t.format("%Y-%m-%dT%H:%M:%S").to_string()
    } else {
        t.format("%Y-%m-%dT%H:%M:%S%.6f").to_string()
    }
}

pub fn dari_iso(s: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f")
        .or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S"))
        .ok()
}

fn urut_lower(v: &mut [String]) {
    v.sort_by_cached_key(|s| s.to_lowercase());
}

impl GIndex {
    pub fn new(base: &str) -> Self {
        GIndex {
            base: base.to_string(),
            ..Default::default()
        }
    }

    pub fn scan(mut self) -> Result<Self, String> {
        if !std::path::Path::new(&self.base).is_dir() {
            return Err(format!(
                "FileNotFoundError: Folder G tidak bisa dibuka: {}",
                self.base
            ));
        }
        let mut nodes = IndexMap::new();
        let mut errors = Vec::new();
        let mut stack = vec![String::new()];
        while let Some(rel) = stack.pop() {
            let full = if rel.is_empty() {
                self.base.clone()
            } else {
                crate::pyutil::join(&self.base, &rel)
            };
            let (mut dirs, mut files) = (Vec::new(), Vec::new());
            match std::fs::read_dir(&full) {
                Ok(it) => {
                    for e in it {
                        let e = match e {
                            Ok(e) => e,
                            Err(ex) => {
                                errors.push(format!("{rel}: {ex}"));
                                break;
                            }
                        };
                        let name = e.file_name().to_string_lossy().into_owned();
                        match e.file_type() {
                            Ok(t) if t.is_dir() && !t.is_symlink() => dirs.push(name),
                            Ok(_) => {
                                if !ABAIKAN_FILE.contains(&name.to_lowercase().as_str()) {
                                    files.push(name)
                                }
                            }
                            Err(ex) => errors.push(format!("{}: {ex}", join(&rel, &name))),
                        }
                    }
                }
                Err(ex) => errors.push(format!("{rel}: {ex}")),
            }
            urut_lower(&mut dirs);
            urut_lower(&mut files);
            stack.extend(dirs.iter().map(|d| join(&rel, d)));
            nodes.insert(rel.to_lowercase(), Node { rel, dirs, files });
        }
        self.nodes = nodes;
        self.errors = errors;
        self.scanned_at = Some(chrono::Local::now().naive_local());
        Ok(self)
    }

    pub fn save(&self, path: &str) -> std::io::Result<()> {
        let nodes: Vec<Value> = self
            .nodes
            .values()
            .map(|n| serde_json::json!([n.rel, n.dirs, n.files]))
            .collect();
        let data = serde_json::json!({
            "base": self.base,
            "scanned_at": self.scanned_at.as_ref().map(iso),
            "nodes": nodes,
        });
        tulis_atomik(path, &json_python(&data, None))
    }

    pub fn load(path: &str, base: &str) -> Option<GIndex> {
        let teks = std::fs::read_to_string(path).ok()?;
        let data: Value = serde_json::from_str(&teks).ok()?;
        if data
            .get("base")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_lowercase()
            != base.to_lowercase()
        {
            return None;
        }
        let mut g = GIndex::new(base);
        for n in data.get("nodes")?.as_array()? {
            let a = n.as_array()?;
            let teks_list = |v: &Value| -> Vec<String> {
                v.as_array()
                    .map(|x| {
                        x.iter()
                            .filter_map(|s| s.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default()
            };
            let rel = a.first()?.as_str()?.to_string();
            g.nodes.insert(
                rel.to_lowercase(),
                Node {
                    rel,
                    dirs: teks_list(a.get(1)?),
                    files: teks_list(a.get(2)?),
                },
            );
        }
        g.scanned_at = data
            .get("scanned_at")
            .and_then(Value::as_str)
            .and_then(dari_iso);
        Some(g)
    }

    pub fn load_or_scan(
        base: &str,
        cache_path: Option<&str>,
        max_umur_jam: f64,
    ) -> Result<GIndex, String> {
        if let Some(c) = cache_path
            && let Some(g) = GIndex::load(c, base)
            && let Some(t) = g.scanned_at
        {
            let umur = (chrono::Local::now().naive_local() - t).num_milliseconds() as f64 / 1000.0;
            if umur < max_umur_jam * 3600.0 {
                return Ok(g);
            }
        }
        let g = GIndex::new(base).scan()?;
        if let Some(c) = cache_path {
            let _ = g.save(c);
        }
        Ok(g)
    }

    pub fn get(&self, rel: &str) -> Option<&Node> {
        self.nodes.get(&rel.trim_matches('\\').to_lowercase())
    }

    /// "dir", "file" atau None.
    pub fn jenis(&self, rel: &str) -> Option<&'static str> {
        let rel = rel.trim_matches('\\');
        if self.nodes.contains_key(&rel.to_lowercase()) {
            return Some("dir");
        }
        let parent = self.get(dirname(rel))?;
        let nama = basename(rel).to_lowercase();
        if parent.files.iter().any(|f| f.to_lowercase() == nama) {
            Some("file")
        } else {
            None
        }
    }

    pub fn children(&self, rel: &str) -> Vec<&Node> {
        match self.get(rel) {
            Some(n) => n
                .dirs
                .iter()
                .filter_map(|d| self.get(&join(&n.rel, d)))
                .collect(),
            None => Vec::new(),
        }
    }

    pub fn files_recursive(&self, rel: &str) -> Vec<String> {
        let Some(n) = self.get(rel) else {
            return Vec::new();
        };
        let mut out: Vec<String> = n.files.iter().map(|f| join(&n.rel, f)).collect();
        for c in self.children(&n.rel) {
            out.extend(self.files_recursive(&c.rel));
        }
        out
    }

    pub fn full(&self, rel: &str) -> String {
        crate::pyutil::join(&self.base, rel)
    }
}

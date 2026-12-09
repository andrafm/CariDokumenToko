"""Indeks struktur folder G (BACA SAJA, tidak mengubah apa pun di G).

Scan penuh sekitar 7 detik. Hasil bisa disimpan ke cache supaya aplikasi cepat dibuka.
"""
from __future__ import annotations

import datetime as dt
import json
import os
from dataclasses import dataclass, field

ABAIKAN_FILE = {"desktop.ini", "thumbs.db"}


@dataclass
class Node:
    rel: str                       # path relatif dari basis G ("" = basis)
    dirs: list[str] = field(default_factory=list)
    files: list[str] = field(default_factory=list)

    @property
    def name(self) -> str:
        return os.path.basename(self.rel)


def join(rel: str, name: str) -> str:
    return f"{rel}\\{name}" if rel else name


class GIndex:
    def __init__(self, base: str):
        self.base = base
        self.nodes: dict[str, Node] = {}
        self.errors: list[str] = []
        self.scanned_at: dt.datetime | None = None

    # ---------- scan / cache ----------
    def scan(self) -> "GIndex":
        if not os.path.isdir(self.base):
            raise FileNotFoundError(f"Folder G tidak bisa dibuka: {self.base}")
        nodes: dict[str, Node] = {}
        errors: list[str] = []
        stack = [""]
        while stack:
            rel = stack.pop()
            full = os.path.join(self.base, rel) if rel else self.base
            dirs, files = [], []
            try:
                with os.scandir(full) as it:
                    for e in it:
                        try:
                            if e.is_dir(follow_symlinks=False):
                                dirs.append(e.name)
                            elif e.name.lower() not in ABAIKAN_FILE:
                                files.append(e.name)
                        except OSError as ex:
                            errors.append(f"{join(rel, e.name)}: {ex}")
            except OSError as ex:
                errors.append(f"{rel}: {ex}")
            dirs.sort(key=str.lower)
            files.sort(key=str.lower)
            nodes[rel.lower()] = Node(rel, dirs, files)
            stack.extend(join(rel, d) for d in dirs)
        self.nodes, self.errors = nodes, errors
        self.scanned_at = dt.datetime.now()
        return self

    def save(self, path: str):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        data = {"base": self.base,
                "scanned_at": self.scanned_at.isoformat() if self.scanned_at else None,
                "nodes": [[n.rel, n.dirs, n.files] for n in self.nodes.values()]}
        tmp = path + ".tmp"
        with open(tmp, "w", encoding="utf-8") as f:
            json.dump(data, f, ensure_ascii=False)
        os.replace(tmp, path)

    @classmethod
    def load(cls, path: str, base: str) -> "GIndex | None":
        try:
            with open(path, encoding="utf-8") as f:
                data = json.load(f)
        except (OSError, ValueError):
            return None
        if data.get("base", "").lower() != base.lower():
            return None
        g = cls(base)
        g.nodes = {r.lower(): Node(r, d, fl) for r, d, fl in data["nodes"]}
        if data.get("scanned_at"):
            g.scanned_at = dt.datetime.fromisoformat(data["scanned_at"])
        return g

    @classmethod
    def load_or_scan(cls, base: str, cache_path: str | None = None, max_umur_jam: float = 12) -> "GIndex":
        if cache_path:
            g = cls.load(cache_path, base)
            if g and g.scanned_at and (dt.datetime.now() - g.scanned_at).total_seconds() < max_umur_jam * 3600:
                return g
        g = cls(base).scan()
        if cache_path:
            g.save(cache_path)
        return g

    # ---------- akses ----------
    def get(self, rel: str) -> Node | None:
        return self.nodes.get(rel.strip("\\").lower())

    def jenis(self, rel: str) -> str | None:
        """'dir', 'file' atau None (tidak ada)."""
        rel = rel.strip("\\")
        if rel.lower() in self.nodes:
            return "dir"
        parent = self.get(os.path.dirname(rel))
        if parent and os.path.basename(rel).lower() in {f.lower() for f in parent.files}:
            return "file"
        return None

    def children(self, rel: str) -> list[Node]:
        n = self.get(rel)
        if not n:
            return []
        return [c for c in (self.get(join(n.rel, d)) for d in n.dirs) if c]

    def files_recursive(self, rel: str) -> list[str]:
        n = self.get(rel)
        if not n:
            return []
        out = [join(n.rel, f) for f in n.files]
        for c in self.children(n.rel):
            out.extend(self.files_recursive(c.rel))
        return out

    def full(self, rel: str) -> str:
        return os.path.join(self.base, rel)

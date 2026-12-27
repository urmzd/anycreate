"""Shared parts of the montage tools: frame folders, and the film as anycreate reads it."""

from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
import sys
from functools import lru_cache
from pathlib import Path

PICTURES = {".jpg", ".jpeg", ".png"}


def fail(message: str) -> None:
    sys.exit(f"{Path(sys.argv[0]).name}: {message}")


def natural(path: Path) -> list:
    return [int(part) if part.isdigit() else part for part in re.split(r"(\d+)", path.name)]


@lru_cache(maxsize=None)
def frames(folder: str) -> tuple[str, ...]:
    """The pictures of one clip, in order. Frame numbers start at 1."""
    where = Path(folder)
    if not where.is_dir():
        fail(f"no folder {folder}")
    found = sorted((p for p in where.iterdir() if p.suffix.lower() in PICTURES), key=natural)
    if not found:
        fail(f"no pictures in {folder}")
    return tuple(map(str, found))


class Film:
    """A film script: its shots in playing order, and its contacts."""

    def __init__(self, path: str | Path):
        program = os.environ.get("ANYCREATE") or shutil.which("anycreate")
        if not program:
            fail("anycreate is not installed. See https://github.com/urmzd/anycreate")
        out = subprocess.run([program, "check", str(path), "--format", "json"], capture_output=True, text=True).stdout
        try:
            raw = json.loads(out)
        except json.JSONDecodeError:
            fail(f"anycreate cannot check {path}")
        if "layers" not in raw:
            error = raw.get("error", {})
            fail(f"{error.get('file') or path} line {error.get('line')}: {error.get('message')}")
        self.fps, self.end, self.problems = raw["fps"], raw["duration"], raw["problems"]
        self.width, self.height = raw["size"]
        self.contacts = [mark["at"] for mark in raw["markers"] if mark["name"].lower().startswith("contact")]
        self.pictures = [layer for layer in raw["layers"] if layer["on"] and layer["kind"] in ("video", "image")]
        # A cut-out is the same moment of the same clip again, over something else. It is one shot.
        self.shots, seen = [], set()
        for layer in sorted((layer for layer in self.pictures if layer.get("clip")), key=lambda layer: layer["at"]):
            key = (layer["clip"]["file"], round(layer["at"], 3), round(layer["clip"]["from"], 2))
            if key not in seen:
                seen.add(key)
                self.shots.append(layer)

    def inside(self, shot: dict) -> list[float]:
        """The contacts that a shot shows."""
        return [t for t in self.contacts if shot["at"] - 1e-3 <= t < shot["to"]]

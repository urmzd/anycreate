# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy"]
# ///
"""check.py: test a film script, and the film made from it, before a person sees it.

  check.py film.js                                      gaps, short clips, clips used twice
  check.py film.js --hits hits.json                     how far each contact is from a drum
  check.py film.js --film preview.mp4                   flashes in one second (limit 3)

A contact is a marker: marker(1.75, 'contact'). The hits must be measured on the
film's own sound, so that both use the same clock.
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
from pathlib import Path

import numpy as np
from montage import Film


def seconds(file: str) -> float | None:
    """How long a clip is. Numbered pictures have no answer."""
    if "%" in file:
        return None
    command = ["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "default=nw=1:nk=1", file]
    try:
        return float(subprocess.run(command, capture_output=True, text=True).stdout)
    except ValueError:
        return None


def structure(film: Film, beside: Path) -> tuple[list[str], list[str]]:
    """What is wrong, and what is only good to know."""
    problems, notes, frame = [str(problem) for problem in film.problems], [], 1 / film.fps
    covered = 0.0
    for layer in sorted(film.pictures, key=lambda layer: layer["at"]) + [{"at": film.end, "to": film.end}]:
        gap = layer["at"] - covered
        if gap > 3.5 * frame:
            notes.append(f"no clip from {covered:.2f} to {layer['at']:.2f}")
        elif gap > 0.5 * frame:
            problems.append(f"a gap of {round(gap / frame)} frames at {covered:.2f}")
        covered = max(covered, layer["to"])
    for shot in film.shots:
        length = seconds(str(beside / shot["clip"]["file"]))
        if length and (shot["clip"]["to"] > length + frame or shot["clip"]["from"] < -frame):
            span = f"{shot['clip']['from']:.2f} to {shot['clip']['to']:.2f}"
            problems.append(f"line {shot['line']}: {shot['name']} needs second {span}, but the clip has {length:.2f} s")
    for i, shot in enumerate(film.shots):
        for other in film.shots[i + 1 :]:
            a, b = shot["clip"], other["clip"]
            apart = other["at"] >= shot["to"] - frame / 2
            if a["file"] == b["file"] and apart and min(a["to"], b["to"]) - max(a["from"], b["from"]) > 2 * frame:
                problems.append(f"line {other['line']}: {other['name']} shows a moment that line {shot['line']} already used")
    for contact in film.contacts:
        if not any(film.inside(shot) and contact in film.inside(shot) for shot in film.shots):
            problems.append(f"the contact at {contact:.2f} is not in a clip")
    return problems, notes


def contacts(film: Film, file: str, least: float) -> list[str]:
    with open(file) as handle:
        hits = [hit for hit in json.load(handle) if hit["strength"] >= least]
    if not film.contacts:
        return ["the film has no marker(second, 'contact')"]
    late, lines = 0, []
    for contact in film.contacts:
        shown = round(contact * film.fps) / film.fps
        near = min(hits, key=lambda hit: abs(hit["t"] - shown), default=None)
        if near is None:
            return ["no strong hits in the file"]
        away = shown - near["t"]
        late += abs(away) > 1 / film.fps
        name = next((shot["name"] for shot in film.shots if contact in film.inside(shot)), "")
        mark = "" if abs(away) <= 1 / film.fps else "   <- more than one frame"
        lines.append(f"  {contact:7.2f} s  {name[:16]:16} {near['kind']:5} {away * 1000:+5.0f} ms{mark}")
    print("contacts against the drums:", *lines, sep="\n")
    return [f"{late} of {len(lines)} contacts are more than one frame from a drum"] if late else []


def flashes(film: str, fps: float) -> list[str]:
    """Count large swings in brightness, up and back, in any one second."""
    wide, high = 18, 32
    raw = subprocess.run(
        ["ffmpeg", "-nostdin", "-v", "error", "-i", film, "-an", "-vf", f"scale={wide}:{high}:flags=area",
         "-pix_fmt", "gray", "-f", "rawvideo", "-"],
        capture_output=True, check=True,
    ).stdout
    light = (np.frombuffer(raw, np.uint8).reshape(-1, high, wide) / 255.0) ** 2.2
    change = np.diff(light, axis=0)
    up, down = (change > 0.10).mean((1, 2)) > 0.25, (change < -0.10).mean((1, 2)) > 0.25
    swings, last = [], 0
    for i, way in enumerate(np.where(up, 1, np.where(down, -1, 0))):
        if way and way != last:
            swings.append(i)
            last = way
    swings = np.array(swings)
    rate = round(fps)
    worst = max(((int(((swings >= i) & (swings < i + rate)).sum() // 2), i / rate) for i in swings), default=(0, 0))
    print(f"most flashes in one second: {worst[0]}, near {worst[1]:.1f} s")
    return [f"{worst[0]} flashes in one second near {worst[1]:.1f} s. The safe limit is 3"] if worst[0] > 3 else []


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("script", help="the film script, for example film.js")
    parser.add_argument("--hits", help="hits.json from hear.py, measured on the film's sound")
    parser.add_argument("--least", type=float, default=0.5, help="weakest drum that counts (0 to 1)")
    parser.add_argument("--film", help="the rendered film")
    args = parser.parse_args()
    film = Film(args.script)
    problems, notes = structure(film, Path(args.script).resolve().parent)
    if args.hits:
        problems += contacts(film, args.hits, args.least)
    if args.film:
        problems += flashes(args.film, film.fps)
    print(f"{len(film.shots)} shots, {len(film.contacts)} contacts, {film.end:.1f} s")
    for note in notes:
        print("note:", note)
    for problem in problems:
        print("PROBLEM:", problem)
    if problems:
        sys.exit(1)
    print("no problems found")


if __name__ == "__main__":
    main()

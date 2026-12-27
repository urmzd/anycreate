# /// script
# requires-python = ">=3.10,<3.13"
# dependencies = ["numpy", "scipy", "torch<2.9", "torchaudio<2.9"]
# ///
"""align.py: the start of each word, when you already know the words.

  uv run align.py stems/scene/vocals.wav --text "not a chance" -o words.json
  uv run align.py stems/scene/vocals.wav --from 12.5 --to 16 --text "not a chance" --look marks.png

It fits the text to the voice, then moves each word to the moment when the voice rises.
On made-up voices half the words were within 0.002 s, and the worst was 0.045 s off.
Use the voice alone, from stems.py.
Give the span that holds the line, with a little room on both sides. A low score means
that the words are not the ones that are said. Open the --look picture and check the marks.
The first run downloads the model (about 1.2 GB).
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import unicodedata
import warnings

import numpy as np
from scipy.signal import spectrogram
from transcribe import rises, snap

RATE = 16000


def plain(word: str) -> str:
    """The letters that the model knows."""
    letters = unicodedata.normalize("NFKD", word.lower()).encode("ascii", "ignore").decode()
    return re.sub(r"[^a-z']", "", letters)


def look(sound: np.ndarray, words: list[dict], start: float, out: str) -> None:
    """The voice as a picture, low sounds at the bottom, with a line at the start of each word."""
    wide, high, length = 1600, 420, len(sound) / RATE
    pitch, times, power = spectrogram(sound, RATE, nperseg=400, noverlap=320)
    loud = 10 * np.log10(power[pitch < 6000] + 1e-12)
    loud = np.clip((loud - loud.max() + 70) / 70, 0, 1)
    columns = np.abs(times[None] - (np.arange(wide)[:, None] + 0.5) / wide * length).argmin(1)
    rows = np.linspace(len(loud) - 1, 0, high).round().astype(int)
    picture = np.repeat((loud[rows][:, columns] * 255).astype(np.uint8)[..., None], 3, 2)
    for word in words:
        x = min(wide - 2, max(0, round((word["t"] - start) / length * wide)))
        picture[:, x : x + 2] = (255, 210, 0)
    subprocess.run(
        ["ffmpeg", "-nostdin", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{wide}x{high}",
         "-i", "pipe:0", "-frames:v", "1", out],
        input=picture.tobytes(), check=True,
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("audio", help="a clean voice, best from stems.py")
    parser.add_argument("--text", required=True, help="the words that are said, in order. Write numbers as words")
    parser.add_argument("--from", dest="start", type=float, default=0, help="start of the line, in seconds")
    parser.add_argument("--to", type=float, help="end of the line, in seconds")
    parser.add_argument("--reach", type=float, default=0.09, help="how far a word may move to the rise of the voice")
    parser.add_argument("-o", "--out", help="write the words as JSON")
    parser.add_argument("--look", help="write a picture of the voice with a mark at each word")
    args = parser.parse_args()
    words = [word for word in args.text.split() if plain(word)]
    if not words:
        sys.exit("align.py: --text has no words. Write numbers as words")
    warnings.filterwarnings("ignore", module="torchaudio")
    import torch
    from torchaudio.pipelines import MMS_FA

    span = ["-t", str(args.to - args.start)] if args.to else []
    raw = subprocess.run(
        ["ffmpeg", "-nostdin", "-v", "error", "-ss", str(args.start), *span, "-i", args.audio,
         "-ac", "1", "-ar", str(RATE), "-f", "f32le", "-"],
        capture_output=True, check=True,
    ).stdout
    sound = np.frombuffer(raw, np.float32).copy()
    sound = sound / max(0.01, np.abs(sound).max()) * 0.9
    model = MMS_FA.get_model(with_star=False)
    with torch.inference_mode():
        heard, _ = model(torch.from_numpy(sound)[None])
    try:
        spans = MMS_FA.get_aligner()(heard[0], MMS_FA.get_tokenizer()([plain(word) for word in words]))
    except RuntimeError:
        sys.exit("align.py: the span is too short for these words")
    step = len(sound) / RATE / heard.shape[1]
    # The model hears a word a little late. The voice itself shows the exact start.
    begins = snap(rises(sound.astype(float)), [letters[0].start * step for letters in spans], args.reach)
    found = [
        {
            "word": word,
            "t": round(args.start + begin, 3),
            "read": round(args.start + letters[0].start * step, 3),
            "end": round(args.start + letters[-1].end * step, 3),
            "score": round(float(np.mean([letter.score for letter in letters])), 2),
        }
        for word, letters, begin in zip(words, spans, begins)
    ]
    for word in found:
        mark = "   <- is this what is said?" if word["score"] < 0.5 else ""
        print(f"{word['t']:8.3f} s  read at {word['read']:8.3f}  {word['score']:.2f}  {word['word']}{mark}")
    if args.look:
        look(sound, found, args.start, args.look)
    if args.out:
        with open(args.out, "w") as file:
            json.dump(found, file, indent=1)


if __name__ == "__main__":
    main()

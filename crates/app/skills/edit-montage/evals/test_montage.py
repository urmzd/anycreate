"""Checks with made-up pictures and sounds. Needs ffmpeg, and anycreate on PATH or in ANYCREATE.

just skills
"""

import contextlib
import io
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace

import cv2
import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
import align  # noqa: E402
import check  # noqa: E402
import hear  # noqa: E402
import masks  # noqa: E402
import montage  # noqa: E402
import pick  # noqa: E402
import sheet  # noqa: E402
import transcribe  # noqa: E402


def quiet(job, *args):
    """Run something that prints, and return what it said."""
    said = io.StringIO()
    with contextlib.redirect_stdout(said), contextlib.redirect_stderr(io.StringIO()):
        job(*args)
    return said.getvalue()


def encode(pictures, out, rate=30):
    high, wide = pictures[0].shape[:2]
    command = ["ffmpeg", "-nostdin", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "gray", "-s", f"{wide}x{high}"]
    command += ["-r", str(rate), "-i", "-", "-c:v", "libx264", "-crf", "8", "-pix_fmt", "yuv420p", str(out)]
    subprocess.run(command, input=b"".join(p.tobytes() for p in pictures), check=True)


class Case(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.dir = Path(folder.name)
        montage.frames.cache_clear()

    def film(self, *lines):
        """A film script beside two clips of two seconds."""
        for name in ("a.mp4", "b.mp4"):
            encode([np.full((64, 36), 40 + i, np.uint8) for i in range(60)], self.dir / name)
        path = self.dir / "film.js"
        path.write_text("\n".join(["film({ size: [36, 64], fps: 30, duration: 2 });", *lines]))
        return montage.Film(path)

    def wrong(self, *lines):
        return " | ".join(check.structure(self.film(*lines), self.dir)[0])


class SoundTests(Case):
    def track(self, moments, make, seconds=4.0):
        rate, sound = hear.RATE, np.random.default_rng(1).normal(0, 0.0005, int(seconds * hear.RATE))
        for t in moments:
            part = make(np.arange(int(0.12 * rate)) / rate)
            i = int(t * rate)
            sound[i : i + len(part)] += part[: len(sound) - i]
        path = self.dir / "sound.wav"
        raw = ["ffmpeg", "-nostdin", "-v", "error", "-y", "-f", "f32le", "-ar", str(rate), "-ac", "1", "-i", "-", str(path)]
        subprocess.run(raw, input=sound.astype(np.float32).tobytes(), check=True)
        return str(path)

    def test_kicks_and_snares_are_found_within_ten_milliseconds(self):
        noise = np.random.default_rng(2).normal(0, 1, hear.RATE)
        both = {"kick": [0.5, 1.5, 2.5], "snare": [1.0, 2.0, 3.0]}
        make = {
            "kick": lambda u: 0.8 * np.sin(2 * np.pi * 62 * u) * np.exp(-u * 28),
            "snare": lambda u: 0.5 * noise[: len(u)] * np.exp(-u * 45),
        }
        for kind, moments in both.items():
            out = self.dir / "hits.json"
            quiet(hear.hits, SimpleNamespace(audio=self.track(moments, make[kind]), out=str(out)))
            found = [hit["t"] for hit in json.loads(out.read_text()) if hit["kind"] == kind and hit["strength"] > 0.5]
            self.assertEqual(len(found), len(moments), kind)
            for real, heard in zip(moments, found):
                self.assertAlmostEqual(real, heard, delta=0.010)

    def test_strikes_name_the_frame(self):
        noise = np.random.default_rng(3).normal(0, 1, hear.RATE)
        path = self.track([0.6, 1.4, 2.7], lambda u: 0.4 * noise[: len(u)] * np.exp(-u * 60))
        rows = quiet(hear.strikes, SimpleNamespace(clip=path, fps=30)).splitlines()[1:]
        self.assertEqual([int(row.split()[1]) for row in rows], [19, 43, 82])

    def test_words_keep_their_order_when_two_want_one_moment(self):
        rise = np.zeros(2000)
        rise[1000] = 1
        moved = transcribe.snap(rise, [0.95, 1.05], 0.1)
        self.assertLess(moved[0], moved[1])
        self.assertAlmostEqual(moved[0], 1.0, places=2)


    def test_the_marks_stand_where_the_sounds_start(self):
        moments, rate = [0.5, 1.7, 3.4], align.RATE
        sound = np.random.default_rng(4).normal(0, 1e-4, 4 * rate).astype(np.float32)
        for t in moments:
            i = int(t * rate)
            sound[i : i + rate // 5] += 0.5 * np.sin(2 * np.pi * 900 * np.arange(rate // 5) / rate)
        align.look(sound, [{"t": 10 + t} for t in moments], 10, str(self.dir / "marks.png"))
        picture = cv2.imread(str(self.dir / "marks.png")).astype(int)
        marks = np.where((picture[:, :, 2] - picture[:, :, 0]).mean(0) > 200)[0][::2]
        band = picture[350:365, :, 0].mean(0)  # 900 Hz
        starts = [x for x in range(3, 1600) if band[x] > 90 and band[x - 3 : x].max() <= 90 and x not in marks + 2]
        self.assertEqual(len(marks), 3)
        for mark, t in zip(marks, moments):
            self.assertAlmostEqual(mark, t / 4 * 1600, delta=1)
            self.assertTrue(any(abs(mark - x) <= 8 for x in starts), (mark, starts))


class CheckTests(Case):
    def test_problems_in_the_film_name_the_line(self):
        said = self.wrong(
            "video('a.mp4', { to: 0.9 });",
            "video('b.mp4', { name: 'Late', at: 1, to: 1.5, start: 1.8 });",
            "video('a.mp4', { name: 'Again', at: 1.5, start: 0.3 });",
        )
        self.assertIn("a gap of 3 frames at 0.90", said)
        self.assertIn("line 3: Late needs second 1.80 to 2.27, but the clip has 2.00 s", said)
        self.assertIn("line 4: Again shows a moment that line 2 already used", said)

    def test_a_clean_film_has_no_problems_and_black_is_only_a_note(self):
        film = self.film("video('a.mp4', { to: 1 });", "video('b.mp4', { at: 1.5, start: 1 });", "marker(1.6, 'contact');")
        problems, notes = check.structure(film, self.dir)
        self.assertEqual((problems, notes), ([], ["no clip from 1.00 to 1.50"]))

    def test_a_cut_out_is_the_same_shot(self):
        film = self.film(
            "video('a.mp4');", "solid({ color: '#ff0000' });", "video('a.mp4', { mask: { video: 'b.mp4' } });"
        )
        self.assertEqual(len(film.shots), 1)
        self.assertEqual(check.structure(film, self.dir)[0], [])

    def test_a_contact_must_be_in_a_clip_and_on_a_drum(self):
        self.assertIn("the contact at 1.50 is not in a clip", self.wrong("video('a.mp4', { to: 1 });", "marker(1.5, 'contact');"))
        hits = self.dir / "hits.json"
        hits.write_text(json.dumps([{"t": 0.5, "strength": 1, "kind": "snare"}]))
        for second, problems in ((0.52, 0), (0.6, 1)):
            film = self.film("video('a.mp4');", f"marker({second}, 'contact');")
            with contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(len(check.contacts(film, str(hits), 0.5)), problems)

    def test_a_strobe_is_refused_and_a_fade_is_not(self):
        dark, light = np.full((64, 36), 20, np.uint8), np.full((64, 36), 235, np.uint8)
        encode([light if (i // 3) % 2 else dark for i in range(60)], self.dir / "strobe.mp4")
        encode([np.full((64, 36), 20 + 3 * i, np.uint8) for i in range(60)], self.dir / "fade.mp4")
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertTrue(check.flashes(str(self.dir / "strobe.mp4"), 30))
            self.assertEqual(check.flashes(str(self.dir / "fade.mp4"), 30), [])


class SheetTests(Case):
    def test_labels_tell_the_true_time(self):
        encode([np.full((64, 36), i * 2, np.uint8) for i in range(110)], self.dir / "count.mp4")
        seen = sheet.grab(str(self.dir / "count.mp4"), 1.0, 2.0, 2, 36)
        for k, picture in enumerate(seen[:4]):
            self.assertAlmostEqual(picture.mean() / 2, 30 + 15 * k, delta=1.5)


    def test_the_storyboard_has_a_picture_for_each_shot(self):
        script = self.film("video('a.mp4', { to: 1 });", "video('b.mp4', { at: 1 });")
        encode([np.full((64, 36), 200, np.uint8)] * 60, self.dir / "out.mp4")
        board = sheet.board(script, str(self.dir / "out.mp4"))
        self.assertGreater(board[60, 60].mean(), 180)
        self.assertGreater(board[60, 60 + 182].mean(), 180)


class PersonTests(Case):
    def test_an_old_tab_never_removes_an_answer(self):
        (self.dir / "a.mp4").write_bytes(b"x")
        (self.dir / "clips.json").write_text(json.dumps([{"id": i, "file": "a.mp4"} for i in ("one", "two")]))
        clips = pick.Clips(self.dir / "clips.json")
        clips.keep({"one": {"answer": "yes"}})
        clips.keep({"two": {"answer": "no"}, "stranger": {"answer": "yes"}})
        self.assertEqual(clips.answers(), {"one": {"answer": "yes"}, "two": {"answer": "no"}})

    def test_the_cut_out_keeps_one_body_without_holes(self):
        mask = np.zeros((400, 300), np.uint8)
        cv2.rectangle(mask, (80, 60), (220, 340), 255, -1)
        cv2.circle(mask, (150, 200), 9, 0, -1)
        cv2.rectangle(mask, (5, 5), (30, 40), 255, -1)
        out = masks.clean(mask, 1.6)
        self.assertGreater(out[200, 150], 250)
        self.assertEqual(out[20, 15], 0)


if __name__ == "__main__":
    unittest.main()

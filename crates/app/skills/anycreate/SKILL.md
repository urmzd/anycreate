---
name: anycreate
description: Make and edit films, motion graphics, titles, captions and still frames with code, using anycreate. A film is a short JavaScript file that a native engine draws and exports with sound. Use when the user wants to cut clips, add titles, captions, effects, colour, slow motion, masks or music, sync a picture to a song, make a reel or a video from data, or change a film.js file. Do NOT use to plan and cut a hype video, trailer or highlight reel from raw footage (use edit-montage), to build or share a pack of titles, effects or templates (use anycreate-packs), or to record a screen or a terminal (use anyshot).
metadata:
  title: anycreate
  category: media
---

# anycreate

A film is a list of layers in `film.js`. A later line covers an earlier one. Times are film seconds. Lengths are film pixels.

## Work in this loop

1. **Start.** `anycreate init` writes a film that needs no footage. `anycreate init --list` shows templates. `anycreate init --template basics/reel` starts from one.
2. **Read before you write.** `anycreate library` lists every function. `anycreate library video --format json` gives the options, defaults and limits of one. Do not guess an option name.
3. **Check.** `anycreate check film.js` runs the script and finds missing files. A mistake names its line and its fix.
4. **Look.** `anycreate frame film.js --at 1,2.5,4 -o look.png`, then open the pictures. A script that runs can still look wrong. Over MCP, the tool `look` returns the pictures.
5. **Export.** `anycreate render film.js -o out.mp4`. It measures frames, speed, loudness and peaks, and exits with 1 when a check fails.

The person can keep `anycreate film.js` open. The window loads each change that you save.

## Write it like this

```js
import { titleCard } from 'basics';

film({ size: [1080, 1920], fps: 30, duration: 8 });

const song = audio('song.wav', { name: 'Music', duck: 'Voice' });
audio('voice.wav', { name: 'Voice', at: 1 });
const hit = song.near(4);                                // a drum close to second 4

video('clip.mp4', { to: 6, time: ramp({ hit, frame: 1.3 }) });
adjustment({ to: hit, effects: look('mono') });          // black and white until the hit
adjustment([punch(hit), grade({ contrast: 1.1 }), grain(5)]);
titleCard('The title', { at: 6, label: 'Part one' });    // above the adjustments, so it never shakes
```

## What goes wrong

- **Call `film` first.** Parts of a pack read the size of the film.
- **An adjustment changes only the lines above it.** Put words after it when they must stay still.
- **`time` is a second of the clip, not a speed.** Use `ramp` for a hit and `curve` for a smooth path. `keys` stops at each key.
- **Land a hit on the start of a drum.** `song.hits()` and `song.near()` give the start. The loudest point is too late.
- **The clip needs a real frame on the hit.** For slow motion, `anycreate slow in.mp4 out.mov --factor 4`, then multiply the time by 4.
- **A clip is silent** unless you write `sound: true`.
- **Numbered pictures** are a clip too: `video('frames/%04d.jpg', { rate: 30 })`.
- **Words that need a font** must name one that is installed, or one that a pack brings. A missing font is a problem in `check`.

## Many films from one

A template says what it needs with `inputs({ ... })`.

```sh
anycreate render film.js --set title="Summer camp"
anycreate render film.js --data people.json -o "out/{name}.mp4"
```

## Rules

- Keep the script short. Make a function or import a file when you repeat yourself.
- Do not invent footage, names or facts. Ask for them, or leave a clear placeholder.
- Tell the person which frames you looked at. Sound can be measured, not heard: say so.

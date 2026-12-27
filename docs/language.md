# The film language

A film is a JavaScript file. It calls functions, and each call adds a layer. The script runs once, then the engine draws the result. This page explains the ideas. For every option and default, run `native-editor library` or `native-editor library video`.

## Order and time

- A later layer covers an earlier one.
- Every time is in film seconds, also inside a group.
- Every length is in film pixels, from the top left.
- `at` starts a layer. `to` ends it, or `for` gives its length. Without them the layer runs through the whole film.

## Values that move

Most options take a value, or something that changes over time.

| Write | You get |
|---|---|
| `opacity: 0.5` | One value |
| `opacity: keys([0, 0], [1, 1, 'out'])` | Keys. The third item is the ease into that key |
| `zoom: curve([0, 1], [2, 1.1], [4, 1.3])` | One smooth line through every key, never past them |
| `rotation: (t, layer) => layer.local * 90` | Your own function. `layer` has `at`, `to`, `local` and `progress` |

Eases: `linear`, `in`, `out`, `inOut` (the default), `back`, `spring`, `hold`, or a function.

The engine asks a function once for each frame. `Math.random` gives the same numbers on every run, so a film never changes by itself.

## Clips and speed

```js
video('clip.mp4', { start: 2, speed: 0.5 });                       // half speed, from second 2
video('clip.mp4', { speed: keys([0, 1], [2, 0.2, 'linear']) });    // slows down
video('clip.mp4', { time: curve([0, 0], [2, 1.3], [4, 1.6]) });    // film second, clip second
video('clip.mp4', { time: ramp({ hit: 2, frame: 1.3, speeds: [1.2, 0.2, 0.7] }) });
```

`ramp` keeps the frame of the hit exactly on the hit. The three speeds are before, on and after it.

A clip is silent unless you write `sound: true`. [Sound](sound.md) explains the rest.

## Beats

```js
const beat = beats({ bpm: 126, offset: 0.08 });
beat(8);          // the second of beat 8
beat.every(4);    // every fourth beat, as a list
beat.near(3.1);   // the closest beat
```

`offset` is the second of the first beat. Set it to the **start** of the drum, not to its loudest point. A song can also tell you where its drums are: see [Sound](sound.md).

## Effects

Put effects on one layer, or on an `adjustment` layer to change everything below it. They run in order.

```js
video('clip.mp4', { effects: [grade({ saturation: 0 })] });
adjustment([grade({ contrast: 1.1 }), vignette(0.4), grain(5)]);
```

Every effect has `amount`, from 0 to 1. Every effect also takes `at`, so it hits on a moment and dies away:

```js
const beat = beats({ bpm: 120 });
adjustment([punch({ at: beat.every(4), down: 6 }), twitch({ at: [2, 4], color: '#d4af37' })]);
```

`up` and `down` are the frames before and after a hit.

## Masks

```js
video('clip.mp4', { mask: { shape: 'ellipse', position: [540, 800], size: [600, 600], feather: 80 } });
video('clip.mp4', { mask: { video: 'clip.people.mp4' } });
```

The second line keeps only the people. Put a layer between the clip and its masked copy, and it appears behind them. [Clips](clips.md) shows how to make that file.

## Your own effect

```js
adjustment(shader(`
  fn effect(uv: vec2f) -> vec4f {
    return src(uv + vec2f(sin(uv.y * 20.0 + F.time) * P.wave, 0.0));
  }
`, { wave: keys([0, 0], [1, 0.02]) }));
```

`src(uv)` reads the picture. `F` has `time`, `local`, `frame` and `film` (the size). `P` has your options. The colours already hold their alpha.

## More than one file

A film can import other files and read JSON. Keep one style file for each brand and import it, as in [the example](../examples/title/film.js).

```js
import { title, finish } from './style.js';
const words = json('words.json');
```

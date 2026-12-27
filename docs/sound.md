# Sound

Every `audio` is one sound. All of them play together, in the window and in the export. For every option, run `native-editor library audio`.

```js
const song = audio('song.wav', { name: 'Music', start: 12, fadeIn: 0.5, fadeOut: 2 });
audio('voice.wav', { name: 'Voice', at: 3, gain: 2 });
video('clip.mp4', { sound: true });      // the clip also plays its own sound
```

`at` is a film second. `start` is a second of the file. `gain` is in decibels, so `-10` is about half as loud.

## Changes over time

`gain`, `pan` and the frequency of a filter can change, like any other value.

```js
audio('song.wav', { gain: keys([0, -30], [2, 0], [8, 0], [8.5, -12]) });
audio('song.wav', { effects: [lowpass(keys([0, 300], [4, 18000, 'in']))] });   // opens up before the drop
```

## Music under a voice

```js
audio('voice.wav', { name: 'Voice', at: 3, effects: [highpass(90), compress()] });
audio('song.wav', { name: 'Music', duck: { under: 'Voice', by: 10 } });
```

The music goes down just before the first word. It stays down through a breath, and comes back after the last word. `duck: 'Voice'` is the short form.

## Sound effects

They run in order, on one sound.

| Name | Use it to |
|---|---|
| `lowpass(800)` | Make a sound far away or under water |
| `highpass(90)` | Take the rumble out of a voice |
| `reverb({ mix: 0.25, size: 0.6 })` | Put a sound in a room |
| `echo({ time: 0.375, mix: 0.3 })` | Repeat a sound |
| `compress({ threshold: -20, ratio: 3 })` | Make a voice even |

## Let the picture follow the music

`audio` gives you the sound back. You can ask it questions. Every answer is in film seconds.

| Ask | Answer |
|---|---|
| `song.hits()` | Where something starts, such as a drum. Options: `from`, `to`, `strength` (0 to 1) and `apart` |
| `song.near(4)` | The start that is closest to second 4 |
| `song.level(t)` | How loud the song is, 0 to 1. `song.level(t, 'low')` hears only the drums and the bass |

```js
const song = audio('song.wav');
const drop = song.near(4);
adjustment(punch({ at: song.hits({ from: drop, strength: 0.6, apart: 0.4 }) }));
ellipse({ size: 400, scale: (t) => 0.8 + song.level(t, 'low') * 0.4 });
```

A hit is the **start** of the sound, not its loudest point. That is where a cut or a strike must land.

This finds clear drums well. In slow orchestral music it also finds other starts, so raise `strength`, or set the moments by hand with `beats` and `marker`. To see what it finds, run `native-editor listen song.wav`.

## Export

The export brings the whole mix to -14 LUFS and holds the peaks under -1 dB. Change the target with `film({ loudness: -16 })`.

```sh
native-editor sound --tracks -o mix.wav    # the mix, and one file for each sound
```

Each track starts at second 0 of the film, so the files line up in any other program. These files are not brought to -14 LUFS.

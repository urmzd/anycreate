<p align="center">
  <h1 align="center">native-editor</h1>
  <p align="center">
    Edit video, motion graphics, images and sound with code. A native Rust engine draws every change at once.
  </p>
</p>

<table align="center">
  <tr>
    <td align="center" width="33%"><a href="#start"><b>Start</b></a><br><sub>Open a first film</sub></td>
    <td align="center" width="33%"><a href="docs/language.md"><b>Language</b></a><br><sub>Layers, time, effects, masks</sub></td>
    <td align="center" width="33%"><a href="docs/sound.md"><b>Sound</b></a><br><sub>Mix, dip, effects, hits</sub></td>
  </tr>
  <tr>
    <td align="center" width="33%"><a href="docs/clips.md"><b>Clips</b></a><br><sub>Slow motion and cut-outs</sub></td>
    <td align="center" width="33%"><a href="docs/packs.md"><b>Packs</b></a><br><sub>Use, make and share templates</sub></td>
    <td align="center" width="33%"><a href="AGENTS.md"><b>Change it</b></a><br><sub>Rules, checks and findings</sub></td>
  </tr>
</table>

<p align="center">
  <img src="docs/images/window.png" alt="The editor: a film script on the left, the picture on the right, and the timeline below" width="90%">
</p>

## Start

You need Rust and ffmpeg.

```sh
cargo install --path crates/app
native-editor init     # writes film.js, a first film that needs no footage
native-editor          # opens film.js
```

Change a line. The picture follows.

```js
film({ size: [1080, 1920], fps: 30, duration: 4 });

const song = audio('song.wav', { duck: 'Voice' });          // the music dips under the voice
audio('voice.wav', { name: 'Voice', at: 0.5 });
const hit = song.near(2);                                   // the drum that is closest to second 2

video('clip.mp4', { time: ramp({ hit, frame: 1.3 }) });     // slow on the hit, and the hit lands on the drum
text('On the beat', { at: hit, size: 140, reveal: 'words' });

adjustment({ effects: look('mono'), to: hit });             // black and white until the hit
adjustment([punch(hit), vignette(0.4), grain(5)]);          // effects over everything below
```

## Start from a template

```sh
native-editor init --list
native-editor init --template basics/reel
native-editor render film.js --set title="Summer camp"
```

A **pack** holds titles, effects, looks and templates that others import by name. It can live in the film, in a folder that you link, or in any Git repository.

```sh
native-editor pack new my-titles
native-editor pack add owner/repo
```

[Packs](docs/packs.md) shows how to use, make and share one.

## What is ready to use

**Add** in the window lists all of these and puts a working line into your script. `native-editor library grade` shows the options of one.

| Kind | Names |
|---|---|
| Layers | `solid` `gradient` `video` `image` `text` `rect` `ellipse` `adjustment` `group` |
| Effects | `grade` `blur` `glow` `vignette` `grain` `shake` `punch` `twitch` `rush` `smear` `split` `sharpen` `key` `bars` |
| Sound effects | `lowpass` `highpass` `reverb` `echo` `compress` |
| Looks | `mono` `soft` `vivid` `memory` `steel` `gold` |
| Time and sound | `keys` `curve` `ramp` `beats` `marker` `audio` `slide` |
| Pack `basics` | `titleCard` `lowerThird` `captions` `bigWords` `countUp` `progress` `endCard` `dream` `duotone` `halftone` `scanlines` `noir` `faded` `night` |
| Your own effect | `shader`, one WGSL function |

## In the window

| To | Do this |
|---|---|
| Play or pause | Command Enter. Space also works outside the script |
| Move one frame | Left or right arrow, outside the script |
| Find the code of a layer or a sound | Click it in the timeline |
| Zoom the timeline | Pinch, or scroll with Command |
| Save, export | Command S, Command E |

You can also write the script in another editor. The window loads the file each time it changes.

## Without the window

Every command that prints data takes `--format json`.

| Command | What it does |
|---|---|
| `native-editor check` | Runs the script, lists its layers, and finds missing or unsafe files |
| `native-editor frame --at 1.5,3` | Saves single frames as PNG |
| `native-editor render` | Exports an MP4 with sound, then measures the file |
| `native-editor sound --tracks` | Saves the mix as WAV, and one file for each sound |
| `native-editor listen song.wav` | Finds where the drums start, and measures the loudness |
| `native-editor render --data rows.json` | Makes one film for each row, from a template |
| `native-editor pack check` | Draws everything in a pack and says what does not work |
| `native-editor library --format json` | Every layer, effect and look with its options and defaults |
| `native-editor doctor` | Checks the GPU, ffmpeg and the Swift compiler |

## Use it with an AI tool

```sh
native-editor bootstrap
```

This installs two skills through [anycontext](https://github.com/urmzd/anycontext): `native-editor` to make films, and `native-editor-packs` to build and share packs. It also registers the MCP server.

## MCP Server

An agent can read the library, check a film, and look at its frames before it says that it is done. The server writes no files.

```json
{ "mcpServers": { "native-editor": { "command": "native-editor", "args": ["mcp", "serve"] } } }
```

`native-editor mcp serve --root films` opens only films in that folder. `native-editor mcp tools` prints the tools: `library`, `check_film` and `look`.

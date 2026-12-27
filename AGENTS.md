# anycreate

A film is a JavaScript file. The core runs it and makes plain data. The renderer draws that data on the GPU. The app shows it.

| Crate | Job | Must not |
|---|---|---|
| `crates/core` | The film language: script in, `Film` out | Draw, or know about the GPU |
| `crates/render` | Layers, effects, clips, letters, sound, export | Know about the window |
| `crates/app` | The window and the command line | Hold a rule of the language |

## Rules

- **`crates/core/src/library.json` is the only list** of layers, effects, options, defaults and limits. The script checks, the Add menu, the help and the `library` command read it. Never repeat a default in code.
- **The script is the only source.** The timeline reads the film. It never writes to it.
- **A mistake names its line and its fix.** Add a case to `errors_name_the_line_and_the_fix` for each new check.
- **A frame depends only on the film and its number.** No clock and no random seed from outside.
- **A bad layer never stops the frame.** Report a `Problem` and draw the rest.
- **Work never blocks the window.** Scripts, drawing and export run on their own threads.
- **ffmpeg only decodes sound.** The mix, the effects and the listening are in `crates/render/src/sound.rs`, so the window and the export always sound the same.
- **No private footage, names or stories** in this repository, its tests or its pull requests.
- Text for people is short, in plain words, with no em dashes.
- **A pack speaks the language of the library.** Its options use the same format, so checks, help and the menu need no second path.
- **Pack code is not trusted.** It reads only its own files. Each new way to name a file must go through `own` in `prelude.js`, with a case in `a_pack_cannot_leave_its_folder`.

## Add an effect

1. Add it to `effects` in `library.json`, with a snippet that runs.
2. Write `crates/render/src/shaders/effects/<name>.wgsl` with `fn effect(uv: vec2f) -> vec4f`. `P` has the options, `P.amount` included.
3. Add the name to `SOURCES` in `crates/render/src/effects.rs`.

Three tests then check it: the snippet runs, the shader exists, and the effect changes a picture, but not at `amount: 0`.

## Add a sound effect

Add it to `soundEffects` in `library.json`, and to `apply` in `crates/render/src/sound.rs`. A test checks that it changes a sound and does not run away.

## Change the built-in pack

Edit `packs/basics`. A new file also goes into the list in `crates/core/src/packs.rs`. Run `just packs`, and look at the pictures in `target/packs`.

## Change a skill

The skills are in `crates/app/skills`. They are part of the program, so change them in the same pull request as the behaviour. A new file of a skill also goes into `SKILLS` in `crates/app/src/bootstrap.rs`.

`edit-montage` holds the method and the tools for a film from raw footage. It draws through `film.js`. Do not give it a renderer of its own.

## Check a change

| Command | What it checks |
|---|---|
| `just check` | Format, lint and all tests |
| `just shots` | Pictures of the window in `target/shots`. Look at them after each change to the window |
| `just skills` | The Python tools of `edit-montage` |
| `just playback film.js` | How many frames the window shows while a real film plays |

The tests need a GPU and ffmpeg. `the_sound_is_the_clock` needs a sound device, so it runs only by hand.

eframe and the renderer share one GPU device. Keep `wgpu` on the version that eframe uses.

[docs/findings.md](docs/findings.md) has the measurements behind the design.

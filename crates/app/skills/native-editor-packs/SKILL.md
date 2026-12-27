---
name: native-editor-packs
description: Build, check and share packs for native-editor, which are folders with titles, captions, effects, looks and film templates that others import by name. Use when the user wants to turn part of a film into something reusable, make a template that others fill in, write a shader effect for films, keep one style for a brand, share or install a pack from a folder or a Git repository, or asks why a pack does not load. Do NOT use to make or edit one film (use native-editor).
metadata:
  title: native-editor packs
  category: media
---

# Packs for native-editor

A pack is a folder with a `pack.json`. It can live anywhere: in the folder of a film, in a repository of its own, or on the shelf of a computer.

## Build one

1. `native-editor pack new my-titles` writes a pack that already works.
2. From the folder of a film, run `native-editor pack link ../my-titles`. A change in the pack now shows in the film at once.
3. Change the parts. After each change, run `native-editor pack check ../my-titles --pictures /tmp/look`, and look at the pictures.
4. Share it: push the folder to Git. Others run `native-editor pack add owner/repo`.

## What is in it

| In `pack.json` | It is | The file |
|---|---|---|
| `parts` | A function that adds layers | JavaScript with one `export default` function |
| `effects` | A function for `effects: [...]` | WGSL with `fn effect(uv: vec2f) -> vec4f` |
| `looks` | A ready grade | Only values, no file |
| `templates` | A whole film to start from | A film that imports the pack and uses `inputs` |
| `fonts` | Fonts that the parts name | `.ttf` or `.otf`, with their license beside them |

Each option has a `type`, a `default` and an `about`. The editor uses them for checks, for help and for the Add menu, so you never write a check yourself.

Types of a part: `number`, `vec2`, `color`, `text`, `flag`, `choice` (with `choices`), `path`, `times`, `list`. Types of an effect: `number`, `vec2`, `color`. Add `min`, `max`, or `"fixed": true` for a value that cannot change over time.

## A part

```js
export default ({ title, color, at, to, length, film, asset }) => {
  const u = film.unit;                       // 1 when the short side of the film is 1080 pixels
  image(asset('paper.jpg'));                 // a file of the pack
  text(title, { at: at + 0.2, size: 120 * u, color, position: film.middle, reveal: 'words' });
};
```

- Multiply every length by `film.unit`, and use `film.wide` when tall and wide need a different place. `pack check` draws both.
- Every part already has `at`, `to`, `for`, `position`, `scale`, `opacity`, `fadeIn`, `effects`, `mask` and the other shared options. Do not add them.
- `length` in `pack.json` is how long the part runs when the film does not say.
- Do not call `film` in a part. Only a template can.
- To use another function of the same pack, import it: `import { glowLine } from 'my-titles'`.

## An effect

`src(uv)` reads the picture. `P.amount` goes from 0 to 1, so multiply your effect by it. Then it can fade, and hit on a beat with `at`. `F.film` is the size, `F.time` the second, and `px(v)` turns pixels into `uv`. For more than one pass, set `"passes"` and read `F.pass_`. `original(uv)` is the picture before the first pass.

`move`, `active` and `pass` are reserved words in WGSL. The error names the line.

## Where the editor looks for a pack

1. `packs/<name>` beside the film (`pack add`)
2. The folder in `packs.json` beside the film (`pack link`)
3. Every folder in `NATIVE_EDITOR_PACKS`, for example a shared drive
4. The shelf of this computer (`pack add --shelf`)
5. Built in: `basics`

`native-editor pack list` shows what a film can use, and where it lives. Commit `packs.json` and `packs/` with the film, so it opens the same everywhere.

## Before you share

- `pack check` passes, with no notes.
- A README shows one import and one line of code.
- A LICENSE is there. Every font, picture and sound may be shared, and has its license beside it.
- The version goes up when a name or a default changes. People pin it: `owner/repo@v1.2.0`.
- Pack code is limited on purpose: no network, no programs, and only the files of the pack.

# Packs

A pack is a folder of titles, effects, looks and templates that any film can import by name. It can live anywhere.

```js
import { titleCard, dream } from 'basics';

titleCard('The first title', { label: 'Part one' });
adjustment(dream(0.4));
```

![Everything in the basics pack](images/packs.jpg)

`basics` is built in. `native-editor pack list` shows every pack that a film can use.

## Use one

| Where the pack is | Run this in the folder of the film |
|---|---|
| A repository on GitHub | `native-editor pack add owner/repo` |
| A folder in a repository, at a version | `native-editor pack add owner/repo/packs/titles@v1.2.0` |
| Another Git server | `native-editor pack add https://host/repo.git//packs/titles` |
| A folder on this computer, copied | `native-editor pack add ../titles` |
| A folder that you still change | `native-editor pack link ../titles` |
| For every film on this computer | add `--shelf` to `pack add` |
| A shared drive | set `NATIVE_EDITOR_PACKS` to the folder that holds the packs |

`pack add` copies the pack into `packs/` and writes its source, version and commit to `packs.json`. Commit both with the film. It then opens the same on every computer, with no download.

The editor looks beside the film first, then at links, shared folders and the shelf, and at the built-in pack last.

## Make one

```sh
native-editor pack new my-titles
cd my-film && native-editor pack link ../my-titles     # a change in the pack shows in the film at once
native-editor pack check ../my-titles --pictures look  # draws everything, tall and wide
```

```json
{
  "format": 1,
  "name": "my-titles",
  "version": "1.0.0",
  "about": "Titles for our channel",
  "author": "Ana Silva",
  "license": "Apache-2.0",
  "parts": {
    "opener": {
      "about": "The first title",
      "file": "parts/opener.js",
      "main": "title",
      "length": 3,
      "snippet": "opener('Hello');",
      "options": {
        "title": { "type": "text", "default": "Hello", "about": "The big words" }
      }
    }
  }
}
```

A pack uses the same option format as the library of the editor. That one choice gives every pack the same checks, the same help under the script, a place in the Add menu, and errors such as "Did you mean 'title'?".

| Part of the manifest | What it holds |
|---|---|
| `parts` | Functions that add layers. One JavaScript file each |
| `effects` | Functions for `effects`. One WGSL file each |
| `looks` | Ready grades. Only values |
| `templates` | Whole films to start from: `native-editor init --template my-titles/intro` |
| `fonts` | Font files that the parts name |

A part gets its options, `at`, `to`, `length`, and `film` with the size. Multiply lengths by `film.unit`, and the part works at any size.

```js
export default ({ title, at, film }) => {
  text(title, { at, size: 140 * film.unit, reveal: 'words' });
};
```

## Templates that others fill in

```js
const { title, accent } = inputs({
  title: { type: 'text', default: 'Hello', about: 'The big words' },
  accent: { type: 'color', default: '#e8784a', about: 'The colour of the details' },
});
```

```sh
native-editor render film.js --set title="Summer camp"
native-editor render film.js --data people.json -o "out/{title}.mp4"   # one film for each row
```

## Share one

1. `pack check` passes with no notes.
2. The README shows one import and one line of code.
3. Every font, picture and sound may be shared, and its license is beside it.
4. Push it to Git. Add the topic `native-editor-pack` on GitHub, so people can find it.
5. Raise the version when a name or a default changes, and tag it.

## What a pack cannot do

A pack can come from a stranger, so its code is limited. It cannot use the network, start a program, or read a file outside its own folder. The one exception is a file that the film hands to it. `pack add` runs nothing from the repository, and leaves hidden files, links and scripts behind.

A pack can still draw something slow or ugly. Look at it before you use it.

## For agents

`native-editor bootstrap` teaches the AI tools on a computer to make films and packs. It installs two skills and an MCP server with three tools: `library`, `check_film` and `look`.

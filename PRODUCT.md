# Product

## Goal

One native tool that does with code what Photoshop, After Effects, Premiere and Cinema 4D do with a mouse. A person or an agent writes a short script, and sees the result at once. People share their work as packs that others can use in one line.

## Who it is for

- People who make many films, images or titles, and want them to stay the same.
- Developers and agents who prefer text that they can read, compare and review.
- Makers who want to share a title, an effect or a whole template without a plugin store.

## Why code

- **A change is a line.** You can review it, undo it, and copy it to the next film.
- **One source.** A style file changes every film of a brand.
- **Many from one.** A template and a list of names make a hundred films.
- **Your own tools.** When an effect is missing, write it. It is one function.

## Where it stands

| Area | Compare with | Works now | Missing |
|---|---|---|---|
| Motion graphics | After Effects | Layers, keys, expressions, groups, adjustment layers, masks, mattes, 14 effects, your own shaders | Vector paths, parents, motion tracking, a camera with depth |
| Editing | Premiere | Clips, speed ramps, beats, sound mix, dips under a voice, sound effects, checked export | Clip sequences with transitions, captions from a voice, many cameras, proxies |
| Images | Photoshop | Single frames as PNG, blends, masks, looks, a colour key | Still documents, curves and levels, selections, cloning and healing, layer styles, PSD files |
| 3D | Cinema 4D | Nothing yet | Meshes, materials, lights, cameras, glTF files, clones, physics |
| Sharing | Template stores | Packs of titles, effects, looks and templates, from any folder or Git repository. One film for each row of a list | A place to browse packs |

This table is the truth about the product. Change it in the same pull request as the feature.

## Principles

1. **The script is the only source.** The window shows it and helps to write it. It never keeps a second version.
2. **Defaults that look good.** Every function works with no options.
3. **A mistake names its line and its fix.**
4. **The preview and the export are the same picture and the same sound.**
5. **Shared work is safe to open.** A script or a pack cannot use the network or start a program. A pack cannot read files outside its own folder.

## Not a goal

- Copying the panels and menus of the other tools.
- Opening their project files perfectly. Import is for pictures, layers and models, not for every setting.
- A cloud service.

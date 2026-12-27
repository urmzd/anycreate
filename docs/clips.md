# Clip tools

These commands use Apple's frameworks, so they need a Mac with the Swift compiler (`xcode-select --install`). The first run compiles a small helper.

## Slow motion

```sh
native-editor slow clip.mp4 clip.slow.mov --factor 4
```

The new file plays four times slower. Every real frame stays, with new frames between them. To keep your clip times, multiply:

```js
const remap = ramp({ hit: 4, frame: 1.65 });
video('clip.slow.mov', { time: (t, layer) => remap(t, layer) * 4 });
```

Very fast parts, such as a glove at full speed, can tear. Put the hit on a real frame. A real frame is every fourth frame of a file made with `--factor 4`.

It needs macOS 15.4 or later.

## People cut-out

```sh
native-editor cutout clip.mp4 clip.people.mp4                  # everyone
native-editor cutout clip.mp4 clip.people.mp4 --who largest    # the person who fills most of the frame
```

White is a person. Use the file as a mask:

```js
video('clip.mp4');
ellipse({ size: 900, color: '#ffd98a' });                      // behind the person
video('clip.mp4', { mask: { video: 'clip.people.mp4' } });
```

The edge is clean when a person stands apart. It gets soft where two people hold each other. If you use a slow copy of the clip, make the cut-out from the slow copy, so the frames match.

## Motion blur

```sh
native-editor motion-blur clip.mp4 clip.blur.mov --strength 50
```

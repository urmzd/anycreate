# Picture

## Look before you cut

- Keep contact sheets under 2300 pixels wide, or the picture you read is shrunk.
- To find a contact, view seven frames in a row, zoomed in.
- View the finished film the same way, with labels in film time.

## Framing

| To do this | Write |
|---|---|
| Move closer | `zoom: 1.2`, with `focus: [0.5, 0.4]` for the point to keep |
| Move in slowly | `zoom: keys([at, 1.1], [to, 1.14])`. About 3 percent a second is enough |
| Follow the action | `focus: curve([1.6, [0.4, 0.5]], [1.9, [0.55, 0.5]])` |
| Land the contact | `time: (t) => 0.7 + (t - hit)`: second 0.7 of the clip shows on the hit, at real speed |
| Change speed around the hit | `time: ramp({ hit, frame: 0.7, speeds: [1.2, 0.5, 1] })` |

- For a vertical film, zoom until the two people fill the width.
- Watch the corners for logos, a scoreboard and faces of strangers.

## One look

Set the levels for each shot, not for each frame, or the picture pumps. Put
one `adjustment` over all the shots that share a look.

| Look | Write | Use |
|---|---|---|
| Ink | `[grade({ contrast: 1.35 }), duotone({ dark: '#0b0b0c', bright: '#f2ead9' })]` | Two tones. Makes phones, broadcasts and drawings match |
| Heat | `duotone({ dark: '#1a0703', bright: '#ffb14a' })` | The one accent. It must mean one thing, for example "this hurts" |
| Colour | nothing | Full colour. Keep it for the payoff |

`amount: keys([2.5, 0], [4, 0.8])` lets heat grow inside a shot. To make a
light rise, lower its brightness first and colour it after. It then goes from
red to gold to white, as a real sunrise does.

## Hits

A flash is full on the contact and gone in 0.3 s. `punch` is a 5 percent jump
in size. Do not shake the camera.

## Lettering

`spokenLine` from `basics` writes a thin line that leads in, then one heavy
line. Each word has its second. It shows each word one film frame before its
sound, which looks exact.

- One thin line, then one heavy word. Same left edge and same height each time.
- Put a heavy word on its **stressed** syllable, not on its first sound. Push the
  picture in by 3 percent on it: `punch({ at: 0.72, size: 0.03 })`.
- A list of short words shows one word at a time, all at one size and in one
  place, each with its own picture. Do not stack them.
- Never let a zoom carry words. End the words, then move the picture.
- The bottom sixth of a phone screen belongs to the app. Keep words above it.
- Letter the lines that carry the turn, not every line.

## Transitions

Take each one from what is already in the picture:

- **Travel through it.** Zoom into an eye, and come out in the next scene.
- **Match the body.** Same place, same size, new room.
- **Match the state.** Head down to head down, then both rise.

A hard cut on the drum beats a weak effect. Use at most three special
transitions in two minutes. For one that is not in the library, write a
`shader`: `anycreate library shader` shows how.

## Cut a person out

Start with one command. White is the person:

```bash
anycreate cutout walk.mp4 walk.person.mp4 --who largest
```

```js
video('walk.mp4', { at: 2, to: 4 });
gradient({ at: 2, to: 4, colors: ['#1a0703', '#ffb14a'], angle: 90 });            // behind the person
video('walk.mp4', { at: 2, to: 4, mask: { video: 'walk.person.mp4' } });
```

When the edge flickers or a part is missing, make a steadier mask. Cut the clip
first, so that the clip and the mask start on the same frame:

```bash
ffmpeg -ss 12 -i original.mov -t 3 -an -r 30 -crf 12 walk.mp4
mkdir -p frames/walk && ffmpeg -i walk.mp4 -q:v 2 frames/walk/%03d.jpg
swiftc -O "$em/vision.swift" -o vision        # macOS 14 or later
./vision people raw/people frames/walk/*.jpg
./vision body raw/body frames/walk/*.jpg
uv run "$em/masks.py" frames/walk -o masks/walk --people raw/people --body raw/body --look look.jpg
ffmpeg -framerate 30 -i masks/walk/%03d.png -pix_fmt yuv420p -crf 12 walk.person.mp4
```

| Problem | Fix |
|---|---|
| A second person joins the cut-out | Keep only the largest person. Often the crop hides the other one |
| An arm or a glove is missing | Try `vision object`. If it is still missing, trace the line of the arm at a few frames, and run GrabCut inside a band around it |
| Pieces of rope or crowd stay | In that small area, keep only skin colour. Take the middle value of the legs over many frames, after you line up the body |
| Hair sticks to a bright screen | Limit the head with an oval from the face box |
| A caption cuts a hole | Carry the mask down past the caption |
| Drawn characters | `vision object`, then add a colour key |

Check every cut-out on bright orange, at full size, on several frames.

## Pictures that belong to somebody

Inpaint or crop a station logo only in a private film. Do not hide where a
picture came from. Do not change a real person's face, body or actions.

## Speed

anycreate draws a two minute film in about half a minute, so always draw the
whole film. Keep `anycreate film.js` open: the window loads each change. For a
phone, make a second copy at 608 by 1080 and about 1500 kbit/s, which stays
under 30 MB.

## Traps

- Files in a cloud folder may be empty placeholders. Open each one before a long run.
- Some phone clips carry a rotation flag. Read the size after rotation.
- Screen recordings can have black bars. Crop them before you measure levels.
- Write a new file, then rename it, in a folder that syncs.

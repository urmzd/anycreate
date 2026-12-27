# What we measured

This editor replaces a web prototype, a Python layer renderer and one renderer for each film. These results decided its design.

## Speed

On an M4 Pro, at 1080 by 1920.

| Way to export | Result |
|---|---|
| A browser draws each frame, then saves a JPEG | 23 frames in one second |
| The same browser with a hardware encoder | 107 |
| This editor: two clips, a mask, 7 layers, sound | 124 (270 frames in 2.2 s) |

- The browser was slow because one setting moved its effect layers to the CPU, and because of the JPEG files. Its drawing was not slow.
- The window shows 264 of 270 frames in the same film while it plays, in a release build. A debug build shows about 208.

## Sound

- The song is the clock. The picture follows the sound that the speakers play.
- Put a hit on the **start** of a drum. The loudest point comes about 120 ms later, which is too late.
- Finding a steady beat failed on an orchestral song, so there is no automatic `bpm`. Finding single starts works: on test drums, each one is within 10 ms.
- A 9 s mix of a song and a voice with three effects takes under half a second, so a change is heard at once.
- The export brings the sound to -14 LUFS and keeps its peaks under -1 dB. Six of seven older films peaked at +1.7 dB.

## Slow motion

- Apple's optical flow beat the ffmpeg filter `minterpolate` on 4 of 4 fight clips, by 1.7 to 3.5 dB.
- Both tear very fast gloves. Keep the real frame on the hit.

## Edit rules that worked

| Moment | Rule |
|---|---|
| Contact, or weight that lands | On the kick, 0 frames late |
| Recoil | On the snare, 0 to 1 frame late |
| A new subject | 2 frames before the sung line |
| `punch` | 4.5%, 1 frame up and 6 frames down |
| `rush` | Ends 2 frames before contact, so the hit is sharp |
| Words | They never shake. Put them above the adjustment layers |

Prefer a hard cut during movement. Keep dissolves for one place in a film where they mean something.

## Where the earlier work went

| Earlier piece | Now |
|---|---|
| Colour looks of the film engine | `look`, `grade`, `vignette` |
| Three-point speed curve | `ramp` |
| Smooth time and camera keys | `curve` |
| Powder, shake, punch, twitch and slide | `glow`, `shake`, `punch`, `twitch`, `slide`. Powder is not here yet |
| Subject cut-out, and the sun behind it | `cutout` and `mask` |
| Strikes that light up on the beat | `beats`, and `at` on every effect |
| Export check | `render` measures frames, speed, loudness and peak |
| Notes pinned to a moment | `marker`. The box that asks an agent is not here |

The stories, names and footage of the films stay with the films.

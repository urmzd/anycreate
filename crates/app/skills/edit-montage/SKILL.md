---
name: edit-montage
description: >
  Plan, cut and render a montage with code: a hype video, highlight reel,
  fight or sports edit, trailer, comeback film or fan edit (AMV style) from
  raw footage, music and spoken lines. Finds the story, lets the person pick
  clips with yes or no, puts the frame of contact on the drum, times
  lettering to the voice, cuts people out, and draws the whole film with
  anycreate from one short script. Use when the user says "make an edit", "make a
  hype video", "cut a highlight reel", "sync this to the beat", "make the
  transitions better", "the flashes are off", "rotoscope this", "add
  typography as he speaks", "find better clips", or shares a reel as a
  reference. Do NOT use for product demos or terminal recordings (use
  anyshot), for a title, a template or a simple film without this process (use
  anycreate), for video made by a model (use gemini-api-cli), for motion in a
  web page or logo (use style-brand), or for one plain ffmpeg conversion.
allowed-tools: Bash, Read, Write, Edit
user-invocable: true
arguments:
  - name: brief
    description: What the film is for, who is in it, and where the footage and music are.
    required: false
---

# Edit a montage

A montage is one idea that turns. Pictures, music and words all serve that
turn. Most weak edits fail on the idea or on timing, not on effects.

## Order of work

Stop where it says stop. Each stop saves hours of drawing the wrong film.

1. **Look at everything.** Make a contact sheet of every clip with `sheet.py`.
   Note the date, the place and who is who. Ask when you are not sure.
2. **Write the idea in one sentence with a turn in it.** For example: "The
   doctors count her out, then she counts the laps." Read `references/story.md`. **Stop** and agree on it.
3. **Lay out the sound first.** Choose one piece of music at a time, the spoken
   lines and the silences. Read `references/sound.md`.
4. **Let the person choose clips.** Shortlist by eye, then run `pick.py`. Each
   answer teaches you the rule behind it. **Stop** until the answers are in.
5. **Write the film script.** `film.js` holds every shot, hit and word. Tie
   each contact to a measured drum.
6. **Draw the whole film, with sound.** Add a storyboard beside it. Read
   `references/picture.md` for framing, lettering, cut-outs and transitions.
7. **Check it, then look at it.** Run the checks below. Open the sheets
   yourself before you show anything.
8. **Show it and stop.** Send the film, and say what changed.

Repeat 5 to 8 for each round of notes. Number every version. Never overwrite one.

## Rules that decide the quality

| Rule | Why |
|---|---|
| Say what each shot is for before you add it | One clip for each spoken line looks like a list, not a film |
| Put the frame of contact on the drum you measured | A flash on the count can be 0.17 s early, because the snare may sit on the half count |
| Use real frames at real speed | Made-up slow motion warps hands and faces, and people see it at once |
| Use a clip once | A repeat tells the viewer that you ran out |
| A strike must land and change something | A blocked kick or a cramped angle has no payoff |
| Match the mood of the face to the moment | A strong kick with a grin reads as play. Serious training needs a serious face |
| Give the film one look, and keep colour for the payoff | Different sources then feel like one world |
| Cut people out only when it carries the story | Cut-outs as decoration look random |
| Words fade in where they stay, and nothing behind them moves | A pop, a rise or a zoom under the words reads as a wiggle |
| Keep facts true, in the order they happened | Never show a loss as a win, or a walk to the ring after the fight. The person sees it at once |
| A rejected idea never comes back | Keep a log of every note and decision |

## Tools

The film is an [anycreate](https://github.com/urmzd/anycreate) script. Use the
`anycreate` skill for the language: `anycreate library` lists every option.
These scripts do the rest. Run each one with `uv run`. Every script has
`--help`. They need `ffmpeg`.

```bash
em="${CLAUDE_SKILL_DIR:-$HOME/.agents/skills/edit-montage}/scripts"
```

| Script | Job |
|---|---|
| `sheet.py` | Put clips, frames or film moments on one picture. Make the storyboard with `--board` |
| `pick.py` | Ask yes or no for each clip on a local page. Run it with `python3` |
| `stems.py` | Split a song or a scene into drums, bass, other and vocals |
| `hear.py` | `hits`, `strikes`, `grid`, `splice` and `check`: measure sound |
| `align.py` | Find the start of each word when you know the words |
| `transcribe.py` | Find out which words are said. Shows where two models disagree |
| `check.py` | Find gaps, short clips, repeats, late contacts and too many flashes |
| `vision.swift`, `masks.py` | A steadier cut-out, when `anycreate cutout` is not clean enough (macOS) |

## The film script

```js
import { duotone, spokenLine } from 'basics';

film({ size: [1080, 1920], fps: 30, duration: 6 });
audio('mix.m4a', { name: 'Mix' });

const hit = 1.93;              // a drum, from hits.json
marker(hit, 'contact');        // check.py measures every marker with this name

// Shots, in playing order. The name says what each one is for.
video('stare.mp4', { name: 'She decides', to: 1.6, start: 0.4, zoom: keys([0, 1.2], [1.6, 1.25]) });
video('kick.mp4', { name: 'It lands', at: 1.6, to: 2.4, time: (t) => 0.7 + (t - hit) });   // second 0.7 of the clip is the contact
adjustment({ to: 4, effects: [grade({ contrast: 1.35 }), duotone({ dark: '#0b0b0c', bright: '#f2ead9' })] });
video('home.mp4', { name: 'Colour is for the end', at: 4 });

adjustment({ effects: punch({ at: hit }) });
solid('#ffffff', { name: 'Flash', at: hit, for: 0.3, opacity: keys([hit, 0.8], [hit + 0.3, 0, 'out']) });

// Words come last, so nothing moves them.
spokenLine([['chance', 0.72]], { to: 1.6, before: [['not', 0.2], ['a', 0.41]] });
```

Use the original clips. Do not cut them into pictures first. Keep the script
short: put a flash, a look or a line that you repeat in a function.

## Checks before you show it

```bash
anycreate render film.js -o film.mp4                                  # also measures loudness and peaks
uv run "$em/check.py" film.js --hits hits.json --film film.mp4        # stops at more than 3 flashes a second
uv run "$em/sheet.py" --board film.js --film film.mp4 -o board.png    # the storyboard
uv run "$em/hear.py" check mix.m4a                                    # loudness, peaks, clicks, holes
uv run "$em/transcribe.py" mix.m4a                                    # can every line still be understood?
uv run "$em/sheet.py" film.mp4 --every 0.5 -o look.jpg                # then open it and look
```

Measure `hits.json` on the drums of the finished mix, so both use one clock.

- [ ] Every contact is on the right frame. Look at two frames before and after.
- [ ] Each word stays still from its first frame to its last.
- [ ] No head, word or hand is cut by the edge or by the buttons of the app.
- [ ] Every shot has a reason you can say in one line.
- [ ] The person in each clip is who you think. Ask about any clip without a face.

## Boundaries

- Footage, songs, anime and broadcasts that nobody has cleared stay in a
  private file. Say so once, clearly. Never publish, post or upload.
- Do not go around a paywall, a login or copy protection.
- Ask before you download a file or use somebody else's post.
- Use adults who agree to be shown. Leave children out, also in the background.
- Do not alter how a real person looks or what they did.
- More than three flashes in a second can cause a seizure. The limit is not a style choice.

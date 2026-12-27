// A tall film. Fill in the inputs here, or from the command line:
//   native-editor render film.js --set title="Summer camp" --set accent="#3aa0a0"
import { bigWords, endCard, progress, titleCard } from 'basics';

const { opening, title, label, ending, address, accent, song } = inputs({
  opening: { type: 'text', default: 'Make it move', about: 'Big words at the start, one at a time' },
  title: { type: 'text', default: 'A film from\na short script', about: 'The title in the middle' },
  label: { type: 'text', default: 'How it works', about: 'Small words above the title' },
  ending: { type: 'text', default: 'Your name', about: 'The last words' },
  address: { type: 'text', default: 'yoursite.com', about: 'Small words under them' },
  accent: { type: 'color', default: '#e8784a', about: 'The colour of the details' },
  song: { type: 'path', default: '', about: 'A sound file. Leave it empty for a silent film' },
});

film({ size: [1080, 1920], fps: 30, duration: 9 });
const beat = beats({ bpm: 120 });
if (song) audio(song, { name: 'Music', fadeOut: 1 });

gradient({ name: 'Background', colors: ['#1c2733', '#3b2a2a'], angle: (t) => 90 + t * 6 });
bigWords(opening, { at: 0, to: beat(4), every: beat.length });
titleCard(title, { at: beat(4), to: beat(12), label, accent, fadeOut: 0.2 });
endCard(ending, { at: beat(12), to: 9, line: address, accent });
progress({ color: accent });

adjustment({ name: 'Finish', effects: [punch({ at: [beat(4), beat(12)] }), vignette(0.35), grain(6)] });

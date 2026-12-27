// A wide film about a talk. Put your clip in the input called clip.
import { captions, countUp, endCard, lowerThird, titleCard } from 'basics';

const { title, label, clip, person, role, lines, number, unit, ending, address, accent } = inputs({
  title: { type: 'text', default: 'What we learned\nfrom one year of films', about: 'The title' },
  label: { type: 'text', default: 'Talk', about: 'Small words above the title' },
  clip: { type: 'path', default: '', about: 'A video of the speaker. Its sound plays too' },
  person: { type: 'text', default: 'Ana Silva', about: 'The speaker' },
  role: { type: 'text', default: 'Film maker', about: 'What the speaker does' },
  lines: { type: 'list', default: [[3.6, 'We stopped copying the same title.'], [5.4, 'Now one file changes every film.']], about: '[second, words] for each caption' },
  number: { type: 'number', default: 240, about: 'A number to show' },
  unit: { type: 'text', default: 'films from one template', about: 'What the number counts' },
  ending: { type: 'text', default: 'Thank you', about: 'The last words' },
  address: { type: 'text', default: 'yoursite.com', about: 'Small words under them' },
  accent: { type: 'color', default: '#e8784a', about: 'The colour of the details' },
});

film({ size: [1920, 1080], fps: 30, duration: 13, background: '#17181a' });

titleCard(title, { at: 0, to: 3, label, accent, fadeOut: 0.2 });

if (clip) video(clip, { name: 'Speaker', at: 3, to: 7.5, sound: true });
else gradient({ name: 'Your clip goes here', at: 3, to: 7.5, colors: ['#31506b', '#8a5a4a'], angle: 30 });
lowerThird(person, { at: 3.3, for: 2.2, role, accent });
captions(lines, { at: 3, to: 7.5, height: 0.7 });

countUp(number, { at: 7.5, to: 10.2, label: unit, accent });
endCard(ending, { at: 10.2, to: 13, line: address, accent });

adjustment({ name: 'Finish', effects: [grade({ contrast: 1.05 }), vignette(0.3), grain(4)] });

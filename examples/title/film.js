// A wide title card that uses a brand style, a group and slides.
import { accent, finish, ink, label, title } from './style.js';

film({ size: [1920, 1080], fps: 30, duration: 6, background: ink });
const left = 200;

// The first card leaves as the second arrives.
group({ name: 'First card', to: 3.2, leave: slide('left', 0.4) }, () => {
  rect({ size: [10, 260], position: [left - 50, 540], color: accent, scale: keys([0, [1, 0]], [0.6, [1, 1], 'out']) });
  label('Part one', { at: 0.3, position: [left, 430] });
  title('The film is\na short script', { at: 0.5, position: [left, 600] });
});

group({ name: 'Second card', at: 2.8, enter: slide('right', 0.4) }, () => {
  solid(accent);
  title('Change a line,\nsee the picture', { at: 3.1, position: [left, 540], color: '#fff6ea' });
});

// The dot moves in a circle. Any value can be a function of time.
ellipse({ name: 'Dot', at: 3.4, size: 180, color: '#fff6ea', position: (t) => [1500 + Math.cos(t * 2) * 160, 540 + Math.sin(t * 2) * 160], fadeIn: 0.3, effects: [smear({ distance: 60, angle: (t) => (t * 2 * 180) / Math.PI + 90 })] });

finish();

// A template is a whole film. inputs are what a person fills in.
import { hello, tilt } from 'PACK';

const { word } = inputs({ word: { type: 'text', default: 'Hello', about: 'The word in the frame' } });

film({ size: [1080, 1920], fps: 30, duration: 4 });
gradient({ colors: ['#17324d', '#b4552d'] });
hello(word, { at: 0.3, to: 4 });
adjustment(tilt({ at: 2, angle: 8, down: 14 }));

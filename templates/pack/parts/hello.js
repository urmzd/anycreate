// A part adds layers. It gets its options from pack.json, already checked, and:
//   at, to, length   when it plays, in film seconds
//   film             size, width, height, middle, wide, and unit: 1 when the short side is 1080 pixels
//   asset('a.png')   a file of this pack
// Multiply every length by film.unit, and the part works in any film, tall or wide.
export default ({ word, color, at, film }) => {
  const u = film.unit;
  rect({ size: [700 * u, 320 * u], color, stroke: 6 * u, scale: keys([at, [0, 1]], [at + 0.5, [1, 1], 'out']) });
  text(word, { at: at + 0.2, size: 150 * u, color, reveal: 'letters', stagger: 0.04 });
};

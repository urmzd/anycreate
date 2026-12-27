// The title grows down from the label, so one line and three lines both sit in the middle.
export default ({ title, label, color, accent, align, size, at, film }) => {
  const u = film.unit, left = align === 'left', letter = size * u, width = film.width * 0.8;
  const x = left ? film.width * 0.1 : film.middle[0];
  const fit = Math.max(1, Math.floor(width / (letter * 0.5)));
  const rows = title.split('\n').reduce((n, line) => n + Math.max(1, Math.ceil(line.length / fit)), 0);
  const top = film.middle[1] - (rows * letter * 1.14) / 2 + (label ? 24 * u : 0);
  const words = { align, anchor: [left ? 0 : 0.5, 0], reveal: 'words', stagger: 0.09, width };

  text(title, { ...words, at, position: [x, top], size: letter, color });
  if (label) {
    text(label, { ...words, at, position: [x, top - 34 * u], anchor: [left ? 0 : 0.5, 1], size: 42 * u, weight: 500, color: accent });
    rect({ at, size: [96 * u, 6 * u], anchor: [left ? 0 : 0.5, 1], position: [x, top - 104 * u], color: accent, scale: keys([at, [0, 1]], [at + 0.5, [1, 1], 'out']) });
  }
};

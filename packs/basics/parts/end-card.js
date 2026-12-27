export default ({ title, line, background, color, accent, at, film }) => {
  const u = film.unit, [x, y] = film.middle;
  solid({ color: background, fadeIn: 0.25 });
  text(title, { at: at + 0.15, position: [x, y - 24 * u], anchor: [0.5, 1], size: 120 * u, color, reveal: 'words', width: film.width * 0.86 });
  rect({ size: [180 * u, 5 * u], position: [x, y + 14 * u], color: accent, scale: keys([at + 0.3, [0, 1]], [at + 0.8, [1, 1], 'out']) });
  if (line) text(line, { at: at + 0.5, position: [x, y + 52 * u], anchor: [0.5, 0], size: 46 * u, weight: 400, color, reveal: 'words' });
};

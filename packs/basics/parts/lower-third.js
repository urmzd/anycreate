export default ({ person, role, color, accent, shade, at, to, film }) => {
  const u = film.unit, x = film.width * 0.075, bottom = film.height * (film.wide ? 0.88 : 0.84);
  // The shade goes under the words, so they stay readable over any picture.
  if (shade) gradient({ colors: ['#00000000', [0, 0, 0, shade]], size: [film.width, film.height * 0.42], position: [film.middle[0], film.height], anchor: [0.5, 1], fadeIn: 0.4, fadeOut: 0.3 });
  const tall = (role ? 118 : 74) * u;
  rect({ size: [8 * u, tall], anchor: [0, 1], position: [x, bottom], color: accent, scale: keys([at, [1, 0]], [at + 0.4, [1, 1], 'out'], [to - 0.3, [1, 1]], [to, [1, 0], 'in']) });
  const words = { align: 'left', reveal: 'words', stagger: 0.05, fadeOut: 0.25, width: film.width * 0.8 };
  text(person, { ...words, at: at + 0.12, position: [x + 34 * u, bottom - tall], anchor: [0, 0], size: 64 * u, color });
  if (role) text(role, { ...words, at: at + 0.24, position: [x + 34 * u, bottom], anchor: [0, 1], size: 38 * u, weight: 400, color });
};

export default ({ lines, color, size, height, to, film }) => {
  const u = film.unit, place = { position: [film.middle[0], film.height * height], size: size * u, width: film.width * 0.84 };
  lines.forEach(([start, words, stop], i) => {
    const end = Math.min(stop ?? lines[i + 1]?.[0] ?? start + 3, to);
    if (!(end > start)) return;
    // A soft shadow keeps the words readable over a bright picture.
    text(words, { ...place, name: 'Shadow', at: start, to: end, color: '#000000', effects: [blur(14 * u)] });
    text(words, { ...place, at: start, to: end, color });
  });
};

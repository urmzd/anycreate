// A thin line leads in, then one heavy line. Each word arrives when it is said, and then it stays still.
export default ({ words, before, color, beforeColor, size, height, at, to, film }) => {
  const u = film.unit, left = film.width * 0.07, width = film.width * 0.86, base = film.height * height;
  // A word that shows one frame before its sound looks exact.
  const said = (list) => list.map(([word]) => word).join(' '), starts = (list) => list.map(([, second]) => second - 1 / film.fps);
  const large = Math.min(size * u, width / (Math.max(3, said(words).length) * 0.68), film.height * 0.2);
  const line = (list, place) => {
    const all = { at, to, align: 'left', anchor: [0, 1], width: film.width * 2, reveal: 'words', revealTime: 0.1, starts: starts(list), ...place };
    // A soft shadow keeps the words readable over a bright picture.
    text(said(list), { ...all, name: 'Shadow', color: '#000000', opacity: 0.8, effects: [blur(place.size * 0.12)] });
    text(said(list), all);
  };
  if (before.length) line(before, { position: [left, base - large * 1.06], size: 54 * u, weight: 500, color: beforeColor });
  line(words, { position: [left, base], size: large, weight: 700, upper: true, color });
};

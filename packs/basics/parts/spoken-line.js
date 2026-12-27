// Words that stay still. Each one fades in where it stays, on the frame where it is said.
// Three sizes for the whole film, one centre line, and one baseline for the last heavy line.
const LARGE = 210, MEDIUM = 120, THIN = 60, LINE = 1.14;
const BELOW = 0.21, CAPITAL = 0.72, WIDE = 0.7; // Instrument Sans, as parts of the size: under the baseline, a capital, an average heavy capital

export default ({ words, before, color, beforeColor, size, height, at, to, film }) => {
  const u = film.unit, room = film.width * 0.86, base = film.height * height;
  const length = (text, letters) => text.length * letters * WIDE;
  // Lines break between words only, never inside one.
  const rows = (letters) => words.reduce((all, [word]) => {
    const longer = all.length ? `${all.at(-1)} ${word}` : `${word}`;
    return all.length && length(longer, letters) > room ? [...all, `${word}`] : [...all.slice(0, -1), longer];
  }, []);
  const large = rows(LARGE * u), fits = large.length === 1 && length(large[0], LARGE * u) <= room;
  const heavy = (size === 'large' || (size === 'auto' && fits) ? LARGE : MEDIUM) * u, lines = rows(heavy);
  const long = lines.find((line) => length(line, heavy) > film.width);
  if (long) throw new Error(`'${long}' is too long for one line of spokenLine. Use a shorter word${size === 'large' ? ", or size: 'medium'" : ''}`);

  const line = (said, list, letters, baseline, style) => {
    const all = { at, to, starts: list.map(([, second]) => second), arrive: 'fade', revealTime: 0.1, size: letters, width: film.width * 2, lineHeight: LINE, spacing: 0, anchor: [0.5, 1], position: [film.middle[0], baseline + letters * BELOW], ...style };
    // A soft shadow keeps the words readable over a bright picture.
    text(said, { ...all, name: 'Shadow', color: '#000000', opacity: 0.8, effects: [blur(letters * 0.12)] });
    text(said, all);
  };
  if (before.length) line(before.map(([word]) => word).join(' '), before, THIN * u, base - (lines.length - 1) * heavy * LINE - heavy * CAPITAL - 36 * u, { weight: 500, color: beforeColor });
  line(lines.join('\n'), words, heavy, base, { weight: 700, upper: true, color });
};

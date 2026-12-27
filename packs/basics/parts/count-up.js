export default ({ value, start, time, before, after, label, color, accent, at, to, film }) => {
  const u = film.unit, digits = (String(value).split('.')[1] ?? '').length;
  const show = (n) => before + n.toFixed(digits).replace(/\B(?=(\d{3})+(?!\d))/g, ',') + after;
  const size = Math.min((film.width * 0.86) / (show(value).length * 0.6), 300 * u), y = film.middle[1] - (label ? 40 * u : 0);
  const steps = Math.max(2, Math.min(Math.round(time * 24), 60));
  for (let i = 0; i <= steps; i++) { // fast at first, then slower, so the eye can read the last numbers
    const from = at + (i / steps) * time;
    if (from < to) text(show(start + (value - start) * ease.out(i / steps)), { name: 'Number', at: from, to: i === steps ? to : Math.min(at + ((i + 1) / steps) * time, to), size, color, position: [film.middle[0], y] });
  }
  if (label) text(label, { at: at + time * 0.5, size: 50 * u, weight: 500, color: accent, position: [film.middle[0], y + size * 0.5 + 50 * u], reveal: 'words' });
};

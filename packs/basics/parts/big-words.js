export default ({ words, every, color, at, to, film }) => {
  const list = words.split(/\s+/).filter(Boolean);
  list.forEach((word, i) => {
    const start = at + i * every, last = i === list.length - 1;
    if (start >= to) return;
    const size = Math.min((film.width * 0.88) / (Math.max(2, word.length) * 0.66), film.height * 0.34);
    text(word, { at: start, to: last ? to : Math.min(start + every, to), size, color, weight: 700, upper: true, width: film.width * 2, scale: keys([start, 1.12], [start + Math.min(0.18, every / 2), 1, 'out']) });
  });
};

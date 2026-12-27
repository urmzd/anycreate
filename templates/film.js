// A film is a list of layers. A later line sits on top of an earlier line.
// Times are film seconds. Lengths are film pixels.
film({ size: [1080, 1920], fps: 30, duration: 8 });

const beat = beats({ bpm: 120 }); // beat(4) is 2 seconds
const hits = [beat(4), beat(8), beat(12)];
marker(beat(8), 'The turn');

// ---------- Background ----------
gradient({ name: 'Sky', colors: ['#14283d', '#a34a2c', '#f2b760'], angle: 90 });

// ---------- Shapes ----------
ellipse({
  name: 'Sun',
  size: 560,
  color: '#ffe6b3',
  position: keys([0, [540, 1560]], [beat(8), [540, 940], 'out']),
  effects: [glow({ strength: 0.7, radius: 120 })],
});

// Code can make many layers. Each hill moves a little less than the one in front.
const hills = ['#6d3a34', '#4a2c36', '#2b2233', '#17182a'];
hills.forEach((color, i) => {
  ellipse({
    name: `Hill ${i + 1}`,
    size: [1900, 900],
    color,
    position: (t) => [540 + (i % 2 ? 300 : -300) + t * (i + 1) * 9, 1640 + i * 120],
  });
});

// ---------- Words ----------
text('Write a film.', { at: beat(1), to: beat(8), size: 130, position: [540, 400], reveal: 'words', stagger: 0.25, fadeOut: 0.3 });
text('See it at once.', { at: beat(8), size: 130, position: [540, 400], reveal: 'words', stagger: 0.25 });

// ---------- Adjustment layers: effects over every layer made before them ----------
adjustment({ name: 'Hits', effects: [punch({ at: hits, size: 0.05 }), shake({ at: hits, distance: 12 })] });
adjustment({ name: 'Grade', effects: [grade({ contrast: 1.1, saturation: 0.95 }), vignette(0.45), grain(7)] });

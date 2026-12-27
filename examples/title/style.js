// One style file for each brand. Every film of the brand imports it, so the films stay the same.
export const ink = '#1e1f20';
export const paper = '#f7f1e6';
export const accent = '#c8553d';

export const title = (words, options) => text(words, { font: 'Instrument Sans', size: 120, weight: 600, color: paper, align: 'left', anchor: [0, 0.5], reveal: 'words', ...options });
export const label = (words, options) => title(words, { size: 44, weight: 500, color: accent, stagger: 0.05, ...options });
export const finish = () => adjustment({ name: 'Finish', effects: [grade({ contrast: 1.05 }), vignette(0.25), grain(4)] });

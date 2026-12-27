export default ({ color, thickness, side, film }) => {
  const bottom = side === 'bottom';
  rect({ size: [film.width, thickness * film.unit], anchor: [0, bottom ? 1 : 0], position: [0, bottom ? film.height : 0], color, scale: (t, layer) => [Math.max(layer.progress, 0.0001), 1] });
};

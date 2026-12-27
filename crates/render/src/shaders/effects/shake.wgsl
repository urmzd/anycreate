fn effect(uv: vec2f) -> vec4f {
  let t = F.time * P.speed;
  let k = P.amount;
  let angle = radians(P.turn) * wave(t, 91.0) * k;
  let reach = max(P.distance / min(F.film.x, F.film.y), abs(radians(P.turn)) * 0.6) * k; // a little closer, so the edge of the frame stays covered
  var p = (uv - 0.5) * F.film / (1.0 + 2.0 * reach);
  p = vec2f(p.x * cos(angle) - p.y * sin(angle), p.x * sin(angle) + p.y * cos(angle));
  return src(p / F.film + 0.5 - px(vec2f(wave(t, 3.0), wave(t, 47.0)) * P.distance * k));
}

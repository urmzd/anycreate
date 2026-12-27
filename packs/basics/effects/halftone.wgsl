fn effect(uv: vec2f) -> vec4f {
  let c = src(uv);
  let r = turn(P.angle);
  let p = uv * F.film;
  let turned = vec2f(p.x * r.x + p.y * r.y, p.y * r.x - p.x * r.y) / P.size;
  let cell = floor(turned) + 0.5;
  let middle = vec2f(cell.x * r.x - cell.y * r.y, cell.x * r.y + cell.y * r.x) * P.size / F.film;
  let there = src(middle); // every dot reads the picture at its own middle
  let dark = 1.0 - luma(there.rgb / max(there.a, 1e-4));
  let edge = length(turned - cell) - sqrt(clamp(dark, 0.0, 1.0)) * 0.72;
  let ink = clamp(0.5 - edge * P.size / F.pixel, 0.0, 1.0);
  return vec4f(mix(c.rgb, mix(P.paper.rgb, P.ink.rgb, ink) * c.a, clamp(P.amount, 0.0, 1.0)), c.a);
}

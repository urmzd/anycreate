fn effect(uv: vec2f) -> vec4f {
  let o = px(turn(P.angle) * P.distance * P.amount);
  let r = src(uv + o);
  let g = src(uv);
  let b = src(uv - o);
  return vec4f(r.r, g.g, b.b, max(g.a, max(r.a, b.a)));
}

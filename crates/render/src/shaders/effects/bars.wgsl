fn effect(uv: vec2f) -> vec4f {
  let c = src(uv);
  let shape = F.film.x / F.film.y;
  let open = min(vec2f(P.ratio / shape, shape / P.ratio), vec2f(1.0)); // the open part, as a part of the frame
  let half = mix(vec2f(1.0), open, clamp(P.amount, 0.0, 1.0)) * 0.5;
  let away = (abs(uv - 0.5) - half) * F.film / F.pixel;
  let k = clamp(max(away.x, away.y) + 0.5, 0.0, 1.0) * P.color.a;
  return vec4f(mix(c.rgb, P.color.rgb, k), mix(c.a, 1.0, k));
}

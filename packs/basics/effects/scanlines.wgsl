fn effect(uv: vec2f) -> vec4f {
  let k = clamp(P.amount, 0.0, 1.0);
  let p = uv * 2.0 - 1.0;
  let bent = p * (1.0 + dot(p.yx, p.yx) * P.curve * k) * 0.5 + 0.5;
  let away = max(abs(bent.x - 0.5), abs(bent.y - 0.5));
  let glass = 1.0 - smoothstep(0.497, 0.503, away) * step(0.0001, P.curve * k);
  let shift = px(vec2f(2.5 * k, 0.0));
  let c = vec4f(src(bent + shift).r, src(bent).g, src(bent - shift).b, src(bent).a);
  let line = 0.5 + 0.5 * cos(bent.y * F.film.y / max(P.gap, F.pixel * 2.0) * 6.2831853);
  return vec4f(c.rgb * (1.0 - P.strength * k * 0.75 * line) * (1.0 + 0.25 * P.strength * k) * glass, max(c.a, k));
}

// An effect is one function. src(uv) is the picture, P has the options, F has the frame.
// P.amount goes from 0 to 1, so the effect can fade and hit on a beat.
fn effect(uv: vec2f) -> vec4f {
  let r = turn(P.angle * P.amount);
  let p = (uv - 0.5) * F.film;
  return src(vec2f(p.x * r.x + p.y * r.y, p.y * r.x - p.x * r.y) / F.film + 0.5);
}

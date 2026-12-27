fn effect(uv: vec2f) -> vec4f {
  let s = P.strength * P.amount;
  let start = random2(uv * F.film) - 0.5;
  var sum = vec4f(0.0);
  for (var i = 0.0; i < 32.0; i += 1.0) {
    let z = 1.0 + s * (i + 0.5 + start) / 32.0;
    sum += src((uv - P.center) / z + P.center);
  }
  return sum / 32.0;
}

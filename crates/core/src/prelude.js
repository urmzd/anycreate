// The film language. It runs before every film script and defines the global functions.
// A film script calls these functions. __finish() then turns the calls into plain data for the renderer.
// Names, defaults and limits come from library.json, so the script, the menu and the docs always agree.
(() => {
  'use strict';
  const LIB = JSON.parse(__library);
  // The host functions stay in here. A script and a pack cannot call them.
  const FILM = __film;
  const readFile = __read, hearFile = __hear, readPack = __pack, filled = JSON.parse(__inputs);
  for (const k of ['__film', '__library', '__read', '__hear', '__pack', '__inputs', 'eval', 'Function']) delete globalThis[k];
  // Code that is made from text has no file and no line, so the checks below could not see where it comes from.
  for (const f of [function () {}, async function () {}, function* () {}, async function* () {}]) Object.defineProperty(Object.getPrototypeOf(f), 'constructor', { value: undefined });
  const HERE = 'anycreate:prelude';

  // ---------- Errors that name the line of the film ----------
  function place(stack) {
    for (const row of String(stack ?? '').split('\n')) {
      const m = row.match(/([^()\s]+?):(\d+)(?::\d+)?\)?\s*$/);
      if (m && !m[1].startsWith('anycreate:') && m[1] !== 'native' && m[1] !== '<input>') return { file: m[1], line: +m[2] };
    }
    return { file: null, line: null };
  }
  const where = () => { const { stack } = new Error(); return { ...place(stack), called: caller(stack) }; };
  // The outermost line of the film. With a helper such as shot(), it is the line that calls the helper.
  function caller(stack) {
    let line = null;
    for (const row of String(stack).split('\n')) { const m = row.match(/([^()\s]+?):(\d+)(?::\d+)?\)?\s*$/); if (m && m[1] === FILM) line = +m[2]; }
    return line;
  }
  function fail(message, spot = where()) {
    const e = new Error(message);
    e.film = spot;
    throw e;
  }
  const show = (v) => (typeof v === 'string' ? `'${v}'` : typeof v === 'function' ? 'a function' : v === undefined ? 'nothing' : JSON.stringify(v));

  // The closest known name, for "Did you mean"
  function distance(a, b) {
    let row = Array.from({ length: b.length + 1 }, (_, i) => i);
    for (let i = 1; i <= a.length; i++) {
      const next = [i];
      for (let j = 1; j <= b.length; j++) next[j] = Math.min(next[j - 1] + 1, row[j] + 1, row[j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1));
      row = next;
    }
    return row[b.length];
  }
  function hint(word, names) {
    const [best] = names.map((n) => [distance(String(word).toLowerCase(), n.toLowerCase()), n]).sort((p, q) => p[0] - q[0]);
    return best && best[0] <= Math.max(2, Math.floor(best[1].length / 3)) ? ` Did you mean '${best[1]}'?` : ` It has: ${names.join(', ')}.`;
  }
  function known(kind, given, spec, spot) {
    if (given === null || typeof given !== 'object' || Array.isArray(given)) fail(`${kind} takes its options in braces: ${kind}({ ... }). It got ${show(given)}.`, spot);
    for (const k of Object.keys(given)) if (!Object.hasOwn(spec, k)) fail(`${kind} has no option '${k}'.${hint(k, Object.keys(spec))}`, spot);
  }

  // ---------- Small tools ----------
  const clamp = (v, a = 0, b = 1) => Math.min(b, Math.max(a, v));
  const EASE = {
    linear: (k) => k,
    in: (k) => k ** 3,
    out: (k) => 1 - (1 - k) ** 3,
    inOut: (k) => (k < 0.5 ? 4 * k ** 3 : 1 - (-2 * k + 2) ** 3 / 2),
    back: (k) => 1 + 2.5 * (k - 1) ** 3 + 1.5 * (k - 1) ** 2,
    spring: (k) => (k >= 1 ? 1 : 1 - Math.exp(-7 * k) * Math.cos(11 * k)),
    hold: (k) => (k >= 1 ? 1 : 0),
  };
  const random = (seed = 0) => { const s = Math.sin(seed * 127.1 + 311.7) * 43758.5453; return s - Math.floor(s); };
  const noise = (t, seed = 0) => { const i = Math.floor(t), k = t - i, s = k * k * (3 - 2 * k); return (random(i + seed * 57.3) * (1 - s) + random(i + 1 + seed * 57.3) * s) * 2 - 1; };
  let dice = 0x2f6e2b1; // Math.random gives the same numbers on every run, so a film never changes by itself
  Math.random = () => { dice = (dice + 0x6d2b79f5) | 0; let t = Math.imul(dice ^ (dice >>> 15), 1 | dice); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };

  function rgba(v, what, spot) {
    if (Array.isArray(v) && (v.length === 3 || v.length === 4) && v.every(Number.isFinite)) return [v[0], v[1], v[2], v[3] ?? 1];
    if (typeof v === 'string') {
      const h = v.trim().replace(/^#/, '');
      const full = h.length === 3 || h.length === 4 ? [...h].map((c) => c + c).join('') : h;
      if (/^([0-9a-f]{6}|[0-9a-f]{8})$/i.test(full)) return [0, 2, 4, 6].map((i) => (i < full.length ? parseInt(full.slice(i, i + 2), 16) / 255 : 1));
    }
    return fail(`${what} must be a colour such as '#d4af37'. It got ${show(v)}.`, spot);
  }
  function blend(a, b, k) {
    if (typeof a === 'number' && typeof b === 'number') return a + (b - a) * k;
    if (typeof a === 'string' || typeof b === 'string') { const p = rgba(a, 'mix'), q = rgba(b, 'mix'); return p.map((v, i) => v + (q[i] - v) * k); }
    if (Array.isArray(a) && Array.isArray(b) && a.length === b.length) return a.map((v, i) => blend(v, b[i], k));
    return fail(`Both values must have the same form. It got ${show(a)} and ${show(b)}.`);
  }

  // ---------- Values that change over time ----------
  function points(kind, list, spot) {
    if (list.length === 1 && Array.isArray(list[0]) && Array.isArray(list[0][0])) list = list[0];
    if (!list.length) fail(`${kind} needs at least one key, for example ${kind}([0, 0], [1, 1]).`, spot);
    list.forEach((k, i) => {
      if (!Array.isArray(k) || k.length < 2 || !Number.isFinite(k[0])) fail(`Each key is [second, value]. Key ${i + 1} is ${show(k)}.`, spot);
      if (i && k[0] < list[i - 1][0]) fail(`Keys must be in time order. ${k[0]} comes after ${list[i - 1][0]}.`, spot);
    });
    return list;
  }
  function keys(...list) {
    const spot = where();
    const K = points('keys', list, spot);
    const eases = K.map((k) => {
      const e = k[2] ?? 'inOut';
      if (typeof e === 'function') return e;
      if (!Object.hasOwn(EASE, e)) fail(`There is no ease '${e}'.${hint(e, LIB.eases)}`, spot);
      return EASE[e];
    });
    const f = (t) => {
      if (t <= K[0][0]) return K[0][1];
      for (let i = 1; i < K.length; i++) if (t < K[i][0]) return blend(K[i - 1][1], K[i][1], eases[i]((t - K[i - 1][0]) / (K[i][0] - K[i - 1][0])));
      return K.at(-1)[1];
    };
    f.keys = K.map((k) => k[0]);
    return f;
  }
  // One smooth line through the keys. It never goes past a key, so a clip never runs backwards by accident.
  function curve(...list) {
    const K = points('curve', list, where());
    const wide = Array.isArray(K[0][1]);
    const x = K.map((k) => k[0]);
    const n = K.length;
    const line = (y) => {
      if (n === 1) return () => y[0];
      const h = [], d = [], m = [];
      for (let i = 0; i < n - 1; i++) { h[i] = Math.max(1e-9, x[i + 1] - x[i]); d[i] = (y[i + 1] - y[i]) / h[i]; }
      const end = (h0, h1, d0, d1) => { let s = ((2 * h0 + h1) * d0 - h0 * d1) / (h0 + h1); if (Math.sign(s) !== Math.sign(d0)) s = 0; else if (Math.sign(d0) !== Math.sign(d1) && Math.abs(s) > 3 * Math.abs(d0)) s = 3 * d0; return s; };
      m[0] = n > 2 ? end(h[0], h[1], d[0], d[1]) : d[0];
      m[n - 1] = n > 2 ? end(h[n - 2], h[n - 3], d[n - 2], d[n - 3]) : d[0];
      for (let i = 1; i < n - 1; i++) { const a = 2 * h[i] + h[i - 1], b = h[i] + 2 * h[i - 1]; m[i] = d[i - 1] * d[i] <= 0 ? 0 : (a + b) / (a / d[i - 1] + b / d[i]); }
      return (t) => {
        if (t <= x[0]) return y[0];
        if (t >= x[n - 1]) return y[n - 1];
        let i = 0; while (t >= x[i + 1]) i++;
        const k = (t - x[i]) / h[i], k2 = k * k, k3 = k2 * k;
        return (2 * k3 - 3 * k2 + 1) * y[i] + (k3 - 2 * k2 + k) * h[i] * m[i] + (-2 * k3 + 3 * k2) * y[i + 1] + (k3 - k2) * h[i] * m[i + 1];
      };
    };
    const lines = wide ? K[0][1].map((_, j) => line(K.map((k) => k[1][j]))) : [line(K.map((k) => k[1]))];
    const f = (t) => (wide ? lines.map((l) => l(t)) : lines[0](t));
    f.keys = x;
    return f;
  }
  // Speed before, on and after one hit. The frame of the hit stays on the hit.
  function ramp(given = {}) {
    const spot = where();
    known('ramp', given, { hit: 1, frame: 1, speeds: 1 }, spot);
    const { hit, frame, speeds = [1.2, 0.2, 0.7] } = given;
    if (!Number.isFinite(hit) || !Number.isFinite(frame)) fail('ramp needs hit (film seconds) and frame (seconds in the clip): ramp({ hit: 2, frame: 1.3 }).', spot);
    if (!Array.isArray(speeds) || speeds.length !== 3 || !speeds.every(Number.isFinite)) fail('ramp speeds are three numbers: before, on and after the hit.', spot);
    const f = (t, { at, to }) => { // the exact area under a speed line that bends once, on the hit
      const edge = t < hit ? at : to, far = t < hit ? speeds[0] : speeds[2], d = t - hit, length = Math.abs(edge - hit) || 1;
      const here = speeds[1] + (far - speeds[1]) * clamp(Math.abs(d) / length);
      return frame + (d * (speeds[1] + here)) / 2;
    };
    f.keys = [hit];
    return f;
  }

  // ---------- Packs ----------
  const packs = {}, fonts = [], trusted = new Set();
  let inside = null; // the pack whose code runs now
  let around = { at: 0, to: null }; // the span of the part or the group whose layers are made now
  let sized = null; // the first part that read the size of the film
  function packOf(name) {
    if (!packs[name]) {
      const p = JSON.parse(readPack(name));
      if (p.error) fail(p.error);
      packs[name] = p;
      for (const f of p.manifest.fonts ?? []) fonts.push(p.base + f);
    }
    return packs[name];
  }
  // Pack code can use its own files, and the files that the film handed to it. Nothing else.
  function own(path, spot) {
    const pack = inside ?? spot.file?.match(/^pack:([^/]+)/)?.[1];
    if (!pack || trusted.has(path)) return path;
    const { base } = packOf(pack);
    if (/(^|[\\/])\.\.([\\/]|$)/.test(path) || !base) fail(`The pack ${pack} asked for '${path}'. A pack can only use its own files.`, spot);
    return path.startsWith(base) ? path : /^[\\/]/.test(path) || /^[a-z]:/i.test(path) ? fail(`The pack ${pack} asked for '${path}'. A pack can only use its own files.`, spot) : base + path;
  }
  const words = (name) => cap(name.replace(/([A-Z])/g, ' $1').toLowerCase());

  // ---------- The film ----------
  let settings = null, settingsSpot = null;
  const top = [], markers = [], sounds = [], grids = [];
  let list = top;

  function film(given = {}) {
    const spot = where();
    known('film', given, LIB.film.options, spot);
    if (inside) fail(`The pack ${inside} calls film. Only a film or a template can.`, spot);
    if (settings) fail(`film is already set on line ${settingsSpot.line}. Call it once.`, spot);
    if (sized) fail(`Call film before ${sized.name} on line ${sized.spot.line}. A part of a pack reads the size of the film.`, spot);
    settings = given; settingsSpot = spot;
  }
  // What a person can fill in. Values come from the command line, or stay at their defaults.
  const asked = [];
  function inputs(spec) {
    const spot = where();
    if (asked.length) fail('inputs is already used. Call it once.', spot);
    if (spec === null || typeof spec !== 'object') fail("inputs needs its fields in braces: inputs({ title: { type: 'text', default: 'Hello' } }).", spot);
    const out = {};
    for (const [k, o] of Object.entries(spec)) {
      if (!['text', 'number', 'color', 'vec2', 'flag', 'choice', 'path', 'list'].includes(o?.type)) fail(`The input ${k} needs a type: text, number, color, vec2, flag, choice, path or list.`, spot);
      if (o.default === undefined) fail(`The input ${k} needs a default, so the template also runs on its own.`, spot);
      let v = filled[k] ?? o.default;
      if (typeof v === 'string' && o.type !== 'text' && o.type !== 'path' && o.type !== 'choice' && o.type !== 'color') { // text from the command line
        if (o.type === 'number') v = Number(v);
        else if (o.type === 'flag') v = v === 'true' ? true : v === 'false' ? false : v;
        else try { v = JSON.parse(v.startsWith('[') ? v : `[${v}]`); } catch { fail(`The input ${k} cannot be read: ${show(v)}.`, spot); }
      }
      if (o.type === 'list') { if (!Array.isArray(v)) fail(`The input ${k} must be a list. It got ${show(v)}.`, spot); }
      else if (['number', 'color', 'vec2'].includes(o.type)) { check(o, one(o.type, v, `The input ${k}`, spot), `The input ${k}`, spot); }
      else v = fixed(o, v, `The input ${k}`, spot);
      out[k] = v;
      asked.push({ name: k, type: o.type, about: String(o.about ?? ''), value: v });
    }
    for (const k of Object.keys(filled)) if (!Object.hasOwn(spec, k)) fail(`This film has no input '${k}'.${hint(k, Object.keys(spec))}`, spot);
    return out;
  }
  function marker(at, name = '') {
    if (!Number.isFinite(at)) fail(`marker needs a film second first: marker(2, 'The drop'). It got ${show(at)}.`);
    markers.push({ at, name: String(name), line: where().line });
    return at;
  }
  function beats(given = {}) {
    const spot = where();
    known('beats', given, { bpm: 1, offset: 1, from: 1, to: 1 }, spot);
    const { bpm, offset = 0, from = null, to = null } = given;
    if (!(bpm > 0)) fail('beats needs the speed of the song: beats({ bpm: 120 }).', spot);
    const length = 60 / bpm;
    const beat = (n = 0) => offset + n * length;
    Object.defineProperty(beat, 'length', { value: length });
    beat.every = (step = 1, first = 0, last = Infinity) => { const end = Math.min(last, 100000), r = []; for (let n = first; n <= end && r.length < 10000; n += step) { const t = beat(n); if (t > (to ?? 3600)) break; r.push(t); } return r; };
    beat.near = (t) => beat(Math.round((t - offset) / length));
    grids.push({ offset, length, from, to });
    return beat;
  }
  function audio(file, given = {}) {
    const spot = where();
    if (file !== null && typeof file === 'object') { given = file; file = given.file; }
    known('audio', given, LIB.audio, spot);
    if (typeof file !== 'string') fail(`audio needs a file first: audio('song.wav'). It got ${show(file)}.`, spot);
    return addSound({ ...given, file }, spot);
  }
  // A sound, as something the picture can follow. Every time that goes in or comes out is a film second.
  function addSound(given, spot) {
    given = { ...given, file: own(given.file, spot) };
    const start = given.start ?? 0, speed = given.speed ?? 1, at = given.at ?? 0;
    if (given.to != null && given.for != null) fail('audio has both to and for. Keep one.', spot);
    sounds.push({ given, spot });
    let heard = null;
    const listen = () => { if (!heard) { const r = JSON.parse(hearFile(given.file)); if (r.error) fail(`audio('${given.file}'): ${r.error}`, spot); heard = r; } return heard; };
    const film = (s) => at + (s - start) / speed, source = (t) => start + (t - at) * speed;
    const BANDS = ['all', 'low', 'mid', 'high'];
    const sound = {
      at,
      // How loud the sound is at a film second, 0 to 1. 1 is the loudest moment of the file.
      level: (t, band = 'all') => {
        if (!BANDS.includes(band)) fail(`level listens to all, low, mid or high. It got ${show(band)}.`);
        const h = listen(), l = h.levels[band], x = source(t) * h.rate, i = Math.floor(x);
        return t < at || i < 0 || i >= l.length ? 0 : l[i] + ((l[i + 1] ?? l[i]) - l[i]) * (x - i);
      },
      // The film seconds where something in the sound starts, such as a drum.
      hits: (o = {}) => {
        known('hits', o, { from: 1, to: 1, strength: 1, apart: 1 });
        const { from = at, to = Infinity, strength = 0.3, apart = 0 } = o;
        let last = -Infinity;
        return listen().hits.filter(([, k]) => k >= strength).map(([s]) => film(s)).filter((t) => t >= Math.max(from, at) - 1e-6 && t <= to && t - last >= apart - 1e-6 && ((last = t), true)).map(tidy);
      },
      // The closest start to a film second.
      near: (t, strength = 0.3) => { const l = sound.hits({ strength }); return l.length ? l.reduce((a, b) => (Math.abs(b - t) < Math.abs(a - t) ? b : a)) : t; },
    };
    return sound;
  }

  // ---------- Layers ----------
  const COMMON = LIB.common;
  const specs = {};
  for (const [kind, l] of Object.entries(LIB.layers)) specs[kind] = { ...COMMON, ...l.options };

  function add(kind, given, spot, children) {
    known(kind, given, specs[kind], spot);
    if (given.to != null && given.for != null) fail(`${kind} has both to and for. Keep one.`, spot);
    if (kind === 'video' || kind === 'image') given = { ...given, file: typeof given.file === 'string' ? own(given.file, spot) : given.file };
    if (given.mask?.video || given.mask?.image) given = { ...given, mask: { ...given.mask, ...(given.mask.video ? { video: own(String(given.mask.video), spot) } : { image: own(String(given.mask.image), spot) }) } };
    const layer = { kind, given, spot, children, spec: specs[kind], pack: inside };
    list.push(layer);
    return layer;
  }
  // The main option can come first: solid('#fff'), text('Hello', { ... })
  function maker(kind, main) {
    const type = specs[kind][main].type;
    const isMain = (v) => (type === 'color' ? typeof v === 'string' || Array.isArray(v) || typeof v === 'function' : type === 'text' || type === 'path' ? typeof v === 'string' : Array.isArray(v) || typeof v === 'number' || typeof v === 'function');
    return (first, second) => {
      const spot = where();
      if (first?.[made] || first?.[heardAs]) first = [first]; // adjustment(blur(8)) without the list
      if (first === undefined) { if (type === 'path' || type === 'text') fail(`${kind} needs ${type === 'path' ? "a file first: " + kind + "('clip.mp4')" : "words first: text('Hello')"}.`, spot); return void add(kind, {}, spot); }
      if (isMain(first)) return void add(kind, { ...(second ?? {}), [main]: first }, spot);
      if (type === 'path' && !first?.[main]) fail(`${kind} needs a file first: ${kind}('clip.mp4').`, spot);
      add(kind, first, spot);
    };
  }
  function group(a, b) {
    const spot = where();
    const [fill, given] = typeof a === 'function' ? [a, b ?? {}] : [b, a ?? {}];
    if (typeof fill !== 'function') fail('group needs a function that adds its layers: group(() => { text("Hello"); }).', spot);
    const layer = add('group', given, spot, []);
    const at = Number.isFinite(given.at) ? given.at : around.at;
    within(layer, { at, to: Number.isFinite(given.to) ? given.to : Number.isFinite(given.for) ? at + given.for : around.to }, inside, fill);
  }
  // Runs a function whose layers go into another layer
  function within(layer, span, pack, fill) {
    const before = [list, around, inside];
    [list, around, inside] = [layer.children, span, pack];
    try { fill(); } finally { [list, around, inside] = before; }
  }

  // A part of a pack: a function with checked options that fills a group.
  globalThis.__part = (pack, name, draw) => {
    const { manifest, base } = packOf(pack), e = manifest.parts[name], spec = { ...COMMON, ...e.options };
    if (typeof draw !== 'function') fail(`${e.file} of the pack ${pack} must export a function: export default ({ ... }) => { ... }.`, { file: `pack:${pack}/${e.file}`, line: 1 });
    return (first, second) => {
      const spot = where();
      const plain = first === undefined || (first !== null && typeof first === 'object' && !Array.isArray(first) && !first[made]);
      if (!plain && !e.main) fail(`${name} takes its options in braces: ${e.snippet}`, spot);
      const given = plain ? first ?? {} : { ...(second ?? {}), [e.main]: first };
      known(name, given, spec, spot);
      if (given.to != null && given.for != null) fail(`${name} has both to and for. Keep one.`, spot);
      if (!settings) sized ??= { name, spot };
      const options = {};
      for (const [k, o] of Object.entries(e.options)) {
        const v = given[k] ?? o.default;
        if (v == null) options[k] = null;
        else if (typeof v === 'function' && ['number', 'vec2', 'color'].includes(o.type)) { if (o.fixed) fail(`${name} ${k} cannot change over time. Give it one value.`, spot); options[k] = v; }
        else if (['number', 'vec2', 'color'].includes(o.type)) { check(o, one(o.type, v, `${name} ${k}`, spot), `${name} ${k}`, spot); options[k] = v; }
        else if (o.type === 'list') { if (!Array.isArray(v)) fail(`${name} ${k} must be a list. It got ${show(v)}.`, spot); options[k] = v; }
        else options[k] = fixed(o, v, `${name} ${k}`, spot);
        if (o.type === 'path' && given[k] != null) trusted.add(options[k]);
      }
      const at = given.at ?? around.at, end = settings?.duration ?? around.to;
      const to = given.to ?? (given.for != null ? at + given.for : e.length != null ? Math.min(at + e.length, around.to ?? end ?? Infinity) : around.to ?? end ?? at + 4);
      if (!Number.isFinite(at) || !(to > at)) fail(`${name} starts at ${show(at)} s and ends at ${show(to)} s. The end must come later.`, spot);
      const shared = Object.fromEntries(Object.entries(given).filter(([k]) => Object.hasOwn(COMMON, k) && k !== 'for'));
      const layer = add('group', { name: words(name), ...shared, at, to }, spot, []);
      layer.part = `${pack}/${name}`;
      const [w, h] = one('vec2', settings?.size ?? LIB.film.options.size.default, 'film size', spot);
      const film = { size: [w, h], width: w, height: h, middle: [w / 2, h / 2], unit: Math.min(w, h) / 1080, wide: w > h, fps: settings?.fps ?? LIB.film.options.fps.default };
      const asset = (file) => { if (!base) fail(`The pack ${pack} has no files.`, spot); return own(String(file), { file: `pack:${pack}/${e.file}` }); };
      within(layer, { at, to }, pack, () => draw({ ...options, at, to, length: to - at, film, asset }));
    };
  };
  globalThis.__packEffect = (pack, name) => { const p = packOf(pack); return effectOf(`${pack}/${name}`, p.manifest.effects[name], p.code[name]); };
  globalThis.__packLook = (pack, name) => { const l = packOf(pack).manifest.looks[name]; return (given = {}) => { const spot = where(); known(name, given, LIB.hit, spot); return lookOf(l, given, spot); }; };

  // ---------- Effects ----------
  const made = Symbol('effect'), moved = Symbol('move'), heardAs = Symbol('sound effect');
  function soundEffect(kind) {
    const e = LIB.soundEffects[kind];
    return (first = {}, second = {}) => {
      const spot = where();
      const plain = first !== null && typeof first === 'object' && !Array.isArray(first);
      if (!plain && !e.main) fail(`${kind} takes its options in braces: ${e.snippet}.`, spot);
      const given = plain ? first : { ...second, [e.main]: first };
      known(kind, given, e.options, spot);
      return { [heardAs]: true, kind, given, spec: e.options, spot };
    };
  }
  const effect = (kind) => effectOf(kind, LIB.effects[kind]);
  function effectOf(kind, e, code) {
    const spec = { ...LIB.hit, ...e.options };
    return (first = {}, second = {}) => {
      const spot = where();
      const plain = first !== null && typeof first === 'object' && !Array.isArray(first);
      if (!plain && !e.main) fail(`${kind} takes its options in braces: ${e.snippet}.`, spot);
      const given = plain ? first : { ...second, [e.main]: first };
      known(kind, given, spec, spot);
      return { [made]: true, kind, given, spec, spot, hit: { up: LIB.hit.up.default, down: LIB.hit.down.default, ...(e.hit ?? {}) }, passes: e.passes ?? 1, ...(code && { code }) };
    };
  }
  function shader(code, params = {}) {
    const spot = where();
    if (typeof code !== 'string' || !/fn\s+effect\s*\(/.test(code)) fail('shader needs WGSL code with a function named effect: fn effect(uv: vec2f) -> vec4f { ... }.', spot);
    const spec = { ...LIB.hit }, given = {};
    for (const [k, v] of Object.entries(params)) {
      if (Object.hasOwn(LIB.hit, k)) { given[k] = v; continue; }
      if (!/^[a-z][A-Za-z0-9]*$/.test(k)) fail(`'${k}' cannot be a name in a shader. Use letters and numbers.`, spot);
      const sample = typeof v === 'function' ? v(0, { at: 0, to: 1, local: 0, progress: 0 }) : v;
      const type = typeof sample === 'string' || (Array.isArray(sample) && sample.length > 2) ? 'color' : Array.isArray(sample) ? 'vec2' : 'number';
      spec[k] = { type, default: 0 }; given[k] = v;
    }
    return { [made]: true, kind: 'shader', code, given, spec, spot, hit: { up: LIB.hit.up.default, down: LIB.hit.down.default }, passes: 1 };
  }
  function look(name, given = {}) {
    const spot = where();
    if (!Object.hasOwn(LIB.looks, name)) fail(`There is no look '${name}'.${hint(name, Object.keys(LIB.looks))}`, spot);
    known('look', given, LIB.hit, spot);
    return lookOf(LIB.looks[name], given, spot);
  }
  function lookOf(l, given, spot) {
    return [effects.grade({ ...l.grade, ...given }), effects.vignette({ ...l.vignette, ...given })].map((e) => ({ ...e, spot }));
  }
  const SIDES = { left: [-1, 0], right: [1, 0], top: [0, -1], bottom: [0, 1] };
  function slide(side = 'right', time = 0.24) {
    if (!Object.hasOwn(SIDES, side)) fail(`slide comes from a side: left, right, top or bottom. It got ${show(side)}.`);
    if (!(time > 0)) fail(`slide needs a time above 0 seconds. It got ${show(time)}.`);
    return { [moved]: true, side: SIDES[side], time };
  }

  // ---------- From calls to plain data ----------
  const WIDTH = { number: 1, vec2: 2, color: 4 };
  const tidy = (v) => Math.round(v * 1e5) / 1e5;

  function one(type, v, what, spot) {
    if (type === 'color') return rgba(v, what, spot);
    if (type === 'vec2') {
      if (Number.isFinite(v)) return [v, v];
      if (Array.isArray(v) && v.length === 2 && v.every(Number.isFinite)) return v;
      return fail(`${what} must be two numbers, for example [540, 960]. It got ${show(v)}.`, spot);
    }
    if (Number.isFinite(v)) return [v];
    return fail(`${what} must be a number. It got ${typeof v === 'number' ? String(v) : show(v)}.`, spot);
  }
  function check(o, v, what, spot) {
    if (o.type !== 'number') return v;
    // A sum such as 0.1 + 0.2 can pass a limit by a hair. That is not a mistake.
    if (o.min != null && v[0] < o.min && v[0] > o.min - 1e-4) return [o.min];
    if (o.max != null && v[0] > o.max && v[0] < o.max + 1e-4) return [o.max];
    if (o.min != null && v[0] < o.min) fail(`${what} must be ${o.min} or more. It got ${tidy(v[0])}.`, spot);
    if (o.max != null && v[0] > o.max) fail(`${what} must be ${o.max} or less. It got ${tidy(v[0])}.`, spot);
    return v;
  }
  // A track holds one value, or one value for each frame of its span
  function track(o, value, what, span, spot, F) {
    if (typeof value !== 'function') return { from: 0, values: check(o, one(o.type, value, what, spot), what, spot).map(tidy) };
    if (o.fixed) fail(`${what} cannot change over time. Give it one value.`, spot);
    const first = Math.max(0, Math.ceil(span.at * F.fps - 1e-6)), last = Math.max(first, Math.ceil(span.to * F.fps - 1e-6) - 1);
    const values = [];
    for (let n = first; n <= last; n++) {
      const t = n / F.fps;
      let v;
      try { v = value(t, { at: span.at, to: span.to, local: t - span.at, progress: clamp((t - span.at) / (span.to - span.at || 1)) }); }
      catch (e) { if (e.film) throw e; const p = place(e.stack); fail(`${what}: ${e.message}`, p.line ? p : spot); }
      for (const q of check(o, one(o.type, v, `${what} at ${tidy(t)} s`, spot), `${what} at ${tidy(t)} s`, spot)) values.push(tidy(q));
    }
    const w = WIDTH[o.type];
    if (values.every((v, i) => v === values[i % w])) return { from: 0, values: values.slice(0, w), ...(value.keys && { keys: value.keys }) };
    return { from: first, values, ...(value.keys && { keys: value.keys }) };
  }
  function fixed(o, value, what, spot) {
    switch (o.type) {
      case 'number': return check(o, one('number', value, what, spot), what, spot)[0];
      case 'flag': if (typeof value !== 'boolean') fail(`${what} must be true or false. It got ${show(value)}.`, spot); return value;
      case 'text': case 'path': if (typeof value !== 'string') fail(`${what} must be text in quotes. It got ${show(value)}.`, spot); return value;
      case 'choice': if (!o.choices.includes(value)) fail(`${what} cannot be ${show(value)}.${hint(value, o.choices)}`, spot); return value;
      case 'times': { const l = Array.isArray(value) ? value : [value]; if (!l.every(Number.isFinite)) fail(`${what} must be seconds, for example [1, 2.5]. It got ${show(value)}.`, spot); return [...l].sort((a, b) => a - b); }
      default: return value;
    }
  }

  function finishEffect(e, span, F, owner) {
    if (e?.[heardAs]) fail(`${e.kind} is a sound effect. Put it in the effects of an audio.`, e.spot);
    if (!e?.[made]) fail(`${owner} effects must be a list of effects, for example [blur(20), grain(5)]. It got ${show(e)}.`, e?.spot);
    const get = (k) => e.given[k] ?? (k in e.hit ? e.hit[k] : e.spec[k].default);
    const at = e.given.at == null ? null : fixed(LIB.hit.at, e.given.at, `${e.kind} at`, e.spot);
    let amount = e.given.amount ?? 1;
    if (at) {
      const up = fixed(LIB.hit.up, get('up'), `${e.kind} up`, e.spot), down = fixed(LIB.hit.down, get('down'), `${e.kind} down`, e.spot), base = amount;
      const f = (t, info) => {
        let k = 0;
        for (const h of at) { const d = (t - h) * F.fps + 1e-4; k = Math.max(k, d < 0 ? (up && d > -up ? 1 + d / up : 0) : Math.max(0, 1 - d / down) ** 2); }
        return k * (typeof base === 'function' ? base(t, info) : base);
      };
      f.keys = at;
      amount = f;
    }
    const params = [{ name: 'amount', width: 1, ...track(LIB.hit.amount, amount, `${e.kind} amount`, span, e.spot, F) }];
    for (const [k, o] of Object.entries(e.spec)) {
      if (Object.hasOwn(LIB.hit, k)) continue;
      params.push({ name: k, width: WIDTH[o.type], ...track(o, e.given[k] ?? o.default, `${e.kind} ${k}`, span, e.spot, F) });
    }
    return { kind: e.kind, line: e.spot.line, passes: e.passes, params, ...(e.code && { code: e.code }), ...(at && { at }) };
  }

  function finishLayer(l, F, parent) {
    const before = inside;
    inside = l.pack ?? null; // a value of a pack layer is still code of the pack
    try { return finishOne(l, F, parent); } finally { inside = before; }
  }
  function finishOne(l, F, parent) {
    const { kind, given: g, spec, spot } = l;
    const what = (k) => `${kind} ${k}`;
    const at = g.at == null ? parent.at : fixed(spec.at, g.at, what('at'), spot);
    const to = g.to != null ? fixed(spec.to, g.to, what('to'), spot) : g.for != null ? at + fixed(spec.for, g.for, what('for'), spot) : parent.to;
    if (!(to > at)) fail(`${kind} starts at ${tidy(at)} s and ends at ${tidy(to)} s. The end must come later.`, spot);
    const span = { at: Math.max(at, 0), to: Math.min(to, F.duration) };
    const live = { at, to };
    const T = (k, fallback) => track(spec[k], g[k] ?? fallback ?? spec[k].default, what(k), { at, to: Math.max(at, span.to) }, spot, F);
    const V = (k) => { const v = g[k] ?? spec[k].default; return v == null ? null : fixed(spec[k], v, what(k), spot); };

    const [W, H] = F.size, middle = [W / 2, H / 2];
    let position = g.position ?? middle, opacity = g.opacity ?? 1;
    const effects = [g.effects ?? []].flat(Infinity);
    const fadeIn = V('fadeIn'), fadeOut = V('fadeOut');
    const call = (v, t, i) => (typeof v === 'function' ? v(t, i) : v);
    if (fadeIn || fadeOut) {
      const base = opacity;
      opacity = (t, i) => call(base, t, i) * (fadeIn ? clamp((t - at) / fadeIn) : 1) * (fadeOut ? clamp((to - t) / fadeOut) : 1);
      if (base.keys) opacity.keys = base.keys;
    }
    for (const [side, m] of [['enter', g.enter], ['leave', g.leave]]) {
      if (m == null) continue;
      if (!m[moved]) fail(`${what(side)} must be a move, for example slide('right'). It got ${show(m)}.`, spot);
      const base = position;
      const k = (t) => (side === 'enter' ? 1 - EASE.out(clamp((t - at) / m.time)) : EASE.in(clamp((t - (to - m.time)) / m.time)));
      position = (t, i) => { const p = one('vec2', call(base, t, i), what('position'), spot); return [p[0] + m.side[0] * W * k(t), p[1] + m.side[1] * H * k(t)]; };
      if (base.keys) position.keys = base.keys;
      const reach = m.side[0] ? W : H; // half a frame of travel: what a real shutter would smear
      const smear = globals.smear({ distance: (t) => (Math.abs(k(t + 0.5 / F.fps) - k(t - 0.5 / F.fps)) * reach) / 2, angle: m.side[0] ? 0 : 90 });
      effects.push({ ...smear, spot });
    }

    const o = { kind, name: V('name') ?? title(l), line: spot.line, called: spot.called, file: spot.file, at, to, on: V('on'), blend: V('blend'),
      position: track(spec.position, position, what('position'), { at, to: Math.max(at, span.to) }, spot, F), anchor: T('anchor'), scale: T('scale'), rotation: T('rotation'),
      opacity: track({ ...spec.opacity, min: null, max: null }, typeof opacity === 'function' ? Object.assign((t, i) => clamp(opacity(t, i)), { keys: opacity.keys }) : clamp(one('number', opacity, what('opacity'), spot)[0]), what('opacity'), { at, to: Math.max(at, span.to) }, spot, F),
      effects: effects.map((e) => finishEffect(e, { at, to: Math.max(at, span.to) }, F, kind)) };

    if (g.mask != null) o.mask = finishMask(g.mask, kind, live, span, spot, F);
    switch (kind) {
      case 'solid': o.color = T('color'); o.size = T('size', F.size); break;
      case 'gradient': {
        const c = g.colors ?? spec.colors.default;
        if (!Array.isArray(c) || c.length < 2 || c.length > 4) fail(`gradient colors must be a list of two to four colours. It got ${show(c)}.`, spot);
        o.colors = c.map((v, i) => track({ type: 'color' }, v, `gradient colour ${i + 1}`, live, spot, F));
        o.shape = V('shape'); o.angle = T('angle'); o.center = T('center'); o.size = T('size', F.size); break;
      }
      case 'video': case 'image':
        o.source = V('file'); o.fit = V('fit'); o.focus = T('focus'); o.zoom = T('zoom'); o.size = T('size', F.size);
        if (kind === 'video') {
          const start = V('start'), speed = g.speed ?? 1;
          if (g.time != null && g.speed != null) fail('video has both speed and time. Keep one.', spot);
          let time = g.time;
          if (time == null) {
            if (typeof speed === 'function') { // add up the speed, in small steps
              const step = 1 / (F.fps * 8); let t0 = at, sum = start;
              time = (t, i) => { while (t0 + step / 2 < t) { sum += speed(t0 + step / 2, i) * step; t0 += step; } return sum; };
              time.keys = speed.keys;
            } else { const s = one('number', speed, what('speed'), spot)[0]; time = (t) => start + (t - at) * s; }
          }
          o.time = track({ type: 'number' }, time, what('time'), { at, to: Math.max(at, span.to) }, spot, F);
          if (g.rate != null) o.rate = V('rate');
          if (V('sound')) {
            if (g.time != null || typeof speed === 'function') fail(`The sound of a clip needs one steady speed. Add it on its own with audio('${o.source}').`, spot);
            sounds.push({ given: { file: o.source, name: `${o.name} sound`, at, to: span.to, start, speed, fadeIn, fadeOut, on: o.on }, spot });
          }
        }
        break;
      case 'text':
        for (const k of ['text', 'size', 'font', 'weight', 'italic', 'align', 'lineHeight', 'spacing', 'upper', 'arrive', 'stagger', 'revealTime']) o[k === 'size' ? 'letterSize' : k] = V(k);
        o.width = V('width') ?? W * 0.88; o.color = T('color'); o.starts = V('starts');
        o.reveal = o.starts && g.reveal == null ? 'words' : V('reveal'); break;
      case 'rect': case 'ellipse': o.size = T('size'); o.color = T('color'); o.stroke = T('stroke'); if (kind === 'rect') o.radius = T('radius'); break;
      case 'group': if (l.part) o.part = l.part; o.layers = l.children.map((c) => finishLayer(c, F, live)); break;
    }
    return o;
  }
  function finishMask(m, kind, live, span, spot, F) {
    const what = `${kind} mask`;
    known(what, m, LIB.mask, spot);
    const S = LIB.mask, wide = { at: live.at, to: Math.max(live.at, span.to) };
    const T = (k, d) => track(S[k], m[k] ?? d ?? S[k].default, `${what} ${k}`, wide, spot, F);
    const o = { invert: fixed(S.invert, m.invert ?? false, `${what} invert`, spot) };
    if (m.video != null || m.image != null) return { ...o, matte: fixed(S.video, m.video ?? m.image, `${what} file`, spot), still: m.video == null };
    return { ...o, shape: fixed(S.shape, m.shape ?? 'ellipse', `${what} shape`, spot), position: T('position', [F.size[0] / 2, F.size[1] / 2]), size: T('size', [F.size[0] / 2, F.size[0] / 2]), radius: T('radius'), feather: T('feather') };
  }
  function finishSound({ given: g, spot }, F) {
    const A = LIB.audio, what = (k) => `audio ${k}`;
    const V = (k) => { const v = g[k] ?? A[k].default; return v == null ? null : fixed(A[k], v, what(k), spot); };
    const at = V('at'), to = Math.min(g.to != null ? V('to') : g.for != null ? at + V('for') : F.duration, F.duration);
    if (!(to > at)) fail(`audio starts at ${tidy(at)} s and ends at ${tidy(to)} s. The end must come later.`, spot);
    if (at < 0) fail(`audio at must be 0 or more. To skip the start of a file, use start.`, spot);
    const span = { at, to };
    const effects = [g.effects ?? []].flat(Infinity).map((e) => {
      if (e?.[made]) fail(`${e.kind} is an effect for the picture. A sound takes ${Object.keys(LIB.soundEffects).join(', ')}.`, e.spot);
      if (!e?.[heardAs]) fail(`audio effects must be a list of sound effects, for example [highpass(90), reverb(0.2)]. It got ${show(e)}.`, spot);
      return { kind: e.kind, line: e.spot.line, passes: 1, params: Object.entries(e.spec).map(([k, o]) => ({ name: k, width: 1, ...track(o, e.given[k] ?? o.default, `${e.kind} ${k}`, span, e.spot, F) })) };
    });
    let duck = null;
    if (g.duck != null) {
      const d = typeof g.duck === 'string' ? { under: g.duck } : g.duck, D = LIB.duck;
      known('duck', d, D, spot);
      if (typeof d.under !== 'string') fail(`duck needs the name of a sound: duck: 'Voice'. It got ${show(d.under)}.`, spot);
      duck = Object.fromEntries(Object.entries(D).map(([k, o]) => [k, fixed(o, d[k] ?? o.default, `duck ${k}`, spot)]));
    }
    return { source: g.file, name: V('name') ?? String(g.file).split('/').at(-1), line: spot.line, called: spot.called, file: spot.file, at, to, start: V('start'), speed: V('speed'), fadeIn: V('fadeIn'), fadeOut: V('fadeOut'), loop: V('loop'), on: V('on'), duck, effects,
      gain: track(A.gain, g.gain ?? 0, what('gain'), span, spot, F), pan: track(A.pan, g.pan ?? 0, what('pan'), span, spot, F) };
  }
  const cap = (s) => s[0].toUpperCase() + s.slice(1);
  function title({ kind, given }) {
    if (kind === 'text') return String(given.text ?? '').replace(/\s+/g, ' ');
    if (kind === 'video' || kind === 'image') return String(given.file).split('/').at(-1);
    if (kind === 'adjustment') { const names = [...new Set([given.effects ?? []].flat(Infinity).map((e) => e?.kind))].filter(Boolean); if (names.length) return cap(names.join(', ')); }
    return cap(kind);
  }

  globalThis.__finish = () => {
    const g = settings ?? {}, S = LIB.film.options, spot = settingsSpot ?? { file: null, line: null };
    const V = (k) => fixed(S[k], g[k] ?? S[k].default, `film ${k}`, spot);
    const size = one('vec2', g.size ?? S.size.default, 'film size', spot);
    if (!size.every((v) => Number.isInteger(v) && v >= 16 && v <= 8192 && v % 2 === 0)) fail(`film size must be even whole numbers from 16 to 8192. It got ${show(size)}.`, spot);
    const ends = []; (function walk(l) { for (const q of l) { const a = q.given.at ?? 0; if (Number.isFinite(q.given.to)) ends.push(q.given.to); else if (Number.isFinite(q.given.for)) ends.push(a + q.given.for); if (q.children) walk(q.children); } })(top);
    const duration = g.duration == null ? (ends.length ? Math.max(...ends) : 10) : V('duration');
    if (!(duration > 0)) fail(`film duration must be above 0 seconds. It got ${show(duration)}.`, spot);
    const F = { size, fps: V('fps'), duration };
    const layers = top.map((l) => finishLayer(l, F, { at: 0, to: duration }));
    const audio = sounds.map((s) => finishSound(s, F));
    for (const a of audio) if (a.duck) {
      const names = audio.filter((b) => b !== a).map((b) => b.name);
      if (!names.includes(a.duck.under)) fail(`duck: there is no other sound named '${a.duck.under}'.${names.length ? hint(a.duck.under, names) : ''}`, { file: a.file, line: a.line });
    }
    return JSON.stringify({ ...F, background: rgba(g.background ?? S.background.default, 'film background', spot), loudness: V('loudness'), layers, audio, markers, beats: grids, fonts, inputs: asked });
  };

  const effects = Object.fromEntries(Object.keys(LIB.effects).map((k) => [k, effect(k)]));
  const soundEffects = Object.fromEntries(Object.keys(LIB.soundEffects).map((k) => [k, soundEffect(k)]));
  const layers = Object.fromEntries(Object.entries(LIB.layers).filter(([k]) => k !== 'group').map(([k, l]) => [k, maker(k, l.main)]));
  const globals = { film, inputs, marker, beats, audio, group, ...layers, ...effects, ...soundEffects, shader, look, slide, keys, curve, ramp, ease: EASE, clamp, mix: blend, random, noise,
    json: (path) => { const file = own(String(path), where()); try { return JSON.parse(readFile(file)); } catch (e) { return fail(`json('${path}'): ${e.message}`); } } };
  for (const [k, v] of Object.entries(globals)) Object.defineProperty(globalThis, k, { value: v, writable: true, configurable: true, enumerable: true });
})();

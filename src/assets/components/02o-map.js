/* Maps (map_<slug>): the world's countries (Natural Earth 1:50m, public
   domain; window.SW_GEO from src/assets/geo/world.json) drawn into the
   frame, every frame from the film's time.

     params.map = {
       projection: 'mercator' | 'equalEarth',
       ocean: '#0B1633', land: '#1B3164', border: '#2E4C8C', borderWidth: 1.2,
       imagery: [{ src: 'media/uydu-dunya.jpg', bounds: [west, south, east, north], opacity, zoom }]   the earth's
               own pictures under the map, each a Web Mercator mosaic (map tiles stitched) covering `bounds`;
               drawn in order, so a coarse world first and sharper close-ups over it; zoom: the camera zoom a
               close-up was made for (it fades in as the camera nears it). Mercator only. With
               imagery the land is left clear and the borders are thin white lines; imageryShade: a veil over
               the pictures; imageryFilter: a CSS filter on them ('brightness(1.1) saturate(1.2)'); motionBlur: 1 (default) blurs the pictures while the camera flies fast,
       land: 1 (target 'land': the drawn land and borders fade, e.g. out for a close-up of finer borders),
       shapes: [{ id, rings: [[[lon, lat], ...]], fill, flag: 'media/tr.png', stroke, strokeWidth, dash,
                  opacity, glow }]   any area of the map drawn as given (a town, a strip, a border region),
       flag: 'media/x.png' on a country, a move or a shape fills it with the flag, cropped to its outline,
       lines: [{ id, points: [[lon, lat], ...], arc: 0.25 (two points bent into a curve), color, width,
                 dash: [16, 12], arrow: true, opacity, progress: 1 (how much of it is drawn: animate 0 -> 1) }],
       circles: [{ id, at: [lon, lat], radius: 60 (px), color, width, fill, pulse: true, opacity }],
       figures: [{ id, src: 'media/figur-asker.png' (a cut-out with a transparent background), at: [lon, lat]
                   (where it stands: the bottom centre of the picture), size: 260 (its height in px),
                   path: [[lon, lat], ...] (it walks or sails along it as progress runs 0 -> 1, instead of at),
                   flip: true (mirrored), face: true (turns to face the way it moves on a path),
                   sway: 3 (degrees it rocks while on show), bob: 6 (px it bobs), shadow: true (a soft cast shadow),
                   zoomRef: 2500 (keeps its size at this camera zoom, grows and shrinks with the map),
                   orient: true (on a path it turns to the path's direction, for something seen from above: a plane, a car),
                   frames: ['media/a.png', 'media/b.png'] (stop-motion poses), act: [[start, end], ...] (seconds into the
                   scene while the poses take turns, a walk or a wave; otherwise `src` shows), fps: 7 (poses a second),
                   opacity, scale: 1, rotate: 0, progress: 0, lift: 0 (px above its place), ground: 1 (how much of it
                   stands above its place: 0 -> 1 rises out of the ground, 1 -> 0 sinks into it), turn: 1 (-1 faces the
                   other way; animate through 0 to turn round) }]   a picture standing on the map: it moves with the
                   camera; opacity past 1 under 'backOut' pops it in (it grows past its size and settles), as a sticker,
                   animate { scale, rotate } for a hit, a shake or a fall, { progress } to move it along its path,
                   { lift } to drop in, jump or fly off, { ground } to rise or sink, { turn } to turn round,
       graticule: { every: 30, color, width } | false,
       labelTheme: { font, titleFont, tag: {bg, color, border, border2, radius, skew, bar, scale}, big: {color, stroke, strokeColor, glow, underline, scale}, place: {color, glow}, tilt } (a channel's own lettering for every sticker, title and place name),
       camera: { center: [lon, lat], zoom: 1, rotate: 0, tilt: 0 },   flyTilt: 0.45 (the camera tilts through each flight), zoomBlur: 1 (fast zooms blur outward),   zoom 1: the world's width fills the frame's width; rotate: the camera's roll in degrees
       countries: [{ id: 'GRL' (ISO A3), fill, stroke, strokeWidth, opacity, glow, flag, flagBox: [w, s, e, n], flagOpacity,
                     label: true (its Turkish name) | 'text', labelAt: [lon, lat], labelColor, labelSize }
                   | { id: 'afrika', codes: ['DZA', 'EGY', ...] (a region lit as one), ... }],
       moves: [{ id, country: 'GRL', to: [lon, lat], fill, stroke, strokeWidth, opacity, glow,
                 label }],   a copy of a country carried over the globe to `to`, keeping its true size:
                             progress 0 is the country at home, 1 its centre at `to`
       labels: [{ id, at: [lon, lat] | screen: [x, y] (0..1 of the frame), text, size, color, weight, opacity,
                  style: 'plain' | 'sticker' (black on a yellow tag) | 'title' (big, white on orange outline)
                         | 'glow' (big, white with a soft halo of `glow`, as map shorts title their beats),
                  glow: '#FF7A1A' (plain and glow: the halo's colour; plain without it has a soft shadow),
                  leader: [lon, lat] (a thin line from under the label to a dot there),
                  zoomRef: 2500 (the label keeps its size at this camera zoom and shrinks or grows with it),
                  rotate: -4 (degrees), flag: 'media/es.png' (a small flag before the text),
                  value: 0 (a number to count: '{n}' in the text shows it rounded; animate { value: 5 }) }],
                  A sticker or title pops in: while its opacity runs past 1 (ease 'backOut') it grows past
                  its size and settles.
       animate: [{ target: 'camera' | 'land' | country, move, shape, line, circle or label id, at: word id |
                   seconds into the scene, duration, ease, fly: true (camera: rise out and dive in on the way,
                   as a flight between two places does), to: { center, zoom, rotate, opacity, progress, value } }]
     }

   Nothing moves by itself: every value is a function of the film's time, so
   a frame is the same however many times and in whatever order it is drawn.
   Steps of one target run in order, each from where the one before left off.
   The zoom changes by ratio (a zoom from 1 to 8 feels even all the way). */

const SWMAP = { geo: null, relief: {} };

/* A picture fitted into a closed path (a flag filling a country): covers the
   path's bounding box, cropped to the outline. */
function swMapFlagFill(ctx, src, opacity) {
  const img = typeof getImage === 'function' ? getImage(src) : null;
  if (!img) return false;
  const box = SWMAP.box;
  if (!box || !(box[2] > box[0]) || !(box[3] > box[1])) return false;
  const iw = img.naturalWidth || img.width, ih = img.naturalHeight || img.height;
  const w = box[2] - box[0], h = box[3] - box[1];
  const k = Math.max(w / iw, h / ih);
  ctx.save();
  ctx.clip();
  ctx.globalAlpha = Math.max(0, Math.min(1, opacity));
  ctx.drawImage(img, box[0] + (w - iw * k) / 2, box[1] + (h - ih * k) / 2, iw * k, ih * k);
  ctx.restore();
  return true;
}
const SWMAP_R = Math.PI / 180;

/* A figure: a cut-out picture standing on the map at a place (or moving along
   a path), with a soft cast shadow; it pops in like a sticker, can sway and
   bob while it is on show, and turns to face the way it walks. Everything is
   a function of the film's time. */
function swMapFigure(ctx, f, v, toScreen, cam, env) {
  v = v || { opacity: swMapNum(f.opacity, 1), scale: swMapNum(f.scale, 1), rotate: swMapNum(f.rotate, 0), progress: swMapNum(f.progress, 0), lift: swMapNum(f.lift, 0), ground: swMapNum(f.ground, 1), turn: swMapNum(f.turn, 1) };
  if (!(v.opacity > 0) || !f.src) return;
  /* stop-motion: while the figure acts (a window in `act`, seconds into the scene) its poses take turns at `fps`
     (a walk cycle, a wave); otherwise it shows its own picture */
  let src = f.src;
  if (Array.isArray(f.frames) && f.frames.length && Array.isArray(f.act)) {
    const local = env.time - (env.start || 0);
    const w = f.act.find(a => Array.isArray(a) && local >= a[0] && local < a[1]);
    if (w) src = f.frames[Math.floor((local - w[0]) * swMapNum(f.fps, 7)) % f.frames.length];
  }
  const img = typeof getImage === 'function' ? (getImage(src) || getImage(f.src)) : null;
  if (!img) return;
  let where = null, dir = 0, angle = 0;
  if (Array.isArray(f.path) && f.path.length > 1) {
    const pts = f.path.filter(Array.isArray).map(p => toScreen(swMapNum(p[0], 0), swMapNum(p[1], 0)));
    const lens = []; let total = 0;
    for (let i = 1; i < pts.length; i++) { const d = Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]); lens.push(d); total += d; }
    let goal = Math.max(0, Math.min(1, v.progress)) * total, i = 0;
    while (i < lens.length - 1 && goal > lens[i]) { goal -= lens[i]; i++; }
    const q = lens[i] > 0 ? goal / lens[i] : 0, a = pts[i], b = pts[i + 1];
    where = [a[0] + (b[0] - a[0]) * q, a[1] + (b[1] - a[1]) * q];
    dir = b[0] - a[0];
    angle = Math.atan2(b[1] - a[1], b[0] - a[0]);
  } else if (Array.isArray(f.at)) where = toScreen(f.at[0], f.at[1]);
  if (!where) return;
  const zoomK = swMapNum(f.zoomRef, 0) > 0 ? Math.max(0.25, Math.min(1.8, Math.sqrt(cam.zoom / f.zoomRef))) : 1;
  /* opacity running past 1 (ease backOut) is the pop: the figure grows past its size and settles */
  const pop = v.opacity > 1 ? v.opacity : 0.6 + 0.4 * Math.min(1, v.opacity);
  const h = swMapNum(f.size, 260) * zoomK * v.scale * pop;
  const iw = img.naturalWidth || img.width, ih = img.naturalHeight || img.height;
  const w = h * iw / Math.max(1, ih);
  const t = env.time, phase = String(f.id || f.src).length;
  const sway = swMapNum(f.sway, 0) * Math.sin(t * 2.2 + phase);
  const bob = swMapNum(f.bob, 0) * Math.sin(t * 3.1 + phase);
  const orient = f.orient && Array.isArray(f.path);
  const flip = (f.flip ? -1 : 1) * (!orient && f.face && dir < 0 ? -1 : 1) * (Math.abs(v.turn) < 0.04 ? 0.04 * Math.sign(v.turn || 1) : v.turn);
  const ground = Math.max(0, Math.min(1, v.ground));
  if (ground <= 0) return;
  ctx.save();
  ctx.globalAlpha = Math.max(0, Math.min(1, v.opacity));
  ctx.translate(where[0], where[1] - bob - swMapNum(v.lift, 0));
  if (ground < 1) {   /* rising out of the ground or sinking into it: what is below its place is cut off */
    ctx.beginPath(); ctx.rect(-w * 2, -h * 3, w * 4, h * 3); ctx.clip();
    ctx.translate(0, h * (1 - ground));
  }
  ctx.rotate((v.rotate + sway) * SWMAP_R + (orient ? angle : 0));
  ctx.scale(flip, 1);
  if (f.shadow !== false) { ctx.shadowColor = 'rgba(0,0,0,0.5)'; ctx.shadowBlur = h * 0.06; ctx.shadowOffsetX = h * 0.03; ctx.shadowOffsetY = h * 0.045; }
  if (orient) ctx.drawImage(img, -w / 2, -h / 2, w, h);   /* seen from above: it turns about its centre */
  else ctx.drawImage(img, -w / 2, -h, w, h);
  ctx.restore();
}

function swMapGeo() {
  if (SWMAP.geo) return SWMAP.geo;
  const g = typeof window !== 'undefined' ? window.SW_GEO : null;
  if (!g || !g.c) return null;
  const q = g.q || 100, out = {};
  for (const [id, c] of Object.entries(g.c)) {
    const rings = c.p.map(flat => {
      const r = new Float64Array(flat.length);
      let x = 0, y = 0;
      for (let i = 0; i < flat.length; i += 2) {
        if (i === 0) { x = flat[0]; y = flat[1]; } else { x += flat[i]; y += flat[i + 1]; }
        r[i] = x / q; r[i + 1] = y / q;
      }
      return r;
    });
    out[id] = { tr: c.tr, en: c.en, label: [c.l[0] / q, c.l[1] / q], rings };
  }
  SWMAP.geo = out;
  return out;
}

const SWMAP_PROJ = {
  mercator: {
    width: 2 * Math.PI,
    f: (lon, lat) => [lon * SWMAP_R, Math.log(Math.tan(Math.PI / 4 + Math.max(-85, Math.min(85, lat)) * SWMAP_R / 2))]
  },
  equalEarth: {
    width: 2 * Math.PI / (Math.sqrt(3) / 2 * 1.340264),
    f: (lon, lat) => {
      const A1 = 1.340264, A2 = -0.081106, A3 = 0.000893, A4 = 0.003796, M = Math.sqrt(3) / 2;
      const t = Math.asin(M * Math.sin(lat * SWMAP_R)), t2 = t * t, t6 = t2 * t2 * t2;
      return [lon * SWMAP_R * Math.cos(t) / (M * (A1 + 3 * A2 * t2 + t6 * (7 * A3 + 9 * A4 * t2))), t * (A1 + A2 * t2 + t6 * (A3 + A4 * t2))];
    }
  }
};

const SWMAP_EASE = {
  linear: p => p,
  easeIn: p => p * p * p,
  easeOut: p => 1 - Math.pow(1 - p, 3),
  easeInOut: p => (p < 0.5 ? 4 * p * p * p : 1 - Math.pow(-2 * p + 2, 3) / 2),
  backOut: p => 1 + 2.70158 * Math.pow(p - 1, 3) + 1.70158 * Math.pow(p - 1, 2)
};

const swMapNum = (v, d) => (typeof v === 'number' && isFinite(v) ? v : d);

/* A point on the sphere as a unit vector, and back. */
function swMapVec(lon, lat) {
  const a = lon * SWMAP_R, b = lat * SWMAP_R;
  return [Math.cos(b) * Math.cos(a), Math.cos(b) * Math.sin(a), Math.sin(b)];
}
function swMapLonLat(v) {
  return [Math.atan2(v[1], v[0]) / SWMAP_R, Math.asin(Math.max(-1, Math.min(1, v[2]))) / SWMAP_R];
}

/* Carries a shape whose centre is `from` towards `to`, `p` of the way, as
   the globe turns: first round the pole (the longitude, which keeps every
   size and the north up), then along the centre's meridian (the latitude).
   The shape keeps its true size and stays upright at its centre:
   (lon, lat) -> (lon, lat). */
function swMapCarry(from, to, p) {
  let dLon = to[0] - from[0];
  while (dLon > 180) dLon -= 360;
  while (dLon < -180) dLon += 360;
  const lonShift = dLon * p, latShift = (to[1] - from[1]) * p;
  if (lonShift === 0 && latShift === 0) return (lon, lat) => [lon, lat];
  const lc = (from[0] + lonShift) * SWMAP_R;
  const k = [-Math.sin(lc), Math.cos(lc), 0];            /* east at the centre's new meridian */
  const angle = -latShift * SWMAP_R;                      /* turning about east by -a moves a point north by a */
  const c = Math.cos(angle), s = Math.sin(angle);
  return (lon, lat) => {
    const v = swMapVec(lon + lonShift, lat);
    const kv = k[0] * v[0] + k[1] * v[1];
    const x = [k[1] * v[2], -k[0] * v[2], k[0] * v[1] - k[1] * v[0]];
    return swMapLonLat([0, 1, 2].map(i => v[i] * c + x[i] * s + k[i] * kv * (1 - c)));
  };
}

/* When a step starts, in film seconds: a word id is when that word is
   spoken, a number is seconds into the scene. */
function swMapWhen(at, env) {
  if (typeof at === 'number') return env.start + at;
  if (typeof at === 'string') {
    const w = (env.words || []).find(x => x.id === at);
    if (w) return w.start;
  }
  return null;
}

/* Every target's values at the film's time. */
function swMapPose(spec, env) {
  const cam = spec.camera || {};
  const values = new Map();
  values.set('camera', { center: Array.isArray(cam.center) ? cam.center.slice(0, 2) : [0, 20], zoom: swMapNum(cam.zoom, 1), rotate: swMapNum(cam.rotate, 0), tilt: swMapNum(cam.tilt, 0), lift: 0 });
  for (const c of spec.countries || []) values.set(String(c.id), { opacity: swMapNum(c.opacity, 1) });
  for (const m of spec.moves || []) values.set(String(m.id), { opacity: swMapNum(m.opacity, 1), progress: swMapNum(m.progress, 0) });
  for (const l of spec.labels || []) if (l.id) values.set(String(l.id), { opacity: swMapNum(l.opacity, 1), value: swMapNum(l.value, 0) });
  for (const x of spec.shapes || []) if (x.id) values.set(String(x.id), { opacity: swMapNum(x.opacity, 1) });
  for (const x of spec.lines || []) if (x.id) values.set(String(x.id), { opacity: swMapNum(x.opacity, 1), progress: swMapNum(x.progress, 1) });
  for (const x of spec.circles || []) if (x.id) values.set(String(x.id), { opacity: swMapNum(x.opacity, 1) });
  for (const x of spec.figures || []) if (x.id) values.set(String(x.id), { opacity: swMapNum(x.opacity, 1), scale: swMapNum(x.scale, 1), rotate: swMapNum(x.rotate, 0), progress: swMapNum(x.progress, 0), lift: swMapNum(x.lift, 0), ground: swMapNum(x.ground, 1), turn: swMapNum(x.turn, 1) });
  values.set('land', { opacity: swMapNum(spec.land, 1) });
  const steps = (Array.isArray(spec.animate) ? spec.animate : [])
    .map((s, i) => ({ s, i, start: swMapWhen(s.at, env) }))
    .filter(x => x.start != null)
    .sort((a, b) => a.start - b.start || a.i - b.i);
  for (const { s, start } of steps) {
    if (env.time < start) continue;
    const v = values.get(String(s.target || 'camera'));
    if (!v) continue;
    const p = (SWMAP_EASE[s.ease] || SWMAP_EASE.easeInOut)(Math.min(1, (env.time - start) / Math.max(0.001, swMapNum(s.duration, 1))));
    const to = s.to || {};
    /* a flight: the camera rises until both ends are in view and dives in again */
    let dip = 1;
    if (s.fly && Array.isArray(to.center) && 'center' in v) {
      const proj = SWMAP_PROJ[spec.projection] || SWMAP_PROJ.mercator;
      const a = proj.f(v.center[0], v.center[1]), b = proj.f(swMapNum(to.center[0], v.center[0]), swMapNum(to.center[1], v.center[1]));
      const z1 = typeof to.zoom === 'number' && to.zoom > 0 ? to.zoom : v.zoom;
      const zMid = Math.sqrt(v.zoom * z1);
      const span = Math.hypot(b[0] - a[0], b[1] - a[1]) / proj.width * zMid;   /* the trip in frame widths at zMid */
      dip = Math.pow(Math.max(1, span * 1.6), Math.sin(Math.PI * p));
    }
    /* a big zoom without a flight goes toward a point: the place zoomed into (or out of) keeps its spot on the
       screen while the zoom changes, instead of sliding away and back as the centre would on a straight line */
    let toward = false;
    if (!s.fly && (spec.projection || 'mercator') === 'mercator' && Array.isArray(to.center) && typeof to.zoom === 'number' && to.zoom > 0
        && 'center' in v && v.zoom > 0 && Math.abs(Math.log(to.zoom / v.zoom)) > 1.2) {
      const proj = SWMAP_PROJ.mercator;
      const a = proj.f(v.center[0], v.center[1]), b = proj.f(swMapNum(to.center[0], v.center[0]), swMapNum(to.center[1], v.center[1]));
      const z0 = v.zoom, z1 = to.zoom, zt = z0 * Math.pow(z1 / z0, p);
      let c;
      if (z1 > z0) { const o = [(b[0] - a[0]) * z0, (b[1] - a[1]) * z0]; c = [b[0] - o[0] * (1 - p) / zt, b[1] - o[1] * (1 - p) / zt]; }
      else { const o = [(a[0] - b[0]) * z1, (a[1] - b[1]) * z1]; c = [a[0] - o[0] * p / zt, a[1] - o[1] * p / zt]; }
      v.center = [c[0] / SWMAP_R, (2 * Math.atan(Math.exp(c[1])) - Math.PI / 2) / SWMAP_R];
      v.zoom = zt;
      toward = true;
    }
    for (const [k, t] of Object.entries(to)) {
      if (!(k in v)) continue;
      if (toward && (k === 'center' || k === 'zoom')) continue;
      if (k === 'center' && Array.isArray(t)) v.center = v.center.map((x, i) => x + (swMapNum(t[i], x) - x) * p);
      else if (k === 'zoom' && typeof t === 'number' && t > 0 && v.zoom > 0) v.zoom = v.zoom * Math.pow(t / v.zoom, p);
      else if (typeof t === 'number') v[k] = v[k] + (t - v[k]) * p;
    }
    if (dip > 1 && 'zoom' in v) v.zoom /= dip;
    if (s.fly && 'lift' in v && p < 1) v.lift = Math.max(v.lift, Math.sin(Math.PI * p));   /* how far into a flight: tilts the camera */
  }
  return values;
}

/* A country's rings as one canvas path, through `place` (lon, lat) -> (lon, lat) when it is carried. Longitudes
   are kept continuous along a ring, so a shape carried over the 180th meridian does not tear across the map. */
function swMapPath(ctx, rings, toScreen, place) {
  ctx.beginPath();
  /* the flag of a country is fitted to its largest piece (mainland Spain, not the box that takes in the Canaries) */
  let box = null, boxArea = -1;
  for (const r of rings) {
    const rb = [Infinity, Infinity, -Infinity, -Infinity];
    let prev = null;
    for (let i = 0; i < r.length; i += 2) {
      let [lon, lat] = place ? place(r[i], r[i + 1]) : [r[i], r[i + 1]];
      if (prev != null) { while (lon - prev > 180) lon -= 360; while (lon - prev < -180) lon += 360; }
      prev = lon;
      const [x, y] = toScreen(lon, lat);
      if (x < rb[0]) rb[0] = x; if (y < rb[1]) rb[1] = y; if (x > rb[2]) rb[2] = x; if (y > rb[3]) rb[3] = y;
      if (i === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
    }
    ctx.closePath();
    const area = (rb[2] - rb[0]) * (rb[3] - rb[1]);
    if (area > boxArea) { boxArea = area; box = rb; }
  }
  SWMAP.box = box;
}

/* A shape's rings given as [[lon, lat], ...] lists, flattened as the world's are. */
function swMapRings(rings) {
  return (Array.isArray(rings) ? rings : []).filter(Array.isArray).map(r => {
    const out = new Float64Array(r.length * 2);
    r.forEach((p, i) => { out[2 * i] = swMapNum(p && p[0], 0); out[2 * i + 1] = swMapNum(p && p[1], 0); });
    return out;
  });
}

/* A channel's own lettering (spec.labelTheme): one setting restyles every tag, title and place name.
   { font, titleFont, tag: { bg, color, border, border2, radius, skew, bar }, big: { color, stroke, strokeColor, glow, underline },
     place: { color, shadow } } */
function swMapThemeTag(ctx, text, size, o, T) {
  const t = T.tag || {};
  ctx.font = `${t.weight || 800} ${size}px ${T.font || 'Outfit'}, Montserrat, sans-serif`;
  const w = ctx.measureText(text).width, padX = size * (t.padX || 0.5), padY = size * 0.26, h = size + 2 * padY;
  const bar = t.bar ? size * 0.22 : 0;
  const x0 = -w / 2 - padX - bar / 2, W = w + 2 * padX + bar;
  const skew = swMapNum(t.skew, 0);
  if (skew) ctx.transform(1, 0, -Math.tan(skew * SWMAP_R), 1, 0, 0);
  const r = Math.min(h / 2, size * swMapNum(t.radius, 0));
  const box = new Path2D();
  box.moveTo(x0 + r, -h / 2); box.arcTo(x0 + W, -h / 2, x0 + W, h / 2, r); box.arcTo(x0 + W, h / 2, x0, h / 2, r);
  box.arcTo(x0, h / 2, x0, -h / 2, r); box.arcTo(x0, -h / 2, x0 + W, -h / 2, r); box.closePath();
  if (t.hard) {   /* a solid block behind the tag, offset down-right: reads as a printed sticker */
    ctx.save(); ctx.translate(size * t.hard, size * t.hard); ctx.fillStyle = t.hardColor || '#0E1A2B'; ctx.fill(box); ctx.restore();
  } else { ctx.shadowColor = t.shadow || 'rgba(0,0,0,0.45)'; ctx.shadowBlur = size * 0.35; ctx.shadowOffsetY = size * 0.1; }
  ctx.fillStyle = o.bg || t.bg || '#F4EBD9'; ctx.fill(box);
  ctx.shadowBlur = 0; ctx.shadowOffsetY = 0;
  if (t.border) { ctx.lineWidth = Math.max(2, size * 0.06); ctx.strokeStyle = t.border; ctx.stroke(box); }
  if (t.border2) {   /* an inner hairline, as on an old map's cartouche */
    ctx.save(); ctx.translate(0, 0); const k = size * 0.14;
    ctx.lineWidth = Math.max(1, size * 0.03); ctx.strokeStyle = t.border2;
    ctx.strokeRect(x0 + k, -h / 2 + k, W - 2 * k, h - 2 * k); ctx.restore();
  }
  if (bar) { ctx.save(); ctx.clip(box); ctx.fillStyle = o.barColor || t.bar; ctx.fillRect(x0, -h / 2, bar, h); ctx.restore(); }
  ctx.fillStyle = o.color || t.color || '#14213D';
  ctx.fillText(text, bar / 2, size * 0.05);
}
function swMapThemeBig(ctx, text, size, o, T) {
  const b = T.big || {};
  ctx.font = `${b.weight || 900} ${size}px ${T.titleFont || T.font || 'Outfit'}, Montserrat, sans-serif`;
  const lines = String(text).split('\n'), lh = size * 1.02, y0 = -(lines.length - 1) * lh / 2;
  lines.forEach((line, i) => {
    const ly = y0 + i * lh;
    if (b.glow) { ctx.shadowColor = o.glow || b.glow; ctx.shadowBlur = size * 0.45; }
    else { ctx.shadowColor = 'rgba(0,0,0,0.55)'; ctx.shadowBlur = size * 0.25; ctx.shadowOffsetY = size * 0.06; }
    if (b.extrude) {   /* letters pushed out of the map: copies stepped down-right in the extrude colour */
      ctx.shadowBlur = 0; ctx.shadowOffsetY = 0;
      const n = Math.max(2, Math.round(size * b.extrude / 2)), st = size * b.extrude / n;
      ctx.fillStyle = b.extrudeColor || '#FF4D3D';
      if (b.stroke) { ctx.lineWidth = size * b.stroke; ctx.strokeStyle = b.extrudeColor || '#FF4D3D'; }
      for (let k = n; k >= 1; k--) { if (b.stroke) ctx.strokeText(line, k * st, ly + k * st); ctx.fillText(line, k * st, ly + k * st); }
      ctx.shadowColor = 'rgba(0,0,0,0.5)'; ctx.shadowBlur = size * 0.2;
    }
    if (b.stroke) { ctx.lineWidth = size * b.stroke; ctx.strokeStyle = b.strokeColor || '#14213D'; ctx.strokeText(line, 0, ly); }
    ctx.shadowBlur = 0; ctx.shadowOffsetY = 0;
    ctx.fillStyle = o.color || b.color || '#FFFFFF';
    ctx.fillText(line, 0, ly);
    if (b.underline && i === lines.length - 1) {
      const w = ctx.measureText(line).width;
      ctx.fillStyle = o.glow || b.underline; ctx.fillRect(-w / 2, ly + size * 0.55, w, size * 0.1);
    }
  });
}

function swMapLabel(ctx, text, x, y, o, grow) {
  const size = swMapNum(o.size, 46) * (grow || 1);
  const style = o.style || 'plain';
  const T = SWMAP.theme;
  if (T && (style === 'sticker' || style === 'glow' || style === 'title')) {
    ctx.save(); ctx.translate(x, y);
    if (o.rotate) ctx.rotate(swMapNum(o.rotate, 0) * SWMAP_R * swMapNum(T.tilt, 1));
    ctx.textAlign = 'center'; ctx.textBaseline = 'middle'; ctx.lineJoin = 'round';
    if (style === 'sticker') swMapThemeTag(ctx, text, size * swMapNum((T.tag || {}).scale, 1), o, T);
    else swMapThemeBig(ctx, text, size * swMapNum((T.big || {}).scale, 1), o, T);
    ctx.restore();
    return;
  }
  ctx.save();
  ctx.translate(x, y);
  if (o.rotate) ctx.rotate(swMapNum(o.rotate, 0) * SWMAP_R);
  ctx.textAlign = 'center'; ctx.textBaseline = 'middle'; ctx.lineJoin = 'round';
  if (style === 'sticker') {
    ctx.font = `900 ${size}px Outfit, Montserrat, sans-serif`;
    const w = ctx.measureText(text).width, padX = size * 0.42, padY = size * 0.24, h = size + 2 * padY;
    ctx.shadowColor = 'rgba(0,0,0,0.45)'; ctx.shadowBlur = size * 0.3; ctx.shadowOffsetY = size * 0.12;
    ctx.fillStyle = o.bg || '#FFE14D';
    ctx.fillRect(-w / 2 - padX, -h / 2, w + 2 * padX, h);
    ctx.shadowBlur = 0; ctx.shadowOffsetY = 0;
    ctx.lineWidth = Math.max(2, size * 0.07); ctx.strokeStyle = '#111111';
    ctx.strokeRect(-w / 2 - padX, -h / 2, w + 2 * padX, h);
    ctx.fillStyle = o.color || '#111111';
    ctx.fillText(text, 0, size * 0.04);
  } else if (style === 'glow') {
    ctx.font = `900 ${size}px Outfit, Montserrat, sans-serif`;
    const lines = String(text).split('\n'), lh = size * 1.0, y0 = -(lines.length - 1) * lh / 2;
    const glow = o.glow || '#FF7A1A';
    lines.forEach((line, i) => {
      const ly = y0 + i * lh;
      ctx.shadowColor = glow; ctx.shadowBlur = size * 0.5; ctx.shadowOffsetY = 0;
      ctx.lineWidth = size * 0.07; ctx.strokeStyle = glow;
      ctx.strokeText(line, 0, ly);
      ctx.fillStyle = o.color || '#FFFFFF';
      ctx.fillText(line, 0, ly);
      ctx.shadowBlur = size * 0.18;
      ctx.fillText(line, 0, ly);
    });
    ctx.shadowBlur = 0;
  } else if (style === 'title') {
    ctx.font = `900 ${size}px Outfit, Montserrat, sans-serif`;
    const lines = String(text).split('\n'), lh = size * 1.02, y0 = -(lines.length - 1) * lh / 2;
    lines.forEach((line, i) => {
      const ly = y0 + i * lh;
      ctx.lineWidth = size * 0.34; ctx.strokeStyle = o.outline2 || '#7A2E0E';
      ctx.strokeText(line, 0, ly + size * 0.08);
      ctx.lineWidth = size * 0.22; ctx.strokeStyle = o.outline || '#F26A21';
      ctx.strokeText(line, 0, ly);
      ctx.fillStyle = o.color || '#FFFFFF';
      ctx.fillText(line, 0, ly);
    });
  } else {
    ctx.font = `${o.weight || 800} ${size}px ${(SWMAP.theme && SWMAP.theme.font) || 'Outfit'}, Montserrat, sans-serif`;
    if (SWMAP.theme && SWMAP.theme.place) {
      const pl = SWMAP.theme.place;
      o = Object.assign({}, o, o.color ? {} : { color: pl.color }, pl.outline && !o.glow ? { outline: pl.outline } : {});
      if (pl.scale) ctx.font = `${o.weight || 800} ${size * pl.scale}px ${SWMAP.theme.font || 'Outfit'}, Montserrat, sans-serif`;
    }
    let dx = 0;
    const flag = o.flag && typeof getImage === 'function' ? getImage(o.flag) : null;
    if (flag) {   /* [flag][gap][text], the whole centred on the point */
      const tw = ctx.measureText(text).width, fh = size * 0.72, fw = fh * (flag.naturalWidth / flag.naturalHeight), gap = size * 0.25;
      const left = -(fw + gap + tw) / 2;
      ctx.fillStyle = '#FFFFFF'; ctx.fillRect(left - 2, -fh / 2 - 2, fw + 4, fh + 4);
      ctx.drawImage(flag, left, -fh / 2, fw, fh);
      dx = left + fw + gap + tw / 2;
    }
    if (o.outline) {
      ctx.lineWidth = Math.max(4, size * 0.16);
      ctx.strokeStyle = o.outline;
      ctx.strokeText(text, dx, 0);
    }
    /* no hard outline: a soft shadow, or a coloured halo (glow) */
    ctx.shadowColor = o.glow || 'rgba(0,0,0,0.6)'; ctx.shadowBlur = size * (o.glow ? 0.4 : 0.22); ctx.shadowOffsetY = o.glow ? 0 : size * 0.05;
    ctx.fillStyle = o.color || '#FFFFFF';
    ctx.fillText(text, dx, 0);
    if (o.glow) ctx.fillText(text, dx, 0);
    ctx.shadowBlur = 0; ctx.shadowOffsetY = 0;
  }
  ctx.restore();
}

/* A line through points (two points with `arc` bend into a curve), drawn `progress` of the way, an arrow head
   at its drawn end. */
function swMapLine(ctx, pts, l, progress) {
  if (pts.length < 2 || progress <= 0) return;
  let path = pts;
  if (pts.length === 2 && l.arc) {
    const [a, b] = pts, mx = (a[0] + b[0]) / 2, my = (a[1] + b[1]) / 2, d = Math.hypot(b[0] - a[0], b[1] - a[1]);
    const k = swMapNum(l.arc, 0.25) * d, nx = -(b[1] - a[1]) / (d || 1), ny = (b[0] - a[0]) / (d || 1);
    const c = [mx + nx * k, my + ny * k];
    path = [];
    for (let i = 0; i <= 48; i++) { const t = i / 48, u = 1 - t; path.push([u * u * a[0] + 2 * u * t * c[0] + t * t * b[0], u * u * a[1] + 2 * u * t * c[1] + t * t * b[1]]); }
  }
  const seg = [];
  let total = 0;
  for (let i = 1; i < path.length; i++) { const d = Math.hypot(path[i][0] - path[i - 1][0], path[i][1] - path[i - 1][1]); seg.push(d); total += d; }
  let left = total * Math.min(1, progress);
  ctx.beginPath(); ctx.moveTo(path[0][0], path[0][1]);
  let end = path[0], dir = [1, 0];
  for (let i = 1; i < path.length && left > 0; i++) {
    const f = Math.min(1, left / (seg[i - 1] || 1));
    end = [path[i - 1][0] + (path[i][0] - path[i - 1][0]) * f, path[i - 1][1] + (path[i][1] - path[i - 1][1]) * f];
    dir = [path[i][0] - path[i - 1][0], path[i][1] - path[i - 1][1]];
    ctx.lineTo(end[0], end[1]);
    left -= seg[i - 1];
  }
  const w = swMapNum(l.width, 6);
  ctx.lineWidth = w; ctx.lineCap = 'round'; ctx.lineJoin = 'round';
  ctx.setLineDash(Array.isArray(l.dash) ? l.dash : []);
  /* a dark shadow under the line and a glow of its own colour on it, so it reads over busy ground */
  ctx.save();
  ctx.shadowColor = 'rgba(0,0,0,0.55)'; ctx.shadowBlur = w * 1.4; ctx.shadowOffsetY = w * 0.25;
  ctx.strokeStyle = l.outline || 'rgba(0,0,0,0.55)'; ctx.lineWidth = w + 4; ctx.stroke();
  ctx.restore();
  ctx.save();
  ctx.shadowColor = l.color || '#FFE14D'; ctx.shadowBlur = w * 1.2;
  ctx.strokeStyle = l.color || '#FFE14D'; ctx.lineWidth = w; ctx.stroke();
  ctx.restore();
  ctx.setLineDash([]);
  if (l.arrow) {
    const a = Math.atan2(dir[1], dir[0]), h = w * 3.2;
    ctx.beginPath();
    ctx.moveTo(end[0] + Math.cos(a) * h * 0.4, end[1] + Math.sin(a) * h * 0.4);
    ctx.lineTo(end[0] + Math.cos(a + 2.5) * h, end[1] + Math.sin(a + 2.5) * h);
    ctx.lineTo(end[0] + Math.cos(a - 2.5) * h, end[1] + Math.sin(a - 2.5) * h);
    ctx.closePath();
    ctx.lineJoin = 'round'; ctx.lineWidth = 4; ctx.strokeStyle = l.outline || 'rgba(0,0,0,0.55)'; ctx.stroke();
    ctx.fillStyle = l.color || '#FFE14D'; ctx.fill();
  }
}

/* Draws the map params.map describes at the film's time env.time: the earth's pictures, the land, the countries,
   moves, shapes, lines, circles and labels, as the animate steps have them by then. */
/* The camera seen at an angle: the far (top) part of the picture shrinks toward the horizon and the near part
   grows, by strips (a = 0 flat, 0.6 strongly tilted). The top row keeps its width, so no edge is left empty. */
function swMapTiltWarp(src, dst, W, H, a) {
  const dc = dst.getContext('2d');
  dc.setTransform(1, 0, 0, 1, 0, 0); dc.clearRect(0, 0, W, H);
  dc.imageSmoothingQuality = 'high';
  const sOf = v => a < 1e-3 ? v : -0.5 + Math.log(1 + a * (v + 0.5)) / a;
  const step = 3;
  for (let y0 = 0; y0 < H; y0 += step) {
    const y1 = Math.min(H, y0 + step);
    const v0 = y0 / H - 0.5, v1 = y1 / H - 0.5, vm = (v0 + v1) / 2;
    const k = 1 + a * (vm + 0.5);
    const sy0 = (sOf(v0) + 0.5) * H, sy1 = (sOf(v1) + 0.5) * H;
    const sw = W / k;
    dc.drawImage(src, (W - sw) / 2, sy0, sw, Math.max(0.5, sy1 - sy0), 0, y0, W, y1 - y0 + 0.5);
  }
}
function swMapCanvas(key, W, H) {
  let c = SWMAP[key];
  if (!c) c = SWMAP[key] = (typeof OffscreenCanvas === 'function' ? new OffscreenCanvas(W, H) : document.createElement('canvas'));
  if (c.width !== W || c.height !== H) { c.width = W; c.height = H; }
  return c;
}

/* Draws the map, then (when asked) tilts the camera through a flight (flyTilt) and blurs fast zooms outward from
   the centre (zoomBlur), as map shorts made in 3D globe tools look. */
SWDraw.map = (ctx, comp, spec, env) => {
  const flyTilt = swMapNum(spec.flyTilt, 0), zoomBlur = swMapNum(spec.zoomBlur, 0);
  if (flyTilt <= 0 && zoomBlur <= 0 && !(spec.camera && spec.camera.tilt)) return swMapDrawFlat(ctx, comp, spec, env);
  const cam = swMapPose(spec, env).get('camera');
  const tilt = Math.max(0, Math.min(0.9, swMapNum(cam.tilt, 0) + flyTilt * swMapNum(cam.lift, 0)));
  let zb = 0;
  if (zoomBlur > 0) {
    const before = swMapPose(spec, Object.assign({}, env, { time: env.time - 1 / 30 })).get('camera');
    zb = Math.min(0.14, Math.abs(Math.log(cam.zoom / before.zoom)) * zoomBlur);
  }
  if (tilt < 0.01 && zb < 0.004) return swMapDrawFlat(ctx, comp, spec, env);
  const { W, H } = env;
  const flat = swMapCanvas('flat', W, H), fc = flat.getContext('2d');
  fc.setTransform(1, 0, 0, 1, 0, 0); fc.clearRect(0, 0, W, H);
  SWMAP.deferLabels = true; SWMAP.deferred = null;
  try { swMapDrawFlat(fc, comp, spec, env); } finally { SWMAP.deferLabels = false; }
  const labelsLater = SWMAP.deferred; SWMAP.deferred = null;
  let pic = flat;
  if (tilt >= 0.01) { pic = swMapCanvas('tilted', W, H); swMapTiltWarp(flat, pic, W, H, tilt); }
  ctx.save();
  ctx.drawImage(pic, 0, 0, W, H);
  if (zb >= 0.004) {   /* outward zoom blur: copies scaled about the centre, each an equal share of the mix */
    const n = 8;
    for (let i = 1; i < n; i++) {
      const sc = 1 + zb * i / (n - 1);
      ctx.globalAlpha = 1 / (i + 1);
      ctx.drawImage(pic, W / 2 - W * sc / 2, H / 2 - H * sc / 2, W * sc, H * sc);
    }
  }
  ctx.restore();
  if (labelsLater) labelsLater(ctx);
};

function swMapDrawFlat(ctx, comp, spec, env) {
  SWMAP.theme = spec.labelTheme && typeof spec.labelTheme === 'object' ? spec.labelTheme : null;
  const geo = swMapGeo();
  const { W, H } = env;
  const proj = SWMAP_PROJ[spec.projection] || SWMAP_PROJ.mercator;
  const pose = swMapPose(spec, env);
  const cam = pose.get('camera');
  const [cx, cy] = proj.f(cam.center[0], cam.center[1]);
  const s = W / proj.width * cam.zoom;
  const toScreen = (lon, lat) => { const [x, y] = proj.f(lon, lat); return [W / 2 + (x - cx) * s, H / 2 - (y - cy) * s]; };

  ctx.save();
  ctx.fillStyle = spec.ocean || '#0B1633';
  ctx.fillRect(0, 0, W, H);
  /* the camera's roll: the world turns about the frame's centre, labels stay upright */
  const roll = swMapNum(cam.rotate, 0) * SWMAP_R;
  if (roll) { ctx.translate(W / 2, H / 2); ctx.rotate(roll); ctx.translate(-W / 2, -H / 2); }
  const rolled = ([x, y]) => roll ? [W / 2 + (x - W / 2) * Math.cos(roll) - (y - H / 2) * Math.sin(roll), H / 2 + (x - W / 2) * Math.sin(roll) + (y - H / 2) * Math.cos(roll)] : [x, y];
  /* the earth's own pictures under the map (Mercator only): blurred while the camera flies fast */
  const pics = (spec.projection || 'mercator') === 'mercator' && Array.isArray(spec.imagery) ? spec.imagery : [];
  if (pics.length) {
    let blur = 0;
    if (swMapNum(spec.motionBlur, 1) > 0) {
      const before = swMapPose(spec, Object.assign({}, env, { time: env.time - 1 / 30 })).get('camera');
      const [bx, by] = proj.f(before.center[0], before.center[1]);
      const moved = Math.hypot(bx - cx, by - cy) * s;
      const zoomed = Math.abs(Math.log(cam.zoom / before.zoom)) * W;
      blur = Math.min(22, (moved * 0.06 + zoomed * 0.05) * swMapNum(spec.motionBlur, 1));
    }
    const look = typeof spec.imageryFilter === 'string' ? spec.imageryFilter : '';   /* e.g. 'brightness(1.1) saturate(1.2)' */
    if (blur > 0.6 || look) ctx.filter = `${look} ${blur > 0.6 ? `blur(${blur.toFixed(1)}px)` : ''}`.trim();
    ctx.imageSmoothingQuality = 'high';
    for (const pic of pics) {
      const img = typeof getImage === 'function' ? getImage(pic.src) : null;
      const bd = pic.bounds;
      if (!img || !Array.isArray(bd) || bd.length < 4) continue;
      const [x0, y0] = toScreen(bd[0], bd[3]), [x1, y1] = toScreen(bd[2], bd[1]);
      if (x1 < -W || x0 > 2 * W || y1 < -H || y0 > 2 * H) continue;
      if ((x1 - x0) < 4) continue;
      /* a sharper close-up shows only as the camera nears its own zoom (fading in from a third of it to two
         thirds), so it never sits as a patch on a wider view */
      const near = pic.zoom > 0 ? Math.max(0, Math.min(1, (Math.log2(cam.zoom / pic.zoom) + 1.6) / 1.0)) : 1;
      if (near <= 0) continue;
      ctx.globalAlpha = Math.max(0, Math.min(1, swMapNum(pic.opacity, 1))) * near;
      ctx.drawImage(img, x0, y0, x1 - x0, y1 - y0);
    }
    ctx.globalAlpha = 1;
    ctx.filter = 'none';
    if (spec.imageryShade) { ctx.fillStyle = spec.imageryShade; ctx.fillRect(0, 0, W, H); }
  }
  const relief = pics.length > 0;
  if (!geo) {   /* the page was made without the world: say so on the frame rather than draw an empty sea */
    swMapLabel(ctx, 'map: no world data (SW_GEO)', W / 2, H / 2, { size: 40 });
    ctx.restore();
    return;
  }
  const g = spec.graticule === undefined ? (relief ? false : { every: 30 }) : spec.graticule;
  if (g) {
    ctx.strokeStyle = g.color || 'rgba(255,255,255,0.06)';
    ctx.lineWidth = swMapNum(g.width, 1.5);
    const every = Math.max(5, swMapNum(g.every, 30));
    ctx.beginPath();
    for (let lon = -180; lon <= 180; lon += every) for (let lat = -80; lat <= 80; lat += 2) { const [x, y] = toScreen(lon, lat); if (lat === -80) ctx.moveTo(x, y); else ctx.lineTo(x, y); }
    for (let lat = -60; lat <= 60; lat += every) for (let lon = -180; lon <= 180; lon += 2) { const [x, y] = toScreen(lon, lat); if (lon === -180) ctx.moveTo(x, y); else ctx.lineTo(x, y); }
    ctx.stroke();
  }
  /* all the land at once */
  ctx.beginPath();
  const land = new Path2D();
  for (const c of Object.values(geo)) {
    for (const r of c.rings) {
      for (let i = 0; i < r.length; i += 2) { const [x, y] = toScreen(r[i], r[i + 1]); if (i === 0) land.moveTo(x, y); else land.lineTo(x, y); }
      land.closePath();
    }
  }
  const landV = pose.get('land').opacity;
  if (landV > 0) {
    ctx.globalAlpha = Math.max(0, Math.min(1, landV));
    if (!relief) { ctx.fillStyle = spec.landColor || '#1B3164'; ctx.fill(land); }
    ctx.strokeStyle = spec.border || (relief ? 'rgba(255,255,255,0.55)' : '#2E4C8C');
    ctx.lineWidth = swMapNum(spec.borderWidth, relief ? 2 : 1.2);
    ctx.lineJoin = 'round';
    ctx.stroke(land);
    ctx.globalAlpha = 1;
  }

  const paint = (o, opacity) => {
    ctx.globalAlpha = Math.max(0, Math.min(1, opacity));
    if (o.glow) { ctx.shadowColor = o.stroke || o.fill || '#FFC531'; ctx.shadowBlur = 24; }
    if (o.fill) { ctx.fillStyle = o.fill; ctx.fill(); }
    ctx.shadowBlur = 0;
    if (o.flag) {
      /* flagBox [w, s, e, n]: the flag is fitted to this box instead of the country's largest piece
         (Morocco's star stays in view when only the north is on screen) */
      if (Array.isArray(o.flagBox)) { const p0 = toScreen(o.flagBox[0], o.flagBox[3]), p1 = toScreen(o.flagBox[2], o.flagBox[1]); SWMAP.box = [p0[0], p0[1], p1[0], p1[1]]; }
      swMapFlagFill(ctx, o.flag, opacity * swMapNum(o.flagOpacity, 1));
    }
    ctx.globalAlpha = Math.max(0, Math.min(1, opacity));
    if (o.stroke) { ctx.strokeStyle = o.stroke; ctx.lineWidth = swMapNum(o.strokeWidth, 3); ctx.setLineDash(Array.isArray(o.dash) ? o.dash : []); ctx.stroke(); ctx.setLineDash([]); }
    ctx.globalAlpha = 1;
  };
  const labels = [];
  for (const c of spec.countries || []) {
    /* one country by its code, or a region of several (codes: [...]) lit and faded as one */
    const members = (Array.isArray(c.codes) ? c.codes : [c.id]).map(k => geo[k]).filter(Boolean);
    const v = pose.get(String(c.id));
    if (!members.length || !v || v.opacity <= 0) continue;
    swMapPath(ctx, members.flatMap(m => m.rings), toScreen, null);
    paint(c, v.opacity);
    if (c.label) {
      const at = Array.isArray(c.labelAt) ? c.labelAt : members[0].label;
      labels.push([typeof c.label === 'string' ? c.label : members[0].tr, toScreen(at[0], at[1]), { color: c.labelColor, size: c.labelSize }, v.opacity]);
    }
  }
  for (const m of spec.moves || []) {
    const country = geo[m.country];
    const v = pose.get(String(m.id));
    if (!country || !v || v.opacity <= 0 || !Array.isArray(m.to)) continue;
    const place = swMapCarry(country.label, m.to, Math.max(0, Math.min(1, v.progress)));
    swMapPath(ctx, country.rings, toScreen, place);
    paint(m, v.opacity);
    if (m.label) { const at = place(country.label[0], country.label[1]); labels.push([typeof m.label === 'string' ? m.label : country.tr, toScreen(at[0], at[1]), { color: m.labelColor, size: m.labelSize }, v.opacity]); }
  }
  for (const x of spec.shapes || []) {
    const v = x.id ? pose.get(String(x.id)) : { opacity: swMapNum(x.opacity, 1) };
    if (!v || v.opacity <= 0) continue;
    swMapPath(ctx, swMapRings(x.rings), toScreen, null);
    paint(x, v.opacity);
  }
  for (const l of spec.lines || []) {
    const v = l.id ? pose.get(String(l.id)) : { opacity: swMapNum(l.opacity, 1), progress: 1 };
    if (!v || v.opacity <= 0 || !Array.isArray(l.points)) continue;
    ctx.globalAlpha = Math.max(0, Math.min(1, v.opacity));
    swMapLine(ctx, l.points.filter(Array.isArray).map(p => toScreen(swMapNum(p[0], 0), swMapNum(p[1], 0))), l, v.progress);
    ctx.globalAlpha = 1;
  }
  for (const c of spec.circles || []) {
    const v = c.id ? pose.get(String(c.id)) : { opacity: swMapNum(c.opacity, 1) };
    if (!v || v.opacity <= 0 || !Array.isArray(c.at)) continue;
    const [x, y] = toScreen(c.at[0], c.at[1]);
    const r = swMapNum(c.radius, 60) * (c.pulse ? 1 + 0.08 * Math.sin(env.time * 6) : 1) * Math.min(1.2, Math.max(0.2, v.opacity));
    ctx.globalAlpha = Math.max(0, Math.min(1, v.opacity));
    ctx.beginPath(); ctx.arc(x, y, r, 0, 2 * Math.PI);
    if (c.fill) { ctx.fillStyle = c.fill; ctx.fill(); }
    ctx.lineWidth = swMapNum(c.width, 6) + 4; ctx.strokeStyle = 'rgba(0,0,0,0.45)'; ctx.stroke();
    ctx.lineWidth = swMapNum(c.width, 6); ctx.strokeStyle = c.color || '#FFE14D'; ctx.stroke();
    ctx.beginPath(); ctx.arc(x, y, swMapNum(c.width, 6) * 1.3, 0, 2 * Math.PI); ctx.fillStyle = c.color || '#FFE14D'; ctx.fill();
    ctx.globalAlpha = 1;
  }
  for (const f of spec.figures || []) swMapFigure(ctx, f, f.id ? pose.get(String(f.id)) : null, toScreen, cam, env);
  for (const l of spec.labels || []) {
    const v = l.id ? pose.get(String(l.id)) : { opacity: swMapNum(l.opacity, 1), value: swMapNum(l.value, 0) };
    if (!v || v.opacity <= 0) continue;
    const where = Array.isArray(l.screen) ? [swMapNum(l.screen[0], 0.5) * W, swMapNum(l.screen[1], 0.5) * H] : Array.isArray(l.at) ? toScreen(l.at[0], l.at[1]) : null;
    if (!where) continue;
    let o = l;
    if (swMapNum(l.zoomRef, 0) > 0) o = Object.assign({}, l, { size: swMapNum(l.size, 46) * Math.max(0.25, Math.min(1.6, Math.sqrt(cam.zoom / l.zoomRef))) });
    if (Array.isArray(l.leader)) o = Object.assign({}, o, { _to: toScreen(l.leader[0], l.leader[1]) });
    labels.push([String(l.text || '').replace('{n}', Math.round(v.value).toLocaleString('tr-TR')), where, o, v.opacity]);
  }
  ctx.restore();
  /* labels are drawn last; when the camera is tilted or zoom-blurred they go on top, sharp (SWMAP.deferLabels) */
  const drawLabels = (ctx) => {
  ctx.save();
  for (const [text, at, o0, opacity] of labels) {
    const [x, y] = rolled(at);
    const o = o0._to ? Object.assign({}, o0, { _to: rolled(o0._to) }) : o0;
    const pops = o.style === 'sticker' || o.style === 'title' || o.style === 'glow';
    ctx.globalAlpha = Math.max(0, Math.min(1, opacity));
    if (o._to) {   /* the leader: from just under the text to a dot on the place */
      const y0 = y + swMapNum(o.size, 46) * 0.55;
      ctx.save();
      ctx.shadowColor = 'rgba(0,0,0,0.5)'; ctx.shadowBlur = 4;
      ctx.strokeStyle = '#FFFFFF'; ctx.lineWidth = 2.5;
      ctx.beginPath(); ctx.moveTo(x, y0); ctx.lineTo(o._to[0], o._to[1]); ctx.stroke();
      ctx.fillStyle = '#FFFFFF'; ctx.beginPath(); ctx.arc(o._to[0], o._to[1], 6, 0, 2 * Math.PI); ctx.fill();
      ctx.restore();
    }
    swMapLabel(ctx, text, x, y, o, pops ? Math.max(0.05, opacity) : 1);
  }
  ctx.globalAlpha = 1;
  ctx.restore();
  };
  if (SWMAP.deferLabels) SWMAP.deferred = drawLabels; else drawLabels(ctx);
}

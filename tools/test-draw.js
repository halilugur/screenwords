/*
 * Checks the drawing toolkit's pure math (no canvas needed):
 *
 *   screenwords dev test-draw
 *
 * Loads the component modules the pages embed, in page order, into one
 * scope and exercises SVG path parsing, trim, morph, viewBox fitting,
 * layout, the spring follower, two-bone IK, visemes, word beats, and draws
 * the character and SVG layers on a recording mock canvas in every look and
 * with malformed input (no NaN geometry, balanced save/restore, no snaps
 * between keyframed poses), then draws every catalog id through the shared
 * chain with default, typical and malformed params. Exits non-zero
 * with the failing check's message.
 */
const dir = join('src', 'assets', 'components');
const src = ['00-registry.js', '01-catalog.js', '02-helpers.js', '02a-vector.js', '02b-figure.js', '02c-toon.js', '02d-kit.js', '02e-conversation.js', '02f-sets.js', '02g-story.js', '02h-fx.js', '02i-scenery.js', '02j-profile.js', '02k-objects.js', '02l-space.js', '02m-solid.js']
  .map(f => readFileSync(join(dir, f), 'utf8')).join('\n');
/* A recording stand-in for the canvas: every coordinate handed to it must
   be finite (canvas silently drops NaN geometry, so a NaN shows up as a
   missing limb rather than an error) and save/restore must balance. */
const bad = [];
const finite = (where, args) => {
  for (const a of args) if (typeof a === 'number' && !Number.isFinite(a)) { bad.push(`${where}(${args.map(String).join(', ')})`); return; }
};
const PATH_OPS = ['moveTo', 'lineTo', 'bezierCurveTo', 'quadraticCurveTo', 'arc', 'arcTo', 'ellipse', 'rect', 'roundRect', 'closePath'];
class Path2D {
  addPath(p, m) { if (m) finite('addPath', [m.a, m.b, m.c, m.d, m.e, m.f]); }
}
for (const op of PATH_OPS) Path2D.prototype[op] = function (...a) { finite(op, a); };
class DOMMatrix {
  constructor(m) { Object.assign(this, m || { a: 1, b: 0, c: 0, d: 1, e: 0, f: 0 }); }
  multiply(n) {
    const m = this;
    return new DOMMatrix({ a: m.a * n.a + m.c * n.b, b: m.b * n.a + m.d * n.b, c: m.a * n.c + m.c * n.d, d: m.b * n.c + m.d * n.d, e: m.a * n.e + m.c * n.f + m.e, f: m.b * n.e + m.d * n.f + m.f });
  }
  translate(x, y) { return this.multiply({ a: 1, b: 0, c: 0, d: 1, e: x, f: y }); }
  rotate(deg) { const r = deg * Math.PI / 180, c = Math.cos(r), s = Math.sin(r); return this.multiply({ a: c, b: s, c: -s, d: c, e: 0, f: 0 }); }
  scale(x, y) { return this.multiply({ a: x, b: 0, c: 0, d: y ?? x, e: 0, f: 0 }); }
}
class MockCtx {
  constructor() {
    this.depth = 0;
    this.fillStyle = this.strokeStyle = this.shadowColor = '#000';
    this.font = '10px sans-serif'; this.textAlign = 'left'; this.textBaseline = 'alphabetic';
    this.lineCap = 'butt'; this.lineJoin = 'miter'; this.globalCompositeOperation = 'source-over';
    this._num = { lineWidth: 1, globalAlpha: 1, shadowBlur: 0, shadowOffsetX: 0, shadowOffsetY: 0, lineDashOffset: 0, miterLimit: 10 };
  }
  save() { this.depth++; }
  restore() { if (this.depth === 0) bad.push('restore() without save()'); else this.depth--; }
  measureText(t) { return { width: String(t).length * 8 }; }
  createLinearGradient(...a) { finite('createLinearGradient', a); return { addColorStop: (o) => finite('addColorStop', [o]) }; }
  createRadialGradient(...a) { finite('createRadialGradient', a); return { addColorStop: (o) => finite('addColorStop', [o]) }; }
  setLineDash(d) { finite('setLineDash', d || []); }
  getLineDash() { return []; }
}
for (const key of ['lineWidth', 'globalAlpha', 'shadowBlur', 'shadowOffsetX', 'shadowOffsetY', 'lineDashOffset', 'miterLimit']) {
  Object.defineProperty(MockCtx.prototype, key, {
    get() { return this._num[key]; },
    set(v) { finite(key, [v]); this._num[key] = v; }
  });
}
for (const op of [...PATH_OPS, 'beginPath', 'fill', 'stroke', 'clip', 'fillRect', 'strokeRect', 'clearRect', 'fillText', 'strokeText',
  'translate', 'rotate', 'scale', 'transform', 'setTransform', 'resetTransform', 'drawImage']) {
  MockCtx.prototype[op] = function (...a) { finite(op, a); };
}

const ctx = vm.createContext({ console, Math, Map, Array, Object, String, Number, JSON, isFinite, parseFloat, parseInt, Path2D, DOMMatrix });
vm.runInContext(src + '\n;globalThis.__sw = { SWDraw, swParsePath, swTrim, swBox, swBeat, swAutoDirect, swStoryBlocking, swStoryAt, SW_SIDE_POSES, swKitParts, SW_KIT_HATS, SW_OBJECTS, SW_SHOULDER, swM4, swSolidShape, swSolidObj, swSolidKey };', ctx);
const { SWDraw, swParsePath, swTrim, swBeat, swAutoDirect, swStoryBlocking, swStoryAt, SW_SIDE_POSES, swKitParts, SW_KIT_HATS, SW_OBJECTS, SW_SHOULDER, swM4, swSolidShape, swSolidObj, swSolidKey } = ctx.__sw;

let failed = 0;
const near = (a, b, eps) => Math.abs(a - b) <= (eps ?? 1e-6);
function check(name, ok, detail) {
  if (ok) return;
  failed++;
  console.error(`FAIL ${name}${detail ? ': ' + detail : ''}`);
}

// Path parsing: lines, relative moves, arcs, cubic/quadratic lengths.
{
  const sq = swParsePath('M0 0 H10 V10 H0 Z');
  check('square: one closed subpath', sq.length === 1 && sq[0].closed);
  check('square: perimeter 40', near(sq[0].len, 40, 1e-9), sq[0].len);
  const circle = swParsePath('M50 50 m-30 0 a30 30 0 1 0 60 0 a30 30 0 1 0 -60 0');
  check('circle: a moveto followed by moveto draws nothing', circle.length === 1, circle.length);
  check('circle: length 2*pi*r', near(circle[0].len, 2 * Math.PI * 30, 0.6), circle[0].len);
  const far = circle[0].pts.reduce((m, p) => Math.max(m, Math.hypot(p[0] - 50, p[1] - 50)), 0);
  check('circle: every sample on the circle', near(far, 30, 0.05), far);
  const quad = swParsePath('M0 0 Q50 0 100 0');
  check('collinear quadratic: length 100', near(quad[0].len, 100, 1e-6), quad[0].len);
  const rel = swParsePath('m10 10 l5 0 l0 5');
  check('relative lineto after moveto', near(rel[0].len, 10, 1e-9) && rel[0].pts[2][0] === 15 && rel[0].pts[2][1] === 15);
  const implicit = swParsePath('M0 0 10 0 10 10');
  check('implicit lineto after moveto', near(implicit[0].len, 20, 1e-9));
  check('pathLength sums subpaths', near(SWDraw.pathLength('M0 0 H10 M0 5 H20'), 30, 1e-9));
}

// A place with depth: distance makes things smaller and nearer the horizon,
// what is described last is not what is drawn last, and stairs climb.
{
  const c = new MockCtx();
  const s = SWDraw.space(c, { W: 1080, H: 1920, horizon: 0.4, front: 0.9, depth: 1000 });
  const near = s.at(200, 0, 0), far = s.at(200, 1000, 0), farther = s.at(200, 9000, 0);
  check('space: the front line is where it was put', near.y === 0.9 * 1920 && near.scale === 1, JSON.stringify(near));
  check('space: twice the eye\'s distance away, half as large', near.scale === 1 && Math.abs(far.scale - 0.5) < 1e-9, far.scale);
  check('space: the ground climbs to the horizon and never passes it', far.y < near.y && farther.y < far.y && farther.y > 0.4 * 1920, [near.y, far.y, farther.y].join(' '));
  check('space: what is left of the middle draws toward it with distance', far.x > near.x && far.x < 540 && farther.x > far.x, [near.x, far.x, farther.x].join(' '));
  check('space: height shrinks with distance too', near.y - s.at(200, 0, 100).y === 100 && Math.abs(far.y - s.at(200, 1000, 100).y - 50) < 1e-9);
  const order = [];
  s.thing({ x: 0, z: 100 }, () => order.push('near'));
  s.thing({ x: 0, z: 900 }, () => order.push('far'));
  s.thing({ x: 0, z: 500 }, () => order.push('middle'));
  s.paint();
  check('space: far things are painted first', order.join(' ') === 'far middle near', order.join(' '));
  const st = s.stairs({ x: 540, z: 200, steps: 5, rise: 40, run: 80, dir: 'back' });
  check('space: stairs going back climb and recede', st.step(0).y === 40 && st.step(4).y === 200 && st.step(4).z > st.step(0).z && st.top === st.step(4), JSON.stringify([st.step(0), st.step(4)]));
  const side = s.stairs({ x: 100, z: 300, steps: 3, rise: 30, run: 60, dir: 'right' });
  check('space: stairs going across climb to the right', side.step(2).x > side.step(0).x && side.step(2).y === 90 && side.step(0).z === side.step(2).z);
  const before = bad.length;
  s.sky(['#123', '#456']); s.floor({ color: '#777', lines: 6 });
  s.box({ x: 800, z: 400, w: 200, d: 200, h: 300, color: '#A55' });
  s.figure(Object.assign({ scale: 2 }, st.step(2)));
  s.paint();
  check('space: a scene draws finite geometry with its saves balanced', bad.length === before && c.depth === 0, bad.slice(before, before + 3).join('; '));
  const tall = f => f.feet.y - f.head.y;
  const here = s.last;
  s.figure({ x: 540, z: 0, scale: 2 }); s.paint();
  check('space: a figure is as large as its distance makes it', here && Math.abs(tall(here) / tall(s.last) - s.at(0, st.step(2).z, 0).scale) < 1e-6, here ? tall(here) / tall(s.last) : 'no figure');
  s.figure(Object.assign({ scale: 2 }, st.step(2))); s.paint();
  const tread = s.at(st.step(2).x, st.step(2).z, st.step(2).y);
  check('space: its feet are on the tread it was given', s.last && Math.abs(s.last.feet.y - tread.y) < 1e-6 && Math.abs(s.last.feet.x - tread.x) < 1e-6, s.last ? JSON.stringify([s.last.feet, tread]) : 'no figure');
}

// Solid things: the matrices put a point where a camera would see it, the
// shapes are closed sets of triangles, and a model is read from OBJ text.
{
  const eye = swM4.lookAt([0, 0, 5], [0, 0, 0], [0, 1, 0]);
  const seen = swM4.point(eye, [1, 2, 0]);
  check('solid: the camera looks down its own -z', near(seen[0], 1, 1e-6) && near(seen[1], 2, 1e-6) && near(seen[2], -5, 1e-6), seen.join(' '));
  const turned = swM4.point(swM4.place([10, 0, 0], [0, 90, 0], 2), [1, 0, 0]);
  check('solid: a thing is scaled, turned about y, then moved', near(turned[0], 10, 1e-5) && near(turned[1], 0, 1e-5) && near(turned[2], -2, 1e-5), turned.join(' '));
  const both = swM4.point(swM4.mul(swM4.place([0, 3, 0]), swM4.place([1, 0, 0])), [0, 0, 0]);
  check('solid: matrices multiply right to left', near(both[0], 1, 1e-6) && near(both[1], 3, 1e-6), both.join(' '));
  for (const [shape, size, tris] of [['box', [2, 1, 3], 12], ['plane', [4, 4], 2], ['sphere', 1, 24 * 40 * 2], ['cylinder', [1, 2], 40 * 4], ['cone', [1, 2], 40 * 2], ['torus', [1, 0.3], 40 * 20 * 2]]) {
    const m = swSolidShape(shape, size);
    const unit = Array.from({ length: m.normals.length / 3 }, (_, i) => Math.hypot(m.normals[i * 3], m.normals[i * 3 + 1], m.normals[i * 3 + 2]));
    check(`solid ${shape}: ${tris} triangles, every corner with a direction of length one`, m.positions.length === tris * 9 && m.normals.length === tris * 9 && unit.every(l => near(l, 1, 1e-3)) && m.positions.every(Number.isFinite), m.positions.length / 9);
  }
  const box = swSolidShape('box', [2, 4, 6]).positions;
  const reach = axis => Math.max(...Array.from({ length: box.length / 3 }, (_, i) => Math.abs(box[i * 3 + axis])));
  check('solid box: as wide, high and deep as asked', reach(0) === 1 && reach(1) === 2 && reach(2) === 3, [reach(0), reach(1), reach(2)].join(' '));
  const model = swSolidObj('# a square and a triangle\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1 2 3 4\nf 1/1 2/2 -2');
  check('solid obj: a four-cornered face is two triangles, corners may be counted from the end', model.positions.length === 3 * 9 && near(model.normals[2], 1, 1e-6), model.positions.length / 9);
  check('solid obj: text that is no model is an empty one', swSolidObj('hello').positions.length === 0 && swSolidObj(null).positions.length === 0);
  /* two leaves made in code: same length, same first corners, same faces, one corner apart */
  const leafA = 'v 0 0 0\nv 1.0000 0 0\nv 1 1 0\nf 1 2 3', leafB = 'v 0 0 0\nv 0.2125 0 0\nv 1 1 0\nf 1 2 3';
  check('solid obj: models that differ only inside keep their own shapes', leafA.length === leafB.length && swSolidKey(leafA) !== swSolidKey(leafB) && swSolidKey(leafA) === swSolidKey(String(leafA)), [swSolidKey(leafA), swSolidKey(leafB)].join(' '));
  /* where there is no WebGL nothing is drawn, and a point can still be placed */
  const r = SWDraw.solid(new MockCtx(), { camera: { yaw: 0, pitch: 0, distance: 10, target: [0, 1, 0] }, things: [{ shape: 'box' }] }, { W: 1080, H: 1920 });
  const mid = r.project([0, 1, 0]), right = r.project([1, 1, 0]), up = r.project([0, 2, 0]);
  check('solid: what the camera looks at is in the middle of the frame', r.ok === false && near(mid.x, 540, 1e-3) && near(mid.y, 960, 1e-3), JSON.stringify(mid));
  check('solid: right is right and up is up', right.x > mid.x && near(right.y, mid.y, 1e-3) && up.y < mid.y && near(up.x, mid.x, 1e-3));
}

// Trim: half of a 0..100 line ends at x = 50.
{
  const t = swTrim(swParsePath('M0 0 H100'), 0, 0.5);
  const end = t[0].pts[t[0].pts.length - 1];
  check('trim end at half length', near(end[0], 50, 1e-9) && near(end[1], 0, 1e-9), JSON.stringify(end));
  const mid = swTrim(swParsePath('M0 0 H100'), 0.25, 0.75);
  check('trim window', near(mid[0].pts[0][0], 25, 1e-9) && near(mid[0].pts[mid[0].pts.length - 1][0], 75, 1e-9));
  const p = SWDraw.pointOnPath('M0 0 H100 V100', 0.75);
  check('pointOnPath at 75% of an L', near(p.x, 100, 1e-6) && near(p.y, 50, 1e-6) && near(p.angle, Math.PI / 2, 0.02), JSON.stringify(p));
}

// Morph: endpoints reproduce the inputs; the midpoint of a circle and a
// square of opposite winding stays a full shape (no collapse).
{
  const circle = 'M50 50 m-30 0 a30 30 0 1 0 60 0 a30 30 0 1 0 -60 0';
  const square = 'M20 20 H80 V80 H20 Z';
  const area = pts => Math.abs(pts.reduce((m, p, j) => { const q = pts[(j + 1) % pts.length]; return m + p[0] * q[1] - q[0] * p[1]; }, 0) / 2);
  const m0 = SWDraw.morph(circle, square, 0, 128)[0].pts;
  const m1 = SWDraw.morph(circle, square, 1, 128)[0].pts;
  const mh = SWDraw.morph(circle, square, 0.5, 128)[0].pts;
  check('morph t=0 is the circle', near(area(m0), Math.PI * 900, 60), area(m0));
  check('morph t=1 is the square', near(area(m1), 3600, 60), area(m1));
  check('morph midpoint keeps its area', area(mh) > 2600 && area(mh) < 3700, area(mh));
}

// viewBox fit (preserveAspectRatio).
{
  const box = { x: 100, y: 200, width: 400, height: 200 };
  const meet = SWDraw.fitViewBox([0, 0, 100, 100], box, 'xMidYMid meet');
  check('meet scales by the smaller axis', near(meet.sx, 2) && near(meet.sy, 2));
  check('meet centres horizontally', near(meet.tx, 200) && near(meet.ty, 200), JSON.stringify(meet));
  const slice = SWDraw.fitViewBox([0, 0, 100, 100], box, 'xMinYMin slice');
  check('slice scales by the larger axis', near(slice.sx, 4) && near(slice.tx, 100) && near(slice.ty, 200));
  const none = SWDraw.fitViewBox('10 10 100 50', box, 'none');
  check('none stretches each axis', near(none.sx, 4) && near(none.sy, 4) && near(none.tx, 60) && near(none.ty, 160));
}

// Layout: rows/grids tile the area; resolve separates and keeps inside.
{
  const L = SWDraw.layout;
  const area = { x: 0, y: 0, width: 1000, height: 400 };
  const row = L.row(4, area, 20);
  check('row: 4 equal boxes', row.length === 4 && near(row[0].width, 235) && near(row[3].x + row[3].width, 1000));
  const grid = L.grid(5, 2, area, 10);
  check('grid: 5 items in 2 columns, 3 rows', grid.length === 5 && near(grid[4].y, 2 * (380 / 3 + 10)) && near(grid[1].x, 505));
  const side = L.anchorTo({ x: 100, y: 100, width: 200, height: 100 }, 'right', 24, { width: 50, height: 40 });
  check('anchorTo right sits gap px outside, centred', near(side.x, 324) && near(side.cy, 150));
  const res = L.resolve([
    { x: 100, y: 100, width: 300, height: 150 },
    { x: 200, y: 150, width: 300, height: 150 },
    { x: 260, y: 120, width: 300, height: 150 }
  ], { x: 0, y: 0, width: 1080, height: 800 }, 16);
  let overlap = false;
  for (let i = 0; i < res.length; i++) for (let j = i + 1; j < res.length; j++) {
    const a = res[i], b = res[j];
    if (a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height) overlap = true;
  }
  check('resolve leaves no overlaps', !overlap, JSON.stringify(res.map(b => [b.x, b.y])));
  check('resolve keeps boxes inside the area', res.every(b => b.x >= 0 && b.y >= 0 && b.x + b.width <= 1080 && b.y + b.height <= 800));
  const px = L.fitInside({ x: 1000, y: -40, width: 200, height: 100, }, area);
  check('fitInside clamps into the area', near(px.x, 800) && near(px.y, 0));
  check('a 1 px box is not mistaken for a fraction', near(L.row(1, { x: 1, y: 1, width: 1, height: 1 }, 0)[0].x, 1));
}

// Spring follower: settles on a constant, lags then overshoots a step, and
// is a pure function of time.
{
  const f = SWDraw.follow(() => 5, 3, {});
  check('follow settles on a constant signal', near(f, 5, 1e-9), f);
  const step = t => (t >= 1 ? 1 : 0);
  const at = t => SWDraw.follow(step, t, { freq: 2, damping: 0.3, window: 2, steps: 200 });
  check('follow lags right after a step', at(1.05) < 0.3, at(1.05));
  const peak = Math.max(...[1.2, 1.25, 1.3, 1.35, 1.4].map(at));
  check('underdamped follow overshoots', peak > 1.05, peak);
  check('follow is deterministic', at(1.3) === at(1.3));
}

// Two-bone IK: the chain reaches a reachable target with exact bone lengths.
{
  const r = SWDraw.ik2(0, 0, 60, 50, 60, 56, 1);
  check('ik2 reaches the target', near(r.ex, 60, 1e-6) && near(r.ey, 50, 1e-6), JSON.stringify(r));
  check('ik2 keeps the upper bone length', near(Math.hypot(r.jx, r.jy), 60, 1e-9));
  check('ik2 keeps the lower bone length', near(Math.hypot(r.ex - r.jx, r.ey - r.jy), 56, 1e-9));
  const far = SWDraw.ik2(0, 0, 1000, 0, 60, 56, 1);
  check('ik2 stops at full reach toward an unreachable target', far.ex > 115 && far.ex <= 116 && near(far.ey, 0, 1));
}

// Visemes follow the letters under the playhead.
{
  const w = [{ id: 'a', text: 'mama', start: 0, end: 1 }, { id: 'b', text: 'oof', start: 1, end: 2 }];
  check('M at the start of "mama"', SWDraw.viseme(w, 0.1).key === 'M');
  const a = SWDraw.viseme(w, 0.35);
  check('A in the open vowel of "mama"', a.key === 'A' && a.open > 0.6, JSON.stringify(a));
  check('closed lips on M', SWDraw.viseme(w, 0.55).open < 0.2);
  check('rounded lips on "oo"', SWDraw.viseme(w, 1.3).round > 0.9);
  check('rest between words', SWDraw.viseme(w, 2.5).key === 'rest' && SWDraw.viseme(w, 2.5).open === 0);
  check('Turkish dotless i maps to E', SWDraw.viseme([{ id: 'c', text: 'ı', start: 0, end: 1 }], 0.5).key === 'E');
}

// Colour mixing used by the cel shader.
{
  check('mix halfway', SWDraw.mix('#000000', '#FFFFFF', 0.5) === 'rgb(128,128,128)', SWDraw.mix('#000000', '#FFFFFF', 0.5));
  check('short hex', SWDraw.mix('#F00', '#F00', 0.3) === 'rgb(255,0,0)');
  check('rgba alpha carried', /rgba\(0,0,0,0\.500\)/.test(SWDraw.mix('rgba(0,0,0,0.5)', 'rgba(0,0,0,0.5)', 0)));
}

// The character draws every combination of its looks without a NaN
// coordinate, an exception or an unbalanced save/restore.
{
  const W = 1080, H = 1920;
  const boxes = [{ id: 'card', componentId: 'statBadge', x: 600, y: 500, width: 300, height: 160, cx: 750, cy: 580, w: 300, h: 160 }];
  const env = { W, H, boxes, boxOf: id => boxes.find(b => b.id === id || b.componentId === id) || null };
  const words = [{ id: 'a', text: 'Hello', start: 0.2, end: 0.6 }, { id: 'b', text: 'WORLD!', start: 0.7, end: 1.2 }];
  const draw = (o, label) => {
    const c = new MockCtx(), before = bad.length;
    let r = null;
    try { r = SWDraw.character(c, Object.assign({}, env, o)); }
    catch (e) { check(`character ${label} throws`, false, e && e.stack ? e.stack.split('\n').slice(0, 3).join(' | ') : String(e)); return null; }
    if (c.depth !== 0) check(`character ${label} leaves save() open`, false, c.depth);
    if (bad.length > before) check(`character ${label} draws non-finite geometry`, false, bad.slice(before, before + 3).join('; '));
    if (r && !(Number.isFinite(r.fingertip.x) && Number.isFinite(r.fingertip.y) && Number.isFinite(r.head.x))) check(`character ${label} returns a non-finite fingertip`, false, JSON.stringify(r.fingertip));
    return r;
  };
  const poses = ['present', 'idle', 'point', 'wave', 'celebrate', 'think', 'explain', 'shrug', 'thumbsUp', 'hold', 'walk', 'moonwalk'];
  const outfits = ['jacket', 'suit', 'tshirt', 'hoodie', 'cape'];
  const hairs = ['modern', 'short', 'curly', 'bun', 'wavy', 'long', 'buzz', 'bald', 'none', 'mohawk'];
  const styles = ['detailed', 'flat', 'cartoon', 'geo'];
  check('every style is listed', JSON.stringify(SWDraw.characterStyles) === JSON.stringify(styles), JSON.stringify(SWDraw.characterStyles));
  for (const style of styles) for (const pose of poses) for (const outfit of outfits) for (const hairStyle of hairs) {
    const t = (poses.indexOf(pose) * 0.37 + hairs.indexOf(hairStyle) * 0.11) % 3;
    const r = draw({ style, pose, outfit, hairStyle, time: t, words, x: 0.3, y: 0.6, scale: 1.2, glasses: hairStyle === 'bun' }, `${style}/${pose}/${outfit}/${hairStyle}`);
    if (r && style !== 'detailed' && r.style !== style) check(`style ${style} is drawn by the stylised rig`, false, r.style);
  }
  const emotions = [...Object.keys(SWDraw.emotions), 'angry'];
  const hands = ['open', 'wave', 'relaxed', 'point', 'fist', 'thumbsUp', 'hold', 'peace'];
  for (const emotion of emotions) for (const handPose of hands) for (const facing of [1, -1]) {
    draw({ emotion, handPose, leftHandPose: handPose, facing, headTurn: facing * 0.8, headTilt: -0.5, time: 1.3 }, `${emotion}/${handPose}/${facing}`);
  }
  const odd = {
    'string coordinates': { x: 'abc', y: 'left', scale: 'big' },
    'NaN numbers': { x: NaN, y: NaN, scale: NaN, headTurn: NaN, pointAmount: NaN, time: NaN },
    'zero scale': { scale: 0 },
    'empty pointAt': { pointAt: {} },
    'unknown component id': { pointAt: 'missing' },
    'component id': { pointAt: 'card', pointAmount: 0.5 },
    'point inside a box': { pointAt: { x: 750, y: 580 } },
    'target behind the figure': { x: 900, pointAt: { x: 100, y: 1800 } },
    'target on the shoulder': { x: 500, y: 1000, pointAt: { x: 500, y: 900 } },
    'raw box': { pointAt: { x: 0.6, y: 0.2, width: 0.2, height: 0.1 }, aim: 'title' },
    'odd words': { words: [null, {}, { text: 42, start: 'x' }, { text: 'ok', start: 0.1, end: 0.3 }], time: 0.2 },
    'unsorted pose keys': { pose: [[2, 'wave'], [0, 'point'], ['x', 'think'], [1]], time: 1.2, localTime: 1.2 },
    'empty pose keys': { pose: [], emotion: [[0]] },
    'keyed numbers': { x: [[0, 0.1], [2, 0.8]], scale: [[0, 0.5], [1, 1.5]], headTurn: [[0, -1], [1, 1]], localTime: 0.7 },
    'malformed keys': { x: [0.2, 0.4], y: [[]], scale: [['a', 'b']], localTime: 0.5 },
    'hand overrides': { leftHand: { x: 0.1, y: 0.1 }, rightHand: { x: 2000, y: -500 } },
    'lookAt id': { lookAt: 'card' }, 'lookAt viewer': { lookAt: 'viewer' }, 'lookAt point': { lookAt: { x: 0.9, y: 0.1 } },
    'label and mouth': { label: 'Ada', mouth: 0.7, showPointerRay: true, pointAt: { x: 1000, y: 100 } },
    'body extremes': { bodyWidth: 9, bodyTurn: -9, walkAmount: 3, cadence: 0, vx: 1e9 }
  };
  for (const style of styles) for (const [label, o] of Object.entries(odd)) draw(Object.assign({ style, time: 0.9, words }, o), `${style}: ${label}`);
  for (const style of styles.slice(1)) for (const emotion of emotions) for (const handPose of hands) {
    draw({ style, emotion, handPose, leftHandPose: handPose, facing: -1, headTurn: -0.7, time: 0.5, words }, `${style}/${emotion}/${handPose}`);
  }
  check('character tolerates a missing opts object', (() => { const c = new MockCtx(); try { SWDraw.character(c); return c.depth === 0; } catch (e) { return false; } })());

  // Pose and pointing changes crossfade: no frame-to-frame fingertip snap.
  const maxJump = o => {
    let prev = null, jump = 0;
    for (let f = 0; f <= 180; f++) {
      const t = f / 60;
      const r = SWDraw.character(new MockCtx(), Object.assign({}, env, { time: t, localTime: t, x: 0.3, y: 0.6 }, o));
      if (prev) jump = Math.max(jump, Math.hypot(r.fingertip.x - prev.x, r.fingertip.y - prev.y));
      prev = r.fingertip;
    }
    return jump;
  };
  for (const style of styles) {
    const keyed = maxJump({ style, pose: [[0, 'present'], [1, 'wave'], [2, 'point']] });
    check(`${style}: pose keyframes crossfade without a snap`, keyed < 16, keyed.toFixed(1));
  }
  const ramp = maxJump({ pointAt: 'card', pointAmount: [[0, 0], [2, 1]] });
  check('pointAmount ramps the hand without a snap', ramp < 16, ramp.toFixed(1));
  const snap = SWDraw.character(new MockCtx(), Object.assign({}, env, { pose: [[0, 'present'], [1, 'wave']], localTime: 0.99 }));
  const after = SWDraw.character(new MockCtx(), Object.assign({}, env, { pose: [[0, 'present'], [1, 'wave']], localTime: 2 }));
  // Stylised pointing docks the fingertip just outside the target card.
  for (const style of styles.slice(1)) {
    const r = SWDraw.character(new MockCtx(), Object.assign({}, env, { style, x: 430, y: 700, scale: 1.3, pointAt: 'card', time: 1 }));
    const b = boxes[0], dx = Math.max(b.x - r.fingertip.x, 0, r.fingertip.x - (b.x + b.width)), dy = Math.max(b.y - r.fingertip.y, 0, r.fingertip.y - (b.y + b.height));
    const gap = Math.hypot(dx, dy);
    check(`${style}: fingertip docks beside the card`, gap > 10 && gap < 45, gap.toFixed(1));
  }
  // A cast member's look comes from the project's cast; the call wins.
  const ada = JSON.parse(readFileSync(join(dir, '..', '..', '..', 'examples', 'cast', 'ada.json'), 'utf8'));
  const castTable = { ada, kaan: { style: 'cartoon', shirtColor: '#F59E0B' } };
  const viaCast = SWDraw.character(new MockCtx(), Object.assign({}, env, { cast: 'kaan', castTable, time: 1 }));
  check('cast member supplies the style', viaCast.style === 'cartoon', viaCast.style);
  const override = SWDraw.character(new MockCtx(), Object.assign({}, env, { cast: 'kaan', castTable, style: 'geo', time: 1 }));
  check('call options override the cast member', override.style === 'geo', override.style);
  const unknown = SWDraw.character(new MockCtx(), Object.assign({}, env, { cast: 'nobody', castTable, time: 1 }));
  check('an unknown cast name falls back to the default kit', unknown.style === 'flat' && Number.isFinite(unknown.fingertip.x), unknown.style);
  // Illustrated parts: every pose, hand shape and viseme draws finite geometry.
  for (const pose of poses) for (const handPose of [undefined, ...hands]) {
    draw({ cast: 'ada', castTable, pose, handPose, time: 0.9, words, pointAt: pose === 'point' ? 'card' : null }, `ada/${pose}/${handPose}`);
  }
  draw({ cast: 'ada', castTable, emotion: 'sad', time: 3.7 }, 'ada blinking and sad');
  const tipAda = SWDraw.character(new MockCtx(), Object.assign({}, env, { cast: 'ada', castTable, x: 430, y: 700, scale: 1.3, pointAt: 'card', time: 1 }));
  const bA = boxes[0], gA = Math.hypot(Math.max(bA.x - tipAda.fingertip.x, 0, tipAda.fingertip.x - (bA.x + bA.width)), Math.max(bA.y - tipAda.fingertip.y, 0, tipAda.fingertip.y - (bA.y + bA.height)));
  check('illustrated hand docks beside the card', gA > 10 && gA < 45, gA.toFixed(1));
  const bare = { relaxed: { pivot: [0, 0], d: 'M0 0 H10' } };
  draw({ style: 'flat', parts: { hands: bare, head: { d: 'M0 0 H1', pivot: [0, 0], tip: [0, 0] }, torso: {} }, time: 1 }, 'degenerate parts');
  check('the dominant pose is reported', snap.pose === 'present' && after.pose === 'wave', `${snap.pose} ${after.pose}`);

  // A keyframed x walks the figure and turns it toward the motion.
  const fwd = SWDraw.character(new MockCtx(), Object.assign({}, env, { x: [[0, 0.1], [2, 0.8]], localTime: 1 }));
  const back = SWDraw.character(new MockCtx(), Object.assign({}, env, { x: [[0, 0.8], [2, 0.1]], localTime: 1 }));
  const still = SWDraw.character(new MockCtx(), Object.assign({}, env, { x: [[0, 0.5], [2, 0.5]], localTime: 1 }));
  check('keyframed x faces the direction of travel', fwd.facing === 1 && back.facing === -1 && still.facing === 1, `${fwd.facing} ${back.facing} ${still.facing}`);
  check('explicit facing wins over travel', SWDraw.character(new MockCtx(), Object.assign({}, env, { x: [[0, 0.8], [2, 0.1]], localTime: 1, facing: 1 })).facing === 1);
}

// Conversations: a character lip-syncs only its own words; speakerAt says
// who talks, holding briefly past a word's end.
{
  const w = [{ text: 'Merhaba', start: 0, end: 0.5, speaker: 'ada' }, { text: 'Selam', start: 1, end: 1.5, speaker: 'kaan' }];
  check('speakerAt finds the talker', SWDraw.speakerAt(w, 0.2) === 'ada' && SWDraw.speakerAt(w, 1.2) === 'kaan');
  check('speakerAt holds 0.3 s, then nobody', SWDraw.speakerAt(w, 0.7) === 'ada' && SWDraw.speakerAt(w, 0.9) === null && SWDraw.speakerAt(w, -1) === null);
  const mouthAt = (cast, t) => {
    let open = 0;
    const ctx2 = new MockCtx();
    SWDraw.character(ctx2, { style: 'flat', cast, castTable: { ada: {}, kaan: {} }, words: w, time: t });
    return SWDraw.viseme(w.filter(x => x.speaker === cast), t).open + open;
  };
  check('the listener stays quiet while the other speaks', mouthAt('kaan', 0.25) === 0 && mouthAt('ada', 0.25) > 0);
}

// Kits and conversations: a one-line cast member draws in every look; the
// plan reads gestures and the edit from the speakers; the studio draws any
// seat count in either orientation.
{
  const kit = SWDraw.kits.editorial;
  check('the editorial kit offers hair and beards', kit.hair.includes('long') && kit.beard.includes('full'), JSON.stringify(kit));
  const before = bad.length;
  for (const hair of kit.hair) for (const beard of ['none', 'full']) for (const pose of ['idle', 'explain', 'wave', 'point', 'think', 'hold', 'celebrate']) {
    const c = new MockCtx();
    try {
      const r = SWDraw.character(c, { kit: 'editorial', hair, beard, pose, time: 1.1, pointAt: pose === 'point' ? { x: 900, y: 200 } : null, W: 1080, H: 1920 });
      if (c.depth !== 0 || !(r && r.style === 'flat' && Number.isFinite(r.fingertip.x))) check(`kit ${hair}/${beard}/${pose}`, false, `depth ${c.depth}`);
    } catch (e) { check(`kit ${hair}/${beard}/${pose} throws`, false, String(e)); }
  }
  for (const outfit of kit.outfit) for (const hat of kit.hat) for (const age of kit.age) for (const shoes of kit.shoes) {
    const c = new MockCtx();
    try {
      const r = SWDraw.character(c, { kit: 'editorial', outfit, hat, age, shoes, beard: 'long', pose: 'walk', time: 0.7, W: 1080, H: 1920 });
      if (c.depth !== 0 || !Number.isFinite(r.fingertip.x)) check(`kit ${outfit}/${hat}/${age}/${shoes}`, false, c.depth);
    } catch (e) { check(`kit ${outfit}/${hat}/${age}/${shoes} throws`, false, String(e)); }
  }
  const adult = SWDraw.character(new MockCtx(), { kit: 'editorial', time: 1 }), child = SWDraw.character(new MockCtx(), { kit: 'editorial', age: 'child', time: 1 });
  check('a child is shorter', child.head.y > adult.head.y + 50, `${adult.head.y} ${child.head.y}`);
  check('the kit draws finite geometry', bad.length === before, bad.slice(before, before + 3).join('; '));

  const W2 = (speaker, text, start, end) => ({ speaker, text, start, end });
  const words = [
    W2('ada', 'Merhaba!', 0, 0.6),
    W2('kaan', 'Selam!', 0.5, 1.0),
    W2('ada', 'Bugün', 1.4, 1.8), W2('ada', 'uzun', 1.8, 2.3), W2('ada', 'bir', 2.3, 2.6), W2('ada', 'konu', 2.6, 3.2), W2('ada', 'var.', 3.2, 4.4),
    W2('kaan', 'Gerçekten', 4.6, 5.3), W2('kaan', 'öyle', 5.3, 5.9), W2('kaan', 'mi?', 5.9, 6.2),
    W2('ada', 'Aynen.', 6.4, 6.9),
    W2('kaan', 'O', 7.1, 7.4), W2('kaan', 'zaman', 7.4, 8.0), W2('kaan', 'anlatayım,', 8.0, 8.9), W2('kaan', 'dinleyin.', 8.9, 10.2)
  ];
  const plan = SWDraw.conversationPlan(words);
  check('plan: four speakers turns become lines', plan.lines.length === 6, plan.lines.length);
  check('plan: hello waves', plan.poses.kaan.some(k => k[1] === 'wave') && plan.poses.ada.some(k => k[1] === 'wave'));
  check('plan: agreement is a thumbs-up', plan.poses.ada.some(k => k[1] === 'thumbsUp'));
  check('plan: a short question looks surprised', plan.emotions.kaan.some(k => k[1] === 'surprised'));
  check('plan: long lines change gesture by clause', plan.poses.kaan.filter(k => k[1] === 'explain' || k[1] === 'present').length >= 2);
  check('plan: close-ups only on long lines', plan.shots.length === 2 && plan.shots.every(s => s.b - s.a >= 2.4), JSON.stringify(plan.shots));
  check('plan: cached per word list', SWDraw.conversationPlan(words) === plan);
  const auto = SWDraw.character(new MockCtx(), { kit: 'editorial', cast: 'kaan', castTable: { kaan: { kit: 'editorial' } }, words, time: 0.7, localTime: 0.7 });
  check('pose auto acts the plan', auto.pose === 'wave', auto.pose);

  const castTable = { ada: { kit: 'editorial', name: 'Ada' }, kaan: { kit: 'editorial', hair: 'short', name: 'Kaan' }, elif: { kit: 'editorial', hair: 'long' }, mert: { kit: 'editorial', hair: 'curly', beard: 'full' }, ece: { style: 'cartoon' }, can: {} };
  const ids = Object.keys(castTable);
  const b0 = bad.length;
  for (const [W, H] of [[1080, 1920], [1920, 1080]]) for (let n = 0; n <= 6; n++) for (const t of [0.2, 2.5, 6.6, 9.4]) {
    const c = new MockCtx();
    try {
      SWDraw.conversation(c, { W, H, time: t, words, castTable, seats: ids.slice(0, n).map(cast => ({ cast, role: 'GUEST' })), title: 'T', subtitle: 'S', liveLabel: 'LIVE' });
      if (c.depth !== 0) check(`conversation ${W}x${H}/${n} leaves save() open`, false, c.depth);
    } catch (e) { check(`conversation ${W}x${H}/${n} throws`, false, e && e.stack ? e.stack.split('\n').slice(0, 3).join(' | ') : String(e)); }
  }
  check('conversation draws finite geometry', bad.length === b0, bad.slice(b0, b0 + 3).join('; '));
  const tiles = (W, H, n) => { const c = new MockCtx(); SWDraw.conversation(c, { W, H, time: 0, words: [], castTable, seats: ids.slice(0, n).map(cast => ({ cast })) }); return c; };
  check('conversation tolerates junk seats', (() => { try { const c = new MockCtx(); SWDraw.conversation(c, { seats: [null, { cast: 5 }, {}], words: null }); return c.depth === 0; } catch (e) { return false; } })());
  tiles(1080, 1920, 4);
}

// Anatomy, as rules a figure drawing obeys, for every pose of the default
// (kit) character: bones keep their length, the elbow never folds onto
// itself, a relaxed arm hangs beside the ribcage with the elbow at the
// waist, a standing leg is straight with the foot on the ground, and a
// seated one has its knee over its ankle.
{
  const relaxedArms = { idle: ['l', 'r'], walk: [], present: ['l'], point: ['l'], wave: ['l'], thumbsup: ['l'] };
  const poses = ['idle', 'present', 'point', 'wave', 'celebrate', 'think', 'explain', 'shrug', 'thumbsUp', 'hold', 'walk'];
  const angleAt = (a, o, b) => {
    const u = [a.x - o.x, a.y - o.y], v = [b.x - o.x, b.y - o.y];
    return Math.acos(Math.max(-1, Math.min(1, (u[0] * v[0] + u[1] * v[1]) / (Math.hypot(...u) * Math.hypot(...v) || 1)))) * 180 / Math.PI;
  };
  for (const seated of [false, true]) for (const pose of poses) for (const t of [0.4, 1.7, 2.9]) {
    if (seated && pose === 'walk') continue;
    const r = SWDraw.character(new MockCtx(), { pose, seated, time: t, localTime: t, W: 1080, H: 1920 });
    const J = r.joints, tag = `${seated ? 'seated ' : ''}${pose}@${t}`;
    for (const side of ['l', 'r']) {
      const A = J.arms[side];
      const up = Math.hypot(A.elbow.x - A.shoulder.x, A.elbow.y - A.shoulder.y);
      const fore = Math.hypot(A.wrist.x - A.elbow.x, A.wrist.y - A.elbow.y);
      if (Math.abs(up - J.upper) > 0.5) check(`${tag}: ${side} upper arm keeps its length`, false, up.toFixed(1));
      if (fore > J.fore + 0.5 || fore < J.fore * 0.45) check(`${tag}: ${side} forearm length (foreshortened at most by half)`, false, fore.toFixed(1));
      const bend = angleAt(A.shoulder, A.elbow, A.wrist);
      if (bend < 25) check(`${tag}: ${side} elbow folds onto itself`, false, bend.toFixed(0) + '°');
      if ((relaxedArms[pose.toLowerCase()] || []).includes(side)) {
        const dy = A.elbow.y - A.shoulder.y;
        if (dy < J.upper * 0.85) check(`${tag}: ${side} relaxed elbow hangs to the waist`, false, dy.toFixed(1));
        if (Math.abs(A.elbow.x - J.chestX) < J.shW - 12) check(`${tag}: ${side} relaxed arm hangs beside the ribcage, not over it`, false, (A.elbow.x - J.chestX).toFixed(1));
      }
    }
    for (const L of J.legs) {
      /* Celebrating hops; walking lifts the feet. */
      if (Math.abs(L.ankle.y - J.ankleY) > 0.5 && pose !== 'walk' && pose !== 'celebrate') check(`${tag}: foot on the ground`, false, L.ankle.y.toFixed(1));
      if (seated) {
        if (Math.abs(L.knee.x - L.ankle.x) > 3 || L.knee.y >= L.ankle.y) check(`${tag}: seated knee over the ankle`, false, JSON.stringify(L));
      } else if (pose !== 'walk') {
        const hx = L.ankle.x - L.hip.x, hy = L.ankle.y - L.hip.y, hl = Math.hypot(hx, hy);
        const off = Math.abs((L.knee.x - L.hip.x) * hy - (L.knee.y - L.hip.y) * hx) / hl;
        if (off > 1.5) check(`${tag}: standing leg is straight`, false, off.toFixed(2));
      }
    }
  }
}

// Laughter is catching; listeners glance about; openings go to camera.
{
  const W2 = (speaker, text, start, end) => ({ speaker, text, start, end });
  const words = [W2('ada', 'Merhaba', 0, 0.5), W2('ada', 'herkese,', 0.5, 1.0), W2('ada', 'hoş', 1.0, 1.3), W2('ada', 'geldiniz!', 1.3, 2.8),
    W2('kaan', 'Hahaha,', 3.0, 3.8), W2('kaan', 'çok', 3.8, 4.2), W2('kaan', 'komik', 4.2, 5.0), W2('kaan', 'bu.', 5.0, 6.2)];
  const plan = SWDraw.conversationPlan(words);
  check('laughing speaker laughs', plan.emotions.kaan.some(k => k[1] === 'laugh'));
  check('laughter spreads to the listener', plan.emotions.ada.some(k => k[1] === 'laugh' && k[0] > 3));
  check('emotion tracks stay in time order', Object.values(plan.emotions).every(tr => tr.every((k, i) => i === 0 || tr[i - 1][0] <= k[0])));
  const heads = { ada: { x: 100, y: 100 }, kaan: { x: 900, y: 100 }, elif: { x: 500, y: 900 } };
  const look = (cast, t) => swAutoDirect({ cast, words, time: t, lookAt: 'speaker', seatHeads: heads }).lookAt;
  check('the opening line goes to the camera', look('ada', 1.0) === 'viewer', JSON.stringify(look('ada', 1.0)));
  check('a listener watches the speaker', JSON.stringify(look('elif', 4.5)) === JSON.stringify(heads.kaan) || JSON.stringify(look('elif', 4.5)) === JSON.stringify(heads.ada));
  let glances = 0;
  for (let t = 3.0; t < 6.2; t += 0.05) if (JSON.stringify(look('elif', t)) === JSON.stringify(heads.ada)) glances++;
  check('listeners only glance away briefly', glances < 40, glances);
}

// Stories: scenes start where they say, people walk in from off stage,
// come together for an action, and the whole stage draws in any frame and
// with junk scenes.
{
  const L = (speaker, text, start, end) => text.split(' ').map((t, i, a) => ({ id: speaker + start + i, speaker, text: t, start: start + (end - start) * i / a.length, end: start + (end - start) * (i + 1) / a.length }));
  const words = [].concat(L('narrator', 'Bir sabah parkta karşılaştılar.', 0, 3), L('ada', 'Merhaba Kaan!', 5, 6.5), L('kaan', 'Selam Ada.', 7, 8.5), L('narrator', 'Akşam oldu.', 10, 12), L('ada', 'Al bakalım.', 13, 14.5));
  const lines = SWDraw.conversationPlan(words).lines;
  const scenes = [
    { set: 'park', cast: [{ cast: 'ada', x: 0.3, enter: 'left' }, { cast: 'kaan', x: 0.7 }], actions: [{ line: 2, type: 'handshake', a: 'ada', b: 'kaan' }] },
    { startLine: 3, set: 'cafe', night: true, cast: [{ cast: 'ada', x: 0.3, exit: 'right' }, { cast: 'kaan', x: 0.7, seated: true }], actions: [{ line: 4, type: 'give', a: 'ada', b: 'kaan', prop: 'mug' }] }
  ];
  const turnWords = [{ speaker: 'n', turn: 0, text: 'Bir.', start: 0, end: 1 }, { speaker: 'n', turn: 1, text: 'İki.', start: 1.2, end: 2 }, { speaker: 'a', turn: 2, text: 'Üç.', start: 2.2, end: 3 }];
  check('story: line n is the n-th turn even when one speaker talks twice', SWDraw.conversationPlan(turnWords).lines.length === 3);
  const tl = SWDraw.storyScenes(scenes, lines, words, 16);
  check('story: two scenes, the second at its line', tl.length === 2 && tl[0].a === 0 && Math.abs(tl[1].a - (10 - 0.15)) < 1e-6 && tl[0].b === tl[1].a, JSON.stringify(tl.map(x => [x.a, x.b])));
  const W = 1920, sc = 1.0;
  const block = swStoryBlocking(scenes[0], 0, tl[0].b, W, sc, lines, words);
  const ada0 = swStoryAt(block.plans.ada, 0), adaHome = swStoryAt(block.plans.ada, 4);
  check('story: an entrance starts off stage and walks', ada0.x < 0 && swStoryAt(block.plans.ada, 0.6).walking > 0, JSON.stringify(ada0));
  const tShake = lines[2].start - 0.15;
  const pa = swStoryAt(block.plans.ada, tShake), pk = swStoryAt(block.plans.kaan, tShake);
  check('story: the pair stand together for a handshake', Math.abs(pk.x - pa.x) > 100 && Math.abs(pk.x - pa.x) < 220 && pa.walking < 0.05, `${pa.x} ${pk.x} ${pa.walking}`);
  check('story: before the action they stood where placed', Math.abs(adaHome.x - 0.3 * W) < 1, adaHome.x);
  const b2 = swStoryBlocking(scenes[1], tl[1].a, 16, W, sc, lines, words);
  check('story: an exit walks off before the scene ends', swStoryAt(b2.plans.ada, 15.95).x > W, swStoryAt(b2.plans.ada, 15.95).x);
  const castTable = { ada: { kit: 'editorial' }, kaan: { kit: 'editorial', hair: 'short', outfit: 'hoodie' } };
  scenes[0].crowd = { count: 7, walkers: 0.5, outfits: ['robe', 'dress'], hats: ['turban', 'fez', 'cap', 'none'] };
  scenes[0].effects = [{ type: 'rays', start: 0, duration: 4, x: 0.3, y: 0 }, { type: 'ink', line: 1, x: 0.5, y: 0.6, size: 0.3, layer: 'back' }];
  scenes[0].bubbles = true;
  const before = bad.length;
  for (const [Wd, Hd] of [[1080, 1920], [1920, 1080]]) for (let t = 0; t < 16; t += 0.37) {
    const c = new MockCtx();
    try {
      SWDraw.story(c, { W: Wd, H: Hd, time: t, words, castTable, scenes, duration: 16 });
      if (c.depth !== 0) check(`story ${Wd}x${Hd}@${t.toFixed(2)} leaves save() open`, false, c.depth);
    } catch (e) { check(`story ${Wd}x${Hd}@${t.toFixed(2)} throws`, false, e && e.stack ? e.stack.split('\n').slice(0, 3).join(' | ') : String(e)); }
  }
  check('story: finite geometry throughout', bad.length === before, bad.slice(before, before + 3).join('; '));
  for (const junk of [null, [], [null], [{ set: 'moon', cast: [null, { cast: 5 }, { cast: 'ghost' }], actions: [{ type: 'dance', a: 'ada' }, { type: 'hug', a: 'ada', b: 'nobody' }] }]]) {
    const c = new MockCtx();
    try { SWDraw.story(c, { W: 1080, H: 1920, time: 1, words, castTable, scenes: junk }); if (c.depth !== 0) check('story junk leaves save() open', false, JSON.stringify(junk)); }
    catch (e) { check('story tolerates junk scenes', false, JSON.stringify(junk) + ' ' + String(e)); }
  }
  /* Dropping and picking up: the thing lands where the dropper walked and
     stays; the picker reaches only after arriving next to it. */
  {
    const dw = [].concat(L('elif', 'Geç kaldım!', 0.5, 2), L('narrator', 'Defter düştü.', 2.5, 6), L('mert', 'Bu da ne?', 7, 9));
    const dl = SWDraw.conversationPlan(dw).lines;
    const sc1 = { set: 'street', cast: [{ cast: 'elif', x: 0.3, bag: true }], moves: [{ line: 1, cast: 'elif', x: 1.15 }], actions: [{ line: 1, offset: 1.2, type: 'drop', a: 'elif', prop: 'book' }] };
    const bl = swStoryBlocking(sc1, 0, 7, 1920, 1, dl, dw);
    const dropT = dl[1].start - 0.15 + 1.2;
    const it = bl.items[0];
    check('drop: the thing falls where she walks and stays', it && it.prop === 'book' && Math.abs(it.from - dropT) < 1e-6 && it.until === Infinity && Math.abs(it.x - (swStoryAt(bl.plans.elif, dropT).x + 34)) < 1, JSON.stringify(it));
    const sc2 = { set: 'street', items: [{ prop: 'book', x: 0.5 }], cast: [{ cast: 'mert', x: 0.8, enter: 'right' }], actions: [{ line: 2, type: 'pickup', a: 'mert', prop: 'book' }] };
    const b2 = swStoryBlocking(sc2, 6.5, 12, 1920, 1, dl, dw);
    const pk = b2.solo[0];
    const there = swStoryAt(b2.plans.mert, pk.t);
    check('pickup: the reach waits for the arrival', there.walking < 0.05 && Math.abs(there.x - (960 + 30)) < 1, JSON.stringify(there));
    check('pickup: the thing leaves the floor after the reach', Math.abs(b2.items[0].until - (pk.t + 0.55)) < 1e-6);
    const stand = SWDraw.character(new MockCtx(), { time: 1 }).joints, low = SWDraw.character(new MockCtx(), { time: 1, crouch: 1 }).joints;
    check('crouch: the hips drop and the feet stay on the floor', low.hipY - stand.hipY > 50 && low.legs.every(l => Math.abs(l.ankle.y - low.ankleY) < 0.5), `${stand.hipY} ${low.hipY}`);
    check('crouch: bones keep their length', low.legs.every(l => Math.abs(Math.hypot(l.knee.x - l.hip.x, l.knee.y - l.hip.y) - low.legLen) < 0.6));
    const c = new MockCtx(), b0 = bad.length;
    SWDraw.character(c, { bag: true, crouch: 0.6, time: 1 });
    SWDraw.character(c, { bag: '#335577', prop: 'book', time: 1 });
    check('bag and book draw cleanly', c.depth === 0 && bad.length === b0, bad.slice(b0, b0 + 2).join('; '));
  }
  for (const set of SWDraw.sets) for (const night of [false, true]) {
    const c = new MockCtx(), b0 = bad.length;
    SWDraw.set(c, set, { W: 1080, H: 1920, time: 3, night, camX: 40 });
    if (c.depth !== 0 || bad.length !== b0) check(`set ${set}${night ? ' night' : ''} draws cleanly`, false, bad.slice(b0, b0 + 2).join('; '));
  }
}

// Scenery from parts: every piece and theme, day and night, inside and
// out, draws cleanly; a described set gives the story its floor.
{
  const b0 = bad.length;
  for (const theme of SWDraw.sceneryThemes) for (const inside of [false, true]) for (const night of [false, true]) {
    const c = new MockCtx();
    const spec = { theme, inside, night, frame: true, pieces: SWDraw.sceneryPieces.map((part, i) => ({ part, x: (i + 0.5) / SWDraw.sceneryPieces.length, w: 0.12, h: 0.3, layer: ['far', 'mid', 'front'][i % 3] })) };
    try { const r = SWDraw.set(c, spec, { W: 1920, H: 1080, time: 2, camX: 30 }); if (c.depth !== 0 || !(r.floor > 0)) check(`scenery ${theme} ${inside} ${night}`, false, c.depth); }
    catch (e) { check(`scenery ${theme} throws`, false, String(e)); }
  }
  const c = new MockCtx();
  SWDraw.set(c, { pieces: [null, { part: 'nope' }, { part: 'dome', x: 'a', w: NaN }], theme: 'unknown', floor: 7 }, { W: 1080, H: 1920 });
  check('scenery draws finite geometry and tolerates junk', bad.length === b0 && c.depth === 0, bad.slice(b0, b0 + 3).join('; '));
  check('a described set has its floor', Math.abs(SWDraw.setFloor({ floor: 0.75 }, 1000) - 750) < 1e-9 && Math.abs(SWDraw.setFloor('park', 1000) - 820) < 1e-9);
}

// Furnishings: legs, shapes, colours, junk shape names, and standing one
// piece on another. Points are recorded from the canvas and from paths.
{
  const drawFront = pieces => {
    const pts = [], fills = [], rects = [], shape = [];
    const c = new MockCtx();
    const rec = (x, y) => { if (typeof x === 'number' && typeof y === 'number') pts.push([x, y]); };
    const saved = {};
    for (const op of ['moveTo', 'lineTo', 'quadraticCurveTo', 'bezierCurveTo']) {
      saved[op] = Path2D.prototype[op];
      Path2D.prototype[op] = function (...a) { for (let i = 0; i + 1 < a.length; i += 2) { rec(a[i], a[i + 1]); shape.push(a[i]); } };
      c[op] = (...a) => { for (let i = 0; i + 1 < a.length; i += 2) rec(a[i], a[i + 1]); };
    }
    c.roundRect = (x, y, w, h) => { rects.push([x, y, w, h]); rec(x, y); rec(x + w, y + h); };
    c.fill = () => fills.push(c.fillStyle);
    try { SWDraw.set(c, { inside: true, pieces }, { W: 1920, H: 1080, time: 1, layer: 'front' }); }
    finally { for (const op in saved) Path2D.prototype[op] = saved[op]; }
    return { pts, fills, rects, shape, depth: c.depth };
  };
  const front = p => Object.assign({ layer: 'front', x: 0.5 }, p);
  const legs = n => drawFront([front({ part: 'table', legs: n })]).rects.length;
  check('table: six legs are four more than two', legs(6) - legs(2) === 4, `${legs(2)} / ${legs(6)}`);
  check('table: legs clamp to 1..8', legs(40) === legs(8) && legs(-3) === legs(1));
  const span = sh => { const xs = drawFront([front({ part: 'vase', shape: sh, w: 0.1, h: 0.15 })]).shape; return Math.max(...xs) - Math.min(...xs); };
  check('vase: a fat vase is wider than a slim one', span('fat') > span('slim') * 1.2, `${span('fat')} vs ${span('slim')}`);
  check('vase: an unknown shape falls back to the classic one', span('nope') === span('classic'));
  const col = drawFront([front({ part: 'vase', color: '#123456', color2: '#654321', pattern: 'stripes' })]).fills;
  check('vase: its colours are used', col.includes('#123456') && col.includes('#654321'), col.join(' '));
  /* the front layer stands on H - (H - 0.8H) * 0.1; a table 0.2 high puts its top 216 px up */
  const base = 1080 - (1080 - 864) * 0.1, top = base - 0.2 * 1080;
  const alone = drawFront([front({ part: 'table', h: 0.2 })]).pts.length;
  const both = drawFront([{ part: 'vase', on: 'table' }, front({ part: 'table', h: 0.2, x: 0.3 })]);
  const vase = both.pts.slice(alone), low = Math.max(...vase.map(q => q[1])), xs = vase.map(q => q[0]);
  check('on: a vase stands on the table top', Math.abs(low - top) < 1.5, `${low} vs ${top}`);
  check('on: it stands where the table is', Math.abs((Math.min(...xs) + Math.max(...xs)) / 2 - 0.3 * 1920) < 2, (Math.min(...xs) + Math.max(...xs)) / 2);
  const idx = drawFront([front({ part: 'table', h: 0.2, x: 0.3 }), { part: 'bowl', on: 0 }]).pts.slice(alone);
  check('on: a piece index works too', Math.abs(Math.max(...idx.map(q => q[1])) - top) < 1.5);
  const b0 = bad.length;
  for (const part of ['table', 'chair', 'vase', 'plant', 'bowl', 'lantern', 'candle', 'chest', 'books', 'teapot', 'cup']) {
    for (const extra of [{}, { shape: 'round', legs: 1, back: false, kind: 'cactus', flowers: 7, count: 3, fruit: 9, cloth: '#fff', color2: '#000', legStyle: 'curved', pattern: 'dots' },
      { shape: 'tulip', kind: 'tree', back: 'high', facing: -1, flowerShape: 'round', legStyle: 'turned', pattern: 'zigzag', on: 'nothing', y: -0.1 }]) {
      const r = drawFront([front(Object.assign({ part }, extra))]);
      if (r.depth !== 0 || !r.pts.length) check(`furnishing ${part} ${JSON.stringify(extra)}`, false, r.depth);
    }
  }
  check('furnishings draw finite geometry', bad.length === b0, bad.slice(b0, b0 + 3).join('; '));
  const night = new MockCtx(); const seen = []; night.fill = () => seen.push(night.fillStyle);
  SWDraw.set(night, { inside: true, night: true, pieces: [front({ part: 'vase', color: '#ff0000', color2: '#00ff00' })] }, { W: 1920, H: 1080, layer: 'front' });
  check('furnishings: night dims their own colours', !seen.includes('#ff0000') && !seen.includes('#00ff00'), seen.join(' '));
}

// The object library: over a hundred things, every one drawn in every
// mode; its box stretches to w × h, colours and flip apply, wall things
// hang behind the rest and lights glow.
{
  check('objects: at least a hundred', SWDraw.objects.length >= 100, SWDraw.objects.length);
  check('objects: every one is a scenery piece', SWDraw.objects.every(n => SWDraw.sceneryPieces.includes(n)));
  const b0 = bad.length;
  for (const name of SWDraw.objects) {
    const d = SW_OBJECTS[name];
    const tokens = new Set(['c', 'cd', 'cl', 'c2', 'c2d', 'c2l', 'wood', 'woodd', 'woodl', 'leaf', 'leafd', 'metal', 'metald', 'ink', 'dark', 'white', 'cream', 'parchment', 'parchmentd', 'glass', 'mirror', 'sky', 'sun', 'gold', 'red', 'blue', 'brown', 'skin', 'wax', 'stone', 'coal', 'water', 'straw', 'sack', 'shade', 'hi', 'fire', 'flame', 'glow', 'screen']);
    const unknown = d.layers.find(L => !tokens.has(L[1]));
    if (unknown) check(`object ${name}: known colour tokens`, false, unknown[1]);
    if (!(d.s[0] > 0 && d.s[1] > 0)) check(`object ${name}: has a size`, false, d.s);
    for (const [night, inside, flip] of [[false, true, false], [true, false, true], [true, true, false]]) {
      const c = new MockCtx(); let fills = 0; c.fill = () => fills++; c.stroke = () => fills++;
      SWDraw.set(c, { inside, night, pieces: [{ part: name, x: 0.5, layer: 'front', flip, color: '#123456' }] }, { W: 1920, H: 1080, time: 1, layer: 'front' });
      if (c.depth !== 0 || !fills) { check(`object ${name} draws`, false, `${c.depth} / ${fills}`); break; }
    }
  }
  check('objects draw finite geometry', bad.length === b0, bad.slice(b0, b0 + 3).join('; '));
  /* the box maps to the piece: scale = w px / box width */
  const scaleOf = p => { const c = new MockCtx(), sc = []; c.scale = (x, y) => sc.push([x, y]); c.translate = (x, y) => sc.push(['t', x, y]);
    SWDraw.set(c, { inside: true, pieces: [Object.assign({ part: 'jar', x: 0.5, layer: 'front' }, p)] }, { W: 1920, H: 1080, layer: 'front' }); return sc; };
  const plain = scaleOf({}).find(v => v[0] !== 't'), fat = scaleOf({ w: 0.1 }).find(v => v[0] !== 't');
  check('objects: the default size draws the box 1:1 per thousandth of the short side', Math.abs(plain[0] - 1.08) < 1e-9 && Math.abs(plain[1] - 1.08) < 1e-9, plain);
  check('objects: a wider w makes it fatter, not taller', Math.abs(fat[0] - 2.16) < 1e-9 && Math.abs(fat[1] - 1.08) < 1e-9, fat);
  const flipped = scaleOf({ flip: true }).find(v => v[0] !== 't');
  check('objects: flip mirrors', flipped[0] < 0 && flipped[1] > 0, flipped);
  const fillsOf = (p, o) => { const c = new MockCtx(), f = []; c.fill = () => f.push(c.fillStyle);
    SWDraw.set(c, Object.assign({ inside: true, pieces: [Object.assign({ x: 0.5, layer: 'front' }, p)] }, o), { W: 1920, H: 1080, layer: 'front' }); return f; };
  check('objects: color and color2 tint them', fillsOf({ part: 'drum', color: '#123456', color2: '#654321' }).includes('#123456') && fillsOf({ part: 'drum', color2: '#654321' }).includes('#654321'));
  /* hanging things take top, and stand on the back wall unless placed */
  const ys = []; const hc = new MockCtx(); hc.translate = (x, y) => ys.push(y);
  SWDraw.set(hc, { inside: true, pieces: [{ part: 'picture', x: 0.5, top: 0.1 }] }, { W: 1920, H: 1080, layer: 'back' });
  check('objects: a picture hangs from its top and on the back wall', ys.some(y => Math.abs(y - 108) < 1e-6), ys.join(' '));
  const none = new MockCtx(); let nf = 0; none.fill = () => nf++;
  SWDraw.set(none, { inside: true, pieces: [{ part: 'picture', x: 0.5 }] }, { W: 1920, H: 1080, layer: 'front' });
  check('objects: wall things are not in the front layer', nf === 0, nf);
  let grads = 0; const gl = new MockCtx(); gl.createRadialGradient = () => { grads++; return { addColorStop() {} }; };
  SWDraw.set(gl, { inside: true, night: true, pieces: [{ part: 'lamppost', x: 0.5, layer: 'front' }] }, { W: 1920, H: 1080, layer: 'front' });
  check('objects: a lamp post glows', grads === 1, grads);
}

// Effects draw cleanly with junk, and ink grows with its progress.
{
  const b0 = bad.length;
  for (const type of ['rays', 'glow', 'dust', 'sparkle', 'ink']) for (const o of [{}, { x: 'a', r: NaN, count: 1e9, time: -3 }, { x: 500, y: 300, size: 300, progress: 0.5, count: 30, time: 2.5 }]) {
    const c = new MockCtx();
    try { SWDraw.fx[type](c, o); if (c.depth !== 0) check(`fx ${type} leaves save() open`, false, c.depth); }
    catch (e) { check(`fx ${type} throws`, false, String(e)); }
  }
  check('fx draw finite geometry', bad.length === b0, bad.slice(b0, b0 + 3).join('; '));
  const strokes = p => { let n = 0; const c = new MockCtx(); c.stroke = () => { n++; }; SWDraw.fx.ink(c, { x: 0, y: 0, size: 200, progress: p, seed: 4 }); return n; };
  check('ink grows: more branches as progress rises', strokes(0) === 0 && strokes(0.3) < strokes(0.7) && strokes(0.7) < strokes(1), [strokes(0.3), strokes(0.7), strokes(1)].join(' '));
}

// Word-stress beats: on at a word's start, off 0.4 s later, stronger when
// emphasised.
{
  const w = [{ text: 'a', start: 0, end: 0.3 }, { text: 'important', start: 1, end: 1.5 }, { text: 'NOW', start: 2, end: 2.3 }, { text: 'now', start: 3, end: 3.3 }];
  check('beat peaks mid-rise of a word', swBeat(w, 1.2) > 0.9, swBeat(w, 1.2));
  check('beat is silent between words', swBeat(w, 1.5) === 0 && swBeat(w, -1) === 0);
  check('short words beat softly', swBeat(w, 0.2) < 0.35, swBeat(w, 0.2));
  check('ALL CAPS beats harder', swBeat(w, 2.2) > swBeat(w, 3.2) * 1.4, `${swBeat(w, 2.2)} vs ${swBeat(w, 3.2)}`);
  check('beat tolerates junk', swBeat(null, 1) === 0 && swBeat([null, {}], 1) === 0);
}

// svgLayers survives malformed layers without leaking canvas state.
{
  const c = new MockCtx(), before = bad.length;
  const layers = [
    null, {}, { d: '' }, { d: 'garbage' }, { d: 'M0 0 L' }, { d: 'M0 0 A0 0 0 0 0 10 10', stroke: '#fff' },
    { d: 'M0 0 L10 10', trimStart: 0.6, trimEnd: 0.4, stroke: '#fff' },
    { d: 'M0 0 H10 V10 Z', morphTo: 'M0 0', morph: 0.5, fill: '#f00' },
    { d: 'M0 0 H10', transform: { rotate: 'x', scale: NaN, x: null }, opacity: [[0, 0], [1, 1]], stroke: '#0f0', lineWidth: NaN },
    { layers: [{ d: 'M0 0 H10', stroke: '#fff', dash: [4, 'x'] }], opacity: 0.5 },
    { d: 'M0 0 H10 V10 Z', gradient: { type: 'radial', stops: [] }, shadow: { blur: NaN } }
  ];
  try {
    SWDraw.svgLayers(c, layers, { viewBox: [0, 0, 0, 0], box: { x: 0, y: 0, width: 100, height: 100 }, W: 1080, H: 1920, localTime: 0.5 });
    SWDraw.svgLayers(c, layers, { viewBox: 'nonsense', W: 1080, H: 1920 });
    SWDraw.svgLayers(c, 'not an array', {});
    check('svgLayers balances save/restore', c.depth === 0, c.depth);
    check('svgLayers draws no non-finite geometry', bad.length === before, bad.slice(before, before + 3).join('; '));
  } catch (e) {
    check('svgLayers tolerates malformed layers', false, e && e.stack ? e.stack.split('\n').slice(0, 3).join(' | ') : String(e));
  }
}

// Profile view: every look and pose draws cleanly side-on; standing legs
// are straight with the feet on the floor, a walk bends the knees forward,
// elbows never fold back behind the body; stories turn people side-on when
// asked ('auto': while walking or acting together) and embrace face to face.
{
  const b0 = bad.length;
  const looks = [{}, { hair: 'long', outfit: 'dress' }, { hair: 'bald', beard: 'long', hat: 'turban', outfit: 'robe', age: 'elder' },
    { hair: 'hijab', outfit: 'robe' }, { hair: 'curly', outfit: 'hoodie', bag: true }, { hair: 'bun', outfit: 'tshirt', age: 'child', prop: 'book' },
    { hair: 'short', hat: 'fez', glasses: true, shoes: 'boot' }, { hair: 'bob', hat: 'cap', beard: 'full', shoes: 'slipper' }];
  const poses = Object.keys(SW_SIDE_POSES);
  let legsOk = true, kneesOk = true, elbowsOk = true, views = true, legD = '', kneeD = '', elbowD = '';
  for (const look of looks) for (const pose of poses) for (const facing of [1, -1]) for (const extra of [{}, { seated: true }, { crouch: 0.8 }, { walkAmount: 1 }]) {
    const c = new MockCtx();
    try {
      const r = SWDraw.character(c, Object.assign({ view: 'side', x: 500, y: 600, scale: 1.2, time: 1.3, W: 1080, H: 1920, facing, pose, emotion: 'happy', words: [{ text: 'hey', start: 1, end: 1.6 }] }, look, extra));
      if (c.depth !== 0) check(`profile ${pose} leaves save() open`, false, c.depth);
      if (!r || r.view !== 'side') views = false;
      const J = r.joints;
      if (!extra.seated && !extra.crouch && !extra.walkAmount && pose !== 'walk') {
        for (const L of J.legs) {
          if (Math.abs(L.ankle.y - J.ankleY) > 1e-6) { legsOk = false; legD = `${pose} ankle ${L.ankle.y}`; }
          const cross = (L.knee.x - L.hip.x) * (L.ankle.y - L.hip.y) - (L.knee.y - L.hip.y) * (L.ankle.x - L.hip.x);
          if (Math.abs(cross) > 1e-3 * Math.hypot(L.ankle.x - L.hip.x, L.ankle.y - L.hip.y) ** 2) { legsOk = false; legD = `${pose} bent standing leg`; }
        }
      }
      if (extra.walkAmount || extra.crouch) for (const L of J.legs) {
        const mid = (L.hip.x + L.ankle.x) / 2;
        if (L.knee.x < mid - 1e-6) { kneesOk = false; kneeD = `${pose} knee back`; }
      }
      for (const k of ['r', 'l']) {
        /* the elbow sits behind the shoulder-to-wrist line: the forearm
           folds forward, never back */
        const A = J.arms[k];
        if (!A) continue;
        const vx = A.wrist.x - A.shoulder.x, vy = A.wrist.y - A.shoulder.y, jx = A.elbow.x - A.shoulder.x, jy = A.elbow.y - A.shoulder.y;
        if (vx * jy - vy * jx < -1e-6 * (vx * vx + vy * vy)) { elbowsOk = false; elbowD = `${pose} ${k} ${JSON.stringify(extra)} elbow folds back`; }
      }
    } catch (e) { check(`profile ${pose} throws`, false, e && e.stack ? e.stack.split('\n').slice(0, 3).join(' | ') : String(e)); }
  }
  check('profile: every look and pose draws finite geometry', bad.length === b0, bad.slice(b0, b0 + 3).join('; '));
  check('profile: the side view answers for itself', views);
  check('profile: standing legs are straight, feet on the floor', legsOk, legD);
  check('profile: knees bend forward in a walk or a crouch', kneesOk, kneeD);
  check('profile: elbows point back, forearms fold forward', elbowsOk, elbowD);
  const c = new MockCtx();
  const adult = SWDraw.character(c, { view: 'side', x: 0, y: 0, scale: 1, W: 1080, H: 1920 });
  const kid = SWDraw.character(c, { view: 'side', x: 0, y: 0, scale: 1, W: 1080, H: 1920, age: 'child' });
  check('profile: a child is shorter, feet on the same floor', kid.head.y > adult.head.y + 30, `${kid.head.y} ${adult.head.y}`);
  const right = SWDraw.character(c, { view: 'side', x: 500, y: 0, W: 1080, H: 1920, facing: 1 }), left = SWDraw.character(c, { view: 'side', x: 500, y: 0, W: 1080, H: 1920, facing: -1 });
  check('profile: facing turns the figure', right.head.x > 500 && left.head.x < 500 && Math.abs((right.head.x - 500) + (left.head.x - 500)) < 1e-6);

  const L = (speaker, text, start, end) => text.split(' ').map((t, i, a) => ({ id: speaker + start + i, speaker, text: t, start: start + (end - start) * i / a.length, end: start + (end - start) * (i + 1) / a.length }));
  const words = [].concat(L('a', 'Hello there old friend.', 0.5, 3), L('b', 'It has been so long!', 3.5, 6), L('a', 'Take this, it is yours.', 9, 11));
  const lines = SWDraw.conversationPlan(words).lines;
  const castTable = { a: { kit: 'editorial', outfit: 'robe', hat: 'turban', beard: 'long' }, b: { kit: 'editorial', hair: 'long', outfit: 'dress' } };
  const scene = view => ({ set: { theme: 'sand', pieces: [{ part: 'wall', x: 0.5 }] }, view, crowd: { count: 5, walkers: 1 },
    cast: [{ cast: 'a', x: 0.25, enter: 'left' }, { cast: 'b', x: 0.75 }],
    actions: [{ line: 1, type: 'hug', a: 'a', b: 'b' }, { line: 2, type: 'give', a: 'a', b: 'b', prop: 'book' }] });
  const hugT = lines[1].start;
  const gapOf = view => { const B = swStoryBlocking(Object.assign(scene(view), { cast: [{ cast: 'a', x: 0.25 }, { cast: 'b', x: 0.75 }] }), 0, 14, 1920, 1, lines, words); return Math.abs(swStoryAt(B.plans.a, hugT).x - swStoryAt(B.plans.b, hugT).x); };
    check('profile: an embrace closes in chest to chest (the front head hides the other face)', gapOf('side') < gapOf('front') && gapOf('side') < 40, `${gapOf('side')} ${gapOf('front')}`);
  const seen = [];
  const orig = SWDraw.character;
  SWDraw.character = (ctx, o) => { seen.push({ cast: o.cast, view: o.view, walk: o.walkAmount, hand: o.rightHand, t: o.time }); return orig(ctx, o); };
  const b1 = bad.length;
  try {
    for (const view of ['auto', 'side', 'front']) for (let t = 0; t < 14; t += 0.29) {
      const cc = new MockCtx();
      seen.length = 0;
      SWDraw.story(cc, { W: 1920, H: 1080, time: t, words, castTable, scenes: [scene(view)], duration: 14 });
      if (cc.depth !== 0) check(`profile story ${view}@${t.toFixed(2)} leaves save() open`, false, cc.depth);
      const cast = seen.filter(x => x.cast === 'a' || x.cast === 'b');
      if (view === 'side' && cast.some(x => x.view !== 'side')) check(`profile story: side keeps everyone side-on @${t.toFixed(2)}`, false);
      if (view === 'front' && seen.some(x => x.view === 'side')) check(`profile story: front draws nobody side-on @${t.toFixed(2)}`, false);
      if (view === 'auto') {
        for (const x of cast) if (x.walk > 0.05 && x.view !== 'side') check(`profile story: auto walks side-on @${t.toFixed(2)}`, false);
        if (t > 0.5 && t < 2.5 && seen.some(x => x.cast !== 'a' && x.cast !== 'b' && x.walk > 0.5 && x.view !== 'side')) check('profile story: crowd walkers turn side-on', false);
      }
      if (view === 'side' && Math.abs(t - (hugT + 0.6)) < 0.15) {
        const hands = cast.map(x => x.hand).filter(Boolean);
        check('profile story: both reach round the other in a face-to-face hug', hands.length === 2, JSON.stringify(cast));
      }
    }
    const cc = new MockCtx(); seen.length = 0;
    SWDraw.story(cc, { W: 1920, H: 1080, time: 1.2, words, castTable, scenes: [Object.assign(scene('auto'), { actions: [] })], duration: 14 });
    check('profile story: auto stands still facing front', seen.filter(x => x.cast === 'b').every(x => x.view !== 'side'));
  } catch (e) { check('profile story throws', false, e && e.stack ? e.stack.split('\n').slice(0, 3).join(' | ') : String(e)); }
  SWDraw.character = orig;
  check('profile story: finite geometry throughout', bad.length === b1, bad.slice(b1, b1 + 3).join('; '));
}

// The spring follower is smooth in time: a camera easing to a new shot
// moves one way only, with no frame-to-frame wobble (its sample grid must
// not slide with the frame time).
{
  const step = t => (t < 1 ? 0 : 1000);
  let back = 0, rough = 0, prev = null, prevD = null;
  for (let f = 0; f <= 120; f++) {
    const x = SWDraw.follow(step, f / 30, { freq: 0.9, damping: 1, window: 2.4, steps: 48 });
    if (prev != null) {
      const d = x - prev;
      if (d < -1e-6) back++;
      if (prevD != null) rough = Math.max(rough, Math.abs(d - prevD));
      prevD = d;
    }
    prev = x;
  }
  check('follow: a step is approached one way only', back === 0, back);
  check('follow: no frame-to-frame wobble', rough < 45, rough.toFixed(2));
}

// The story camera eases between shots without jitter: within a scene its
// frame-to-frame motion changes gently (no back-and-forth shake).
{
  const L = (speaker, text, start, end) => text.split(' ').map((t, i, a) => ({ id: speaker + start + i, speaker, text: t, start: start + (end - start) * i / a.length, end: start + (end - start) * (i + 1) / a.length }));
  const words = [].concat(L('a', 'This is a long line that earns a close shot for sure.', 0.5, 5), L('b', 'And this one answers it at length as well, slowly.', 5.5, 10));
  const castTable = { a: { kit: 'editorial' }, b: { kit: 'editorial', hair: 'long' } };
  const scenes = [{ set: 'park', cast: [{ cast: 'a', x: 0.3 }, { cast: 'b', x: 0.7 }] }];
  let prev = null, prevD = null, worst = 0, flips = 0;
  for (let f = 0; f < 330; f++) {
    const r = SWDraw.story(new MockCtx(), { W: 1920, H: 1080, time: f / 30, words, castTable, scenes, duration: 11 });
    const x = r.camera.x, z = r.camera.zoom;
    if (prev) {
      const d = x - prev.x;
      if (prevD != null) { worst = Math.max(worst, Math.abs(d - prevD)); if (Math.abs(d) > 0.05 && Math.abs(prevD) > 0.05 && Math.sign(d) !== Math.sign(prevD)) flips++; }
      prevD = d;
    }
    prev = { x, z };
  }
  check('story camera: no frame-to-frame shake', flips <= 2 && worst < 40, `flips ${flips}, jerk ${worst.toFixed(2)}`);
}

// Walks are booked in story order: an exit written for a later line must
// not push an earlier handshake's approach after it (the two would greet
// from across the set).
{
  const L = (speaker, text, start, end) => text.split(' ').map((t, i, a) => ({ id: speaker + start + i, speaker, text: t, start: start + (end - start) * i / a.length, end: start + (end - start) * (i + 1) / a.length }));
  const words = [].concat(L('a', 'Hello there.', 0.5, 2), L('b', 'Welcome, welcome.', 3, 5), L('a', 'Let us go.', 8, 10));
  const lines = SWDraw.conversationPlan(words).lines;
  for (const view of ['front', 'auto']) {
    const sc = { set: 'park', view, cast: [{ cast: 'a', x: 0.25 }, { cast: 'b', x: 0.75 }],
      moves: [{ line: 2, cast: 'a', x: 1.2 }, { line: 2, cast: 'b', x: 1.2 }],
      actions: [{ line: 1, offset: 1, type: 'handshake', a: 'a', b: 'b' }] };
    const B = swStoryBlocking(sc, 0, 12, 1920, 1.6, lines, words, undefined);
    const t = lines[1].start + 1, pa = swStoryAt(B.plans.a, t), pb = swStoryAt(B.plans.b, t);
    const gap = Math.abs(pa.x - pb.x);
    const armsLength = k => 1.6 * 2 * (SW_SHOULDER.out + k * SW_SHOULDER.arm);
    check(`story ${view}: a handshake happens at arm's length despite a later exit`, gap > armsLength(0.6) && gap < armsLength(1) && pa.walking < 0.05 && pb.walking < 0.05, gap.toFixed(0));
  }
}

// Crowds keep perspective: an extra standing further back (feet higher up
// the floor) is smaller, and one in front is never smaller than one behind.
{
  const seen = [];
  const orig = SWDraw.character;
  SWDraw.character = (ctx, o) => { seen.push(o); return orig(ctx, o); };
  try {
    SWDraw.story(new MockCtx(), { W: 1920, H: 1080, time: 1, words: [], castTable: { a: { kit: 'editorial' } }, duration: 5,
      scenes: [{ set: 'street', crowd: { count: 14, walkers: 0.3, seed: 5 }, cast: [{ cast: 'a', x: 0.5 }] }] });
  } finally { SWDraw.character = orig; }
  const extras = seen.filter(o => !o.cast).map(o => ({ feet: o.y + 170 * o.scale, k: o.scale })).sort((p, q) => p.feet - q.feet);
  const cast = seen.find(o => o.cast === 'a');
  const ordered = extras.every((e, i) => i === 0 || e.k >= extras[i - 1].k - 1e-9);
  const behind = extras.every(e => e.feet <= cast.y + 170 * cast.scale + 1e-6);
  check('crowd: further back is smaller, in order', extras.length === 14 && ordered && behind, JSON.stringify(extras.slice(0, 3)));
  check('crowd: the nearest extras are near the cast\'s size', extras[extras.length - 1].k > 0.85 * cast.scale, `${extras[extras.length - 1].k} vs ${cast.scale}`);
}

// Crowds dress by custom: a headscarf only on a woman, and women in
// dresses; a fez is red felt.
{
  const seen = [];
  const orig = SWDraw.character;
  SWDraw.character = (ctx, o) => { seen.push(o); return orig(ctx, o); };
  try {
    for (const seed of [1, 2, 3, 4, 5, 6]) SWDraw.story(new MockCtx(), { W: 1920, H: 1080, time: 1, words: [], castTable: {}, duration: 5,
      scenes: [{ set: 'street', crowd: { count: 20, seed, outfits: ['robe', 'tshirt', 'blazer'], hats: ['turban', 'fez', 'cap', 'none'] } }] });
  } finally { SWDraw.character = orig; }
  const scarves = seen.filter(o => o.hair === 'hijab');
  check('crowd: a headscarf is worn only with a dress, never with a beard', scarves.length > 0 && scarves.every(o => o.outfit === 'dress' && (o.beard === 'none' || !o.beard) && (o.hat === 'none' || !o.hat)), JSON.stringify(scarves.find(o => o.outfit !== 'dress')));
  check('crowd: dresses only on women (no beard, no hat)', seen.filter(o => o.outfit === 'dress').every(o => (o.beard === 'none' || !o.beard) && (o.hat === 'none' || !o.hat)));
  const reds = seen.filter(o => o.hat === 'fez').map(o => (String(o.hatColor).match(/\d+/g) || []).map(Number));
  check('crowd: a fez is red', reds.length > 0 && reds.every(c => c.length === 3 && c[0] > c[1] + 60 && c[0] > c[2] + 60), JSON.stringify(reds.slice(0, 3)));
}

// (kit) under a fez or a cap no hair shows above or around the rim, only
// below it: every hair point left inside the clip sits under the hat's
// lower edge, and some hair still shows at the sides.
{
  const inside = (pts, x, y) => {
    let c = false;
    for (let i = 0, j = pts.length - 1; i < pts.length; j = i++) {
      const [xi, yi] = pts[i], [xj, yj] = pts[j];
      if ((yi > y) !== (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi) c = !c;
    }
    return c;
  };
  for (const hat of ['fez', 'cap']) {
    const sil = swParsePath(SW_KIT_HATS[hat][0].d)[0].pts;
    const xs = sil.map(p => p[0]), x0 = Math.min(...xs), x1 = Math.max(...xs);
    const bottom = x => Math.max(...sil.filter(p => Math.abs(p[0] - Math.max(x0, Math.min(x1, x))) <= 2).map(p => p[1]));
    for (const hair of ['curly', 'short', 'bob', 'long', 'bun']) {
      const parts = swKitParts({ hair, hat, age: 'child' });
      let shown = 0, above = null;
      for (const key of ['hairBack', 'hairFront']) {
        if (!parts[key]) continue;
        for (const g of parts[key].layers) {
          if (typeof g.clip !== 'string') { above = `${key} layer not clipped`; continue; }
          const clip = swParsePath(g.clip)[0].pts;
          for (const L of g.layers) {
            if (!L.d) continue;
            for (const sp of swParsePath(L.d)) for (let k = 0; k < sp.pts.length; k++) {
              const [a, b] = [sp.pts[k], sp.pts[(k + 1) % sp.pts.length]];
              for (const t of [0, 0.25, 0.5, 0.75]) {
                const x = a[0] + (b[0] - a[0]) * t, y = a[1] + (b[1] - a[1]) * t;
                if (!inside(clip, x, y)) continue;
                shown++;
                if (y < bottom(x) - 0.5 && !above) above = `${key} (${x.toFixed(1)}, ${y.toFixed(1)}) above the rim at ${bottom(x).toFixed(1)}`;
              }
            }
          }
        }
      }
      check(`kit: ${hair} hair under a ${hat} shows only below the rim`, !above, above);
      check(`kit: ${hair} hair under a ${hat} still shows at the sides`, shown > 0, shown);
    }
  }
  const bare = swKitParts({ hair: 'curly', age: 'child' });
  check('kit: hair without a hat is not clipped', bare.hairFront.layers.every(L => !L.clip));
  const scarf = swKitParts({ hair: 'hijab', hat: 'cap' });
  check('kit: a headscarf is not cut by a hat rim', scarf.hairFront.layers.every(L => !L.clip));
  let clips = 0;
  const c = new MockCtx(); c.clip = () => { clips++; };
  SWDraw.character(c, { kit: 'editorial', hair: 'curly', hat: 'cap', age: 'child', time: 1, W: 1080, H: 1920 });
  check('kit: a capped head draws its hair through a clip', clips > 0, clips);
  // the fez's rim arches up: the forehead under it stays clear (no strip of
  // fringe under the rim), the hair shows at the temples
  const fezClip = swParsePath(swKitParts({ hair: 'curly', hat: 'fez' }).hairFront.layers[0].clip)[0].pts;
  check('kit: under a fez the forehead middle is clear of hair', !inside(fezClip, 0, -16) && inside(fezClip, 0, -12));
  // profile: under a fez or a cap the hair is clipped too and curly hair is
  // a patch at the nape, not big curls around the hat
  for (const hat of ['fez', 'cap']) for (const hair of ['curly', 'short', 'bob', 'long', 'bun']) {
    let cl = 0, big = 0;
    const c2 = new MockCtx(); c2.clip = () => { cl++; };
    c2.arc = (x, y, r) => { if (r >= 5) big++; };
    const plain = new MockCtx(); let plainBig = 0, plainCl = 0; plain.arc = (x, y, r) => { if (r >= 5) plainBig++; }; plain.clip = () => { plainCl++; };
    SWDraw.character(c2, { kit: 'editorial', view: 'side', hair, hat, age: 'child', time: 1, W: 1080, H: 1920 });
    SWDraw.character(plain, { kit: 'editorial', view: 'side', hair, age: 'child', time: 1, W: 1080, H: 1920 });
    check(`profile: ${hair} hair under a ${hat} is clipped to the rim`, cl > plainCl, `${cl} clips, ${plainCl} bare`);
    if (hair === 'curly') check(`profile: no big curls around a ${hat}`, big === 0 && plainBig > 0, `${big} under the hat, ${plainBig} bare`);
  }
  // profile: the cap comes forward over the forehead (which reaches x 24
  // at the brow), not stopping short of it
  {
    const c3 = new MockCtx(); let front = -Infinity;
    c3.bezierCurveTo = function (...a) { if (this.fillStyle === '#123456') front = Math.max(front, a[4]); };
    SWDraw.character(c3, { kit: 'editorial', view: 'side', hair: 'curly', hat: 'cap', hatColor: '#123456', age: 'child', time: 1, W: 1080, H: 1920 });
    check('profile: the cap covers the forehead', front >= 25, front);
  }
}

// Handing something over and shaking hands: the arms reach out at a
// comfortable length, the elbow open, never folded beside the body with the
// elbow flung out past the hand (as a hand-over from a grandfather to a
// child once was: elbows at 57° and 62°, half the arm's length).
{
  const rig = SWDraw.character(new MockCtx(), { kit: 'editorial', x: 500, y: 0, W: 1920, H: 1080, time: 0 }).joints;
  check('reach: the shoulder the stories plan with is the rig\'s', Math.abs(rig.arms.r.shoulder.x - SW_SHOULDER.out) < 1 && Math.abs(rig.ground - rig.arms.r.shoulder.y - SW_SHOULDER.up) < 1 && rig.upper + rig.fore === SW_SHOULDER.arm,
    JSON.stringify({ shoulder: rig.arms.r.shoulder, ground: rig.ground, arm: rig.upper + rig.fore }));
  const L = (speaker, text, start, end) => text.split(' ').map((t, i, a) => ({ id: speaker + start + i, speaker, text: t, start: start + (end - start) * i / a.length, end: start + (end - start) * (i + 1) / a.length }));
  const words = [].concat(L('n', 'They met at last.', 0.3, 2), L('g', 'This is for you.', 3, 5), L('k', 'Thank you!', 5.5, 6.5));
  const lines = SWDraw.conversationPlan(words).lines;
  const cases = [
    ['give, grandfather to child', { g: { kit: 'editorial', age: 'elder', beard: 'full' }, k: { kit: 'editorial', age: 'child', outfit: 'dress' } }, { line: 1, type: 'give', a: 'g', b: 'k', prop: 'book' }],
    ['handshake, two adults', { g: { kit: 'editorial' }, k: { kit: 'editorial', hair: 'long' } }, { line: 1, type: 'handshake', a: 'g', b: 'k' }]
  ];
  const deg = v => v * 180 / Math.PI;
  const orig = SWDraw.character;
  for (const [name, castTable, action] of cases) for (const [Wd, Hd] of [[1920, 1080], [1080, 1920]]) {
    const scenes = [{ set: 'room', cast: [{ cast: 'k', x: 0.3, prop: action.prop ? undefined : undefined }, { cast: 'g', x: 0.7, prop: action.prop }], actions: [action] }];
    const t = lines[1].start + 0.4;
    const got = [];
    SWDraw.character = (c, o) => { const r = orig(c, o); if (o && o.rightHand) got.push({ cast: o.cast, o, j: r.joints, s: r }); return r; };
    try { SWDraw.story(new MockCtx(), { W: Wd, H: Hd, time: t, words, castTable, scenes, duration: 8 }); } finally { SWDraw.character = orig; }
    check(`reach (${name}, ${Wd}x${Hd}): both reach`, got.length === 2, got.map(g => g.cast).join());
    const hands = [];
    for (const { cast, j, o } of got) {
      const a = j.arms.r, up = { x: a.elbow.x - a.shoulder.x, y: a.elbow.y - a.shoulder.y }, fo = { x: a.wrist.x - a.elbow.x, y: a.wrist.y - a.elbow.y };
      const elbow = 180 - deg(Math.acos((up.x * fo.x + up.y * fo.y) / Math.hypot(up.x, up.y) / Math.hypot(fo.x, fo.y)));
      const below = deg(Math.atan2(up.y, Math.abs(up.x)));
      const reach = Math.hypot(a.wrist.x - a.shoulder.x, a.wrist.y - a.shoulder.y) / (j.upper + j.fore);
      const flung = Math.sign(up.x) === Math.sign(a.wrist.x - a.shoulder.x) && Math.abs(up.x) > Math.abs(a.wrist.x - a.shoulder.x) + 2;
      check(`reach (${name}, ${Wd}x${Hd}): ${cast}'s elbow is open, the arm out, sloping down`,
        elbow >= 105 && reach >= 0.72 && below >= 5 && below <= 88 && !flung,
        `elbow ${elbow.toFixed(0)}°, reach ${(reach * 100).toFixed(0)}%, upper arm ${below.toFixed(0)}° below level, flung ${flung}`);
      hands.push(o.rightHand);
    }
    if (hands.length === 2) check(`reach (${name}, ${Wd}x${Hd}): the hands meet`, Math.abs(hands[0].x - hands[1].x) < 2 && Math.abs(hands[0].y - hands[1].y) < 24, JSON.stringify(hands));
  }
}

// Turning toward someone: the body narrows and comes round, the legs stay
// straight under the hips, and a story eases people round to whoever they
// talk with or act with — never a snap from one frame to the next.
{
  const look = { kit: 'editorial', age: 'elder', beard: 'full', glasses: true };
  const at = turn => SWDraw.character(new MockCtx(), Object.assign({ x: 500, y: 0, W: 1920, H: 1080, time: 1, turn }, look));
  const square = at(0), plain = SWDraw.character(new MockCtx(), Object.assign({ x: 500, y: 0, W: 1920, H: 1080, time: 1 }, look));
  check('turn: no turn is the square-on figure, unchanged', JSON.stringify(square.joints) === JSON.stringify(plain.joints));
  const span = r => r.joints.arms.r.shoulder.x - r.joints.arms.l.shoulder.x;
  let prev = square;
  for (const turn of [0.2, 0.4, 0.6, 0.7]) {
    const r = at(turn), j = r.joints;
    check(`turn ${turn}: the shoulders narrow, in order`, span(r) < span(prev) && span(r) > span(square) * 0.55 && j.arms.l.shoulder.x < j.arms.r.shoulder.x, `${span(r).toFixed(1)} after ${span(prev).toFixed(1)}`);
    check(`turn ${turn}: the head comes round toward the way it faces`, r.head.x > prev.head.x, `${r.head.x} ${prev.head.x}`);
    for (const leg of j.legs) {
      const len = Math.hypot(leg.knee.x - leg.hip.x, leg.knee.y - leg.hip.y) + Math.hypot(leg.ankle.x - leg.knee.x, leg.ankle.y - leg.knee.y);
      const straight = Math.hypot(leg.ankle.x - leg.hip.x, leg.ankle.y - leg.hip.y);
      check(`turn ${turn}: a standing leg stays straight, the foot under the hip`, Math.abs(len - straight) < 0.5 && Math.abs(leg.ankle.x - leg.hip.x) < 3, `${len.toFixed(1)} vs ${straight.toFixed(1)}, foot ${(leg.ankle.x - leg.hip.x).toFixed(1)} off`);
    }
    check(`turn ${turn}: the far leg (the way it faces) is the one behind`, j.legs[0].back && j.legs[0].hip.x > j.legs[1].hip.x);
    prev = r;
  }
  check('turn: past 0.7 it holds (the profile view takes over there)', JSON.stringify(at(0.95).joints) === JSON.stringify(at(0.7).joints));
  for (const pose of ['explain', 'shrug']) {
    const r = SWDraw.character(new MockCtx(), Object.assign({ x: 500, y: 0, W: 1920, H: 1080, time: 1, turn: 0.65, pose }, look));
    const al = r.joints.arms.l, ar = r.joints.arms.r;
    check(`turn 0.65 ${pose}: near arm comes forward toward +x instead of behind`, al.wrist.x > al.shoulder.x && ar.wrist.x > ar.shoulder.x, `${al.shoulder.x.toFixed(1)} -> ${al.wrist.x.toFixed(1)}`);
  }
  {
    const r = at(0.65), j = r.joints;
    const midHip = (j.legs[0].hip.x + j.legs[1].hip.x) / 2;
    const headLocalX = r.head.x - 500;
    const a = 0.65 * Math.PI / 2, across = Math.sqrt(Math.cos(a) ** 2 + 0.36 * Math.sin(a) ** 2);
    check('turn 0.65: head stays aligned over spine and near sleeve sits flush inside back',
      Math.abs(headLocalX - midHip) < 4 && (midHip - j.arms.l.shoulder.x + 9) <= j.shW * across + 0.5,
      `headOffset ${(headLocalX - midHip).toFixed(1)}, backEdge ${(midHip - j.arms.l.shoulder.x + 9).toFixed(1)} vs ${(j.shW * across).toFixed(1)}`);
  }
  for (const outfit of ['dress', 'robe']) for (const view of ['front', 'side']) {
    const a = 0.7 * Math.PI / 2, across = Math.sqrt(Math.cos(a) ** 2 + 0.36 * Math.sin(a) ** 2);
    const hemHalf = (outfit === 'robe' ? 38 : 44) * across;
    let maxOff = 0, rects = [];
    for (let t = 0; t < 1.5; t += 0.25) {
      const mc = new MockCtx();
      mc.rect = (...args) => rects.push(args);
      const r = SWDraw.character(mc, { kit: 'editorial', outfit, age: outfit === 'dress' ? 'child' : 'adult', view, turn: 0.7, pose: 'walk', walkAmount: 1, x: 500, y: 0, W: 1920, H: 1080, time: t });
      const midHip = (r.joints.legs[0].hip.x + r.joints.legs[1].hip.x) / 2;
      for (const leg of r.joints.legs) maxOff = Math.max(maxOff, Math.abs(leg.ankle.x - midHip));
    }
    check(`${outfit} (${view}) walk: ankles stay inside hem and upper legs are clipped to skirt`,
      (view === 'side' || maxOff <= hemHalf - 8) && rects.some(q => q[1] > 125 && q[1] < 160),
      `maxOff ${maxOff.toFixed(1)} vs hem ${(hemHalf - 8).toFixed(1)}, clips ${rects.length}`);
  }

  // In a story: who turns how far, and how fast.
  const L = (speaker, text, start, end) => text.split(' ').map((t, i, a) => ({ id: speaker + start + i, speaker, text: t, start: start + (end - start) * i / a.length, end: start + (end - start) * (i + 1) / a.length }));
  const words = [].concat(L('n', 'Two of them in a room.', 0.3, 2.3), L('g', 'Hello there, take it.', 3.5, 5.5), L('k', 'For me? Thank you!', 6.2, 7.6), L('n', 'And that was that.', 9.2, 10.8));
  const lines = SWDraw.conversationPlan(words).lines;
  const castTable = { g: { kit: 'editorial', age: 'elder' }, k: { kit: 'editorial', age: 'child' } };
  const scenes = [{ set: 'room', cast: [{ cast: 'k', x: 0.3 }, { cast: 'g', x: 0.7, prop: 'book' }], actions: [{ line: 2, type: 'give', a: 'g', b: 'k', prop: 'book' }] }];
  const orig = SWDraw.character;
  const turnsAt = t => {
    const got = {};
    SWDraw.character = (c, o) => { if (o && o.cast) got[o.cast] = o.turn; return orig(c, o); };
    try { SWDraw.story(new MockCtx(), { W: 1920, H: 1080, time: t, words, castTable, scenes, duration: 12 }); } finally { SWDraw.character = orig; }
    return got;
  };
  const narrating = turnsAt(1.9), talking = turnsAt(5.2), giving = turnsAt(lines[2].start + 0.6), after = turnsAt(10.6);
  check('story turn: square-ish to the room while the narrator talks', narrating.g < 0.2 && narrating.k < 0.2, JSON.stringify(narrating));
  check('story turn: turned firmly toward each other while talking', talking.g > 0.5 && talking.k > 0.5, JSON.stringify(talking));
  check('story turn: squared up to hand something over', giving.g > 0.55 && giving.k > 0.55, JSON.stringify(giving));
  check('story turn: back toward the room once it is over', after.g < 0.25 && after.k < 0.25, JSON.stringify(after));
  // Greeting another cast member in a story still looks at them, not at the camera.
  {
    const dir = {};
    SWDraw.character = (c, o) => { if (o && o.cast) dir[o.cast] = swAutoDirect(o).lookAt; return orig(c, o); };
    try { SWDraw.story(new MockCtx(), { W: 1920, H: 1080, time: 4.0, words, castTable, scenes, duration: 12 }); } finally { SWDraw.character = orig; }
    check('story lookAt: greeting someone in a story looks at them, not the viewer', dir.g && dir.g !== 'viewer' && dir.g.y > dir.k.y, JSON.stringify(dir));
  }
  {
    const scHug = [{ set: 'room', cast: [{ cast: 'k', x: 0.3 }, { cast: 'g', x: 0.7 }], actions: [{ at: 4, type: 'hug', a: 'k', b: 'g' }] }];
    const drawn = [];
    SWDraw.character = (c, o) => { const r = orig(c, o); if (o && o.cast) drawn.push({ cast: o.cast, o, r }); return r; };
    try { SWDraw.story(new MockCtx(), { W: 1920, H: 1080, time: 5.0, words, castTable, scenes: scHug, duration: 10 }); } finally { SWDraw.character = orig; }
    const dg = drawn.find(x => x.cast === 'g'), dk = drawn.find(x => x.cast === 'k');
    check('side hug: taller draws behind, both keep arms visible, elder hand rests on child shoulder and child hugs waist in front',
      drawn.map(x => x.cast).join() === 'g,k' && !dg.o.hideArm && !dk.o.hideArm && dg.o.rightHand.y > dk.r.head.y && dk.o.rightArmFront === true,
      JSON.stringify(drawn.map(x => ({ cast: x.cast, hide: x.o.hideArm, handY: x.o.rightHand?.y, front: x.o.rightArmFront, headY: x.r.head.y }))));
  }
  let worst = 0;
  for (let t = 0; t < 11; t += 1 / 30) {
    const a = turnsAt(t), b = turnsAt(t + 1 / 30);
    for (const id of ['g', 'k']) worst = Math.max(worst, Math.abs(b[id] - a[id]));
  }
  check('story turn: eased, never a snap between frames', worst < 0.05, worst.toFixed(3));
  // Three-person story: the middle character turns smoothly to face whichever side speaks.
  {
    const w3 = [].concat(L('a', 'Look over here.', 0.5, 2.5), L('c', 'No, look over here.', 4.5, 6.5));
    const ct3 = { a: { kit: 'editorial' }, b: { kit: 'editorial' }, c: { kit: 'editorial' } };
    const sc3 = [{ set: 'room', cast: [{ cast: 'a', x: 0.2 }, { cast: 'b', x: 0.5 }, { cast: 'c', x: 0.8 }] }];
    const faceB = t => {
      let f = 0;
      SWDraw.character = (c, o) => { if (o && o.cast === 'b') f = o.facing; return orig(c, o); };
      try { SWDraw.story(new MockCtx(), { W: 1920, H: 1080, time: t, words: w3, castTable: ct3, scenes: sc3, duration: 8 }); } finally { SWDraw.character = orig; }
      return f;
    };
    check('story 3-cast: middle character faces the left speaker then turns to the right speaker', faceB(2.0) === -1 && faceB(6.0) === 1, `${faceB(2.0)} -> ${faceB(6.0)}`);
  }
}

// The whole catalog through the shared chain, every module loaded as the
// pages load it: no id may throw, warn, paint NaN geometry or leave a save
// open, with default, typical or malformed params, in both orientations.
{
  const all = readdirSync(dir).filter(f => f.endsWith('.js')).sort().map(f => readFileSync(join(dir, f), 'utf8')).join('\n');
  const host = `const T = { accent: '#38BDF8', accent2: '#F59E0B', accentInk: '#04121F', ink: '#F8FAFC', paper: '#0B1220' };
function getImage(src) { if (globalThis.__asked) globalThis.__asked.push(src); return (globalThis.__imgs && globalThis.__imgs[src]) || null; }
function initialsOf(v) { return String(v || '').slice(0, 2).toUpperCase(); }
function hash01(n) { const v = Math.sin(n * 12.9898) * 43758.5453; return v - Math.floor(v); }
function pointOf(v, fx, fy) { return v && typeof v === 'object' && Number.isFinite(v.x) && Number.isFinite(v.y) ? { x: v.x, y: v.y } : { x: fx, y: fy }; }
`;
  const warns = [];
  const page = vm.createContext({ console: { log() {}, error() {}, warn: (...a) => warns.push(a.map(String).join(' ')) }, Math, Map, Set, Array, Object, String, Number, JSON, isFinite, isNaN, parseFloat, parseInt, Path2D, DOMMatrix, Uint8ClampedArray });
  vm.runInContext(host + all + '\n;globalThis.__page = { ids: Array.from(new Set([].concat(RENDERED_IDS, EXTRA_COMPONENT_IDS, SW_SCENE_IDS, SP_IDS))), draw: drawSharedComponents, sp: { spSpring, spNumber, spUpper, spWordTime, spAt, spBalance }, kit: SWDraw };', page);
  const { ids, draw, sp, kit } = page.__page;
  MockCtx.prototype.getTransform = function () { return new DOMMatrix(); };
  const paramSets = [
    {},
    { text: 'Hello world again', title: 'Title', subtitle: 'Sub', value: 42, label: 'L', items: [{ label: 'a', value: 3 }, { label: 'b', value: 7 }] },
    { position: { x: 0.2, y: 0.8 }, color: '#FF0000', size: 0, width: 0, height: 0, value: -5, max: 0, from: 0 },
    { text: '', items: [], position: 'bad', size: 'x', value: 'abc', from: 'abc', max: 'abc' },
    /* showpieces: their own data, word-locked, and malformed */
    { text: 'Yapay zekâ', kicker: '60 saniyede', subtitle: 'ne yapıyor?', at: 'w1', lines: [{ text: 'bir iki', at: 'w2', emphasis: true }, 'üç'],
      to: 5000000000, tags: ['GPT', { text: 'Claude' }], points: [{ lat: 41, lon: 29, label: 'İstanbul' }, { lat: 51, lon: 0 }], arcs: [[0, 1]],
      prompt: 'Token nedir?', answer: 'Token, metnin küçük parçalarıdır ve uzunkelimeler bölünür.', showTokens: true, answerAt: 'w2',
      stops: [{ x: 0.5, y: 0.3, zoom: 1.6, at: 'w2' }], highlight: { x: 0.1, y: 0.2, w: 0.5, h: 0.1, label: 'Burada' }, src: 'media/x.png',
      items: [{ label: 'içtim', value: 92, highlight: true }, { label: 'uçurdum', value: 1 }], device: 'laptop' },
    { lines: 'x', tags: [null, 5], points: 'x', arcs: [[9, 7]], stops: [null], to: 'x', at: 'nope', answer: null, items: [{ value: 'x' }] }
  ];
  const words = [{ id: 'w1', text: 'hello', start: 0, end: 1 }, { id: 'w2', text: 'world', start: 1, end: 2 }];
  const failedIds = new Set();
  for (const [W, H] of [[1080, 1920], [1920, 1080]]) for (const id of ids) for (const [k, params] of paramSets.entries()) for (const t of [0, 0.05, 1.3, 3]) {
    if (failedIds.has(id)) continue;
    const c = new MockCtx();
    bad.length = 0; warns.length = 0;
    try { draw(c, W, H, t, [{ id: 'c1', componentId: id, start: 0, end: 3, params: JSON.parse(JSON.stringify(params)) }], { words }); }
    catch (err) { warns.push(String(err)); }
    const why = warns[0] || bad[0] || (c.depth ? 'save() left open' : '');
    if (why) { failedIds.add(id); check(`catalog: ${id} draws cleanly (params ${k}, ${W}x${H}, t ${t})`, false, why.slice(0, 200)); }
  }
  check('catalog: every id was drawn', ids.length > 500, ids.length);
  // The showpieces' motion core: a spring starts at rest and settles at 1
  // with a small overshoot; numbers and capitals follow the language.
  {
    const curve = Array.from({ length: 301 }, (_, i) => sp.spSpring(i / 100, 180, 20));
    check('showpiece spring: at rest before release', sp.spSpring(0) === 0 && sp.spSpring(-1) === 0);
    check('showpiece spring: settles at 1', Math.abs(curve[300] - 1) < 1e-3, curve[300]);
    check('showpiece spring: overshoot under 6 %', Math.max(...curve) < 1.06, Math.max(...curve));
    check('showpiece numbers: Turkish grouping', sp.spNumber(5000000000, 'tr', 0) === '5.000.000.000', sp.spNumber(5000000000, 'tr', 0));
    check('showpiece capitals: Turkish dotted İ', sp.spUpper('istanbul ılık', 'tr') === 'İSTANBUL ILIK', sp.spUpper('istanbul ılık', 'tr'));
    check('showpiece timing: a word id resolves to when it is spoken', sp.spAt({ words }, { start: 0 }, 'w2', 0) === 1 && sp.spAt({ words }, { start: 4 }, 'nope', 0.5) === 4.5);
    check('toolkit: the motion core reaches code overlays without replacing sw.spring',
      typeof kit.stagger === 'function' && kit.number(1234567, 'tr') === '1.234.567' && kit.upper('iğne', 'tr') === 'İĞNE'
      && Math.abs(kit.spring(3) - 1) < 0.01 && kit.spring.toString().includes('freq'), kit.spring.toString().slice(0, 60));
    check('showpiece lines: two balanced lines', JSON.stringify(sp.spBalance('bir iki üç dört', 2)) === JSON.stringify(['bir iki', 'üç dört']));
  }
  // A code overlay's frame: word times, progress since a moment, and the
  // helpers a drawing leans on, called the way a film calls them.
  {
    const out = [], c = new MockCtx();
    const code = `params.out.push(sw.wordStart('w2'), sw.wordStart('gone'), sw.since(sw.wordStart('w2'), 2), sw.since(5, 1), sw.backOut(0), sw.backOut(1),
      sw.backOut(0.5) > 1, sw.hash(3) === sw.hash(3), sw.hash(3) >= 0 && sw.hash(3) < 1, sw.mix('#000000', sw.mix('#FFFFFF', '#FFFFFF', 0.3), 0.5), sw.easeOutCubic(0.4) === sw.easeOut(0.4));
      sw.text(ctx, 'Dünya', 540, 900, { size: 62, color: sw.theme.ink, align: 'left' }); sw.text(ctx, 'x', 0, 0);`;
    bad.length = 0; warns.length = 0;
    draw(c, 1080, 1920, 2, [{ id: 'c1', componentId: 'codeOverlay_check', start: 0, end: 3, params: { code, out } }], { words });
    check('frame helpers: the overlay ran cleanly', !warns.length && !bad.length && c.depth === 0, warns[0] || bad[0]);
    check('frame helpers: wordStart, since, backOut ends, hash, nested mix, easeOutCubic',
      JSON.stringify(out) === JSON.stringify([1, null, 0.5, 0, 0, 1, true, true, true, 'rgb(128,128,128)', true]), JSON.stringify(out));
  }
  // Footage in live playback: a frame the browser has not decoded yet must
  // show the last decoded one (it drew a black box, and the clip flashed),
  // and the next second of frames is asked for ahead of time.
  {
    const frames = Array.from({ length: 48 }, (_, i) => `media/k/f${i}.jpg`);
    page.__imgs = { 'media/k/f2.jpg': { naturalWidth: 544, naturalHeight: 960 } };
    page.__asked = [];
    const c = new MockCtx(), drawn = [], fills = [];
    c.drawImage = (img) => drawn.push(img);
    const fr = c.fillRect.bind(c);
    c.fillRect = (...a) => { fills.push(String(c.fillStyle)); return fr(...a); };
    draw(c, 1080, 1920, 5 / 24 + 0.001, [{ id: 'v', componentId: 'videoClip', start: 0, end: 2, params: { frames, fps: 24 } }], {});
    check('videoClip: an undecoded frame shows the last decoded one, not black',
      drawn.length === 1 && drawn[0] === page.__imgs['media/k/f2.jpg'] && !fills.includes('#000000'), `${drawn.length} drawn, fills ${fills}`);
    check('videoClip: the next second of frames is requested ahead', page.__asked.includes('media/k/f29.jpg'), page.__asked.slice(0, 5).join(' '));
    page.__imgs = null; page.__asked = null;
  }
  // An iris closes on the cut and opens after it: at the ends the aperture
  // is as big as the frame (the picture shows), at the middle it is shut.
  // It ran the other way, so every iris began and ended on a black frame.
  {
    const radius = at => {
      const c = new MockCtx(); let r = null;
      c.arc = (x, y, rr) => { if (r === null) r = rr; };
      draw(c, 1080, 1920, at, [{ id: 'i', componentId: 'transitionIris', start: 0, end: 1, params: {} }], {});
      return r;
    };
    const R = Math.hypot(540, 960);
    check('transitionIris: open at the ends, shut at the cut', radius(0.02) > R * 0.9 && radius(0.98) > R * 0.9 && radius(0.5) < 5,
      `${radius(0.02)} / ${radius(0.5)} / ${radius(0.98)}`);
  }
  // animate out: sink moves down, rise moves up
  for (const [out, down] of [['sink', true], ['rise', false]]) {
    const c = new MockCtx(), ys = [];
    c.translate = (x, y) => ys.push(y);
    draw(c, 1080, 1920, 2.9, [{ id: 'c1', componentId: 'circleShape', start: 0, end: 3, params: { animate: { out } } }], {});
    check(`animate out ${out} moves ${down ? 'down' : 'up'}`, ys.length && (down ? ys[0] > 960 : ys[0] < 960), ys.join(', '));
  }
}

if (failed) {
  console.error(`${failed} drawing check(s) failed`);
  process.exit(1);
}
console.log('drawing toolkit: all checks passed');

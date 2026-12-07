/* A place with depth: a ground that runs back to a horizon, things that
   stand on it at a distance, and a camera. Flat drawing put a figure "in
   front of" stairs; here the stairs are a run of treads going back or up,
   the figure stands on one, is as large as that distance makes it, casts a
   shadow on it, and is hidden by what stands nearer.

   The space has three directions, in the scene's own pixels as they are at
   the front line: x across (0 is the left edge), z back from the front
   line, y up from the ground. One point of view: the eye is `eye` pixels
   above the ground, `depth` pixels in front of the front line, and what is
   z back looks depth / (depth + z) as large.

     const s = sw.space(ctx, { horizon: 0.42, front: 0.86, depth: 900, camera: { x: 0, zoom: 1 }, light: -0.5, haze: '#9DB4C6' });
     s.sky(['#1B3550', '#E9A55B']);                      a backdrop to the horizon
     s.floor({ color: '#3A5568', lines: 8 });            the ground, declared as ground
     s.box({ x: 700, z: 300, w: 240, d: 200, h: 420, color: '#54748A' });
     const st = s.stairs({ x: 300, z: 200, width: 320, steps: 8, rise: 34, run: 60, dir: 'back', color: '#6B8598' });
     s.figure({ cast: 'keeper', ...st.step(3), scale: 1.6, pose: 'walk' });
     s.paint();                                          everything, far to near

   Everything but sky and floor waits for paint(), which draws far things
   first, so the order they are described in does not matter. */

function swSpace(ctx, o) {
  o = o || {};
  const W = ecN(o.W, 1080), H = ecN(o.H, 1920);
  const frac = (v, d, of) => { const n = ecN(v, d); return Math.abs(n) <= 1.5 ? n * of : n; };
  const hz = frac(o.horizon, 0.42, H), fy = Math.max(hz + 20, frac(o.front, 0.86, H));
  const d = Math.max(60, ecN(o.depth, Math.max(W, H) * 0.6));
  const cam = o.camera && typeof o.camera === 'object' ? o.camera : {};
  const zoom = ecClamp(ecN(cam.zoom, 1), 0.2, 8), camX = ecN(cam.x, 0), vx = frac(o.vanish, 0.5, W);
  /* the eye's height over the ground: what lies under it shows its top */
  const eye = (fy - hz) / zoom;
  const lightX = ecClamp(ecN(o.light, -0.5), -1, 1);
  const hazeCol = typeof o.haze === 'string' ? o.haze : null, hazeAmt = ecClamp(ecN(o.hazeAmount, 0.7), 0, 1);
  const k = z => d / (d + Math.max(-d * 0.9, z));
  /* where a point of the space is in the picture, and how large things are there */
  const at = (x, z, y) => {
    const q = k(ecN(z, 0));
    return { x: vx + (ecN(x, 0) - camX - vx) * q * zoom, y: hz + (fy - hz) * q - ecN(y, 0) * q * zoom, scale: q * zoom };
  };
  /* how much of the distance's colour a thing z back has taken */
  const haze = z => (hazeCol ? ecClamp((1 - k(z)) * hazeAmt, 0, 1) : 0);
  const tone = (col, z, lift) => {
    let c = col;
    if (lift) c = swShade(c, lift);
    return hazeCol ? swMix(c, hazeCol, haze(z)) : c;
  };
  const queue = [];
  const later = (z, draw) => { queue.push({ z, n: queue.length, draw }); };
  const fill = (pts, col) => {
    ctx.fillStyle = col;
    ctx.beginPath();
    pts.forEach((p, i) => (i ? ctx.lineTo(p.x, p.y) : ctx.moveTo(p.x, p.y)));
    ctx.closePath();
    ctx.fill();
  };
  /* a level surface figures can stand on: declared along its near and far edges */
  const standOn = (x0, x1, z0, z1, y) => {
    const a = at(x0, z0, y), b = at(x1, z0, y), c = at(x0, z1, y), e = at(x1, z1, y);
    swNoteGround(ctx, Math.min(a.x, c.x), Math.min(a.y, c.y, b.y, e.y), Math.max(b.x, e.x), Math.max(a.y, c.y, b.y, e.y));
  };

  const space = {
    at, haze, eye, horizon: hz, front: fy,
    /* The backdrop down to the horizon: colours from the top down. */
    sky(colors) {
      const list = Array.isArray(colors) && colors.length ? colors : ['#9CC9EA', '#EAF4FB'];
      const g = ctx.createLinearGradient(0, 0, 0, hz);
      list.forEach((c, i) => g.addColorStop(list.length > 1 ? i / (list.length - 1) : 0, c));
      ctx.fillStyle = g;
      /* past the frame's edges: a camera move laid over the scene must not find them bare */
      ctx.fillRect(-W, -H, W * 3, H + hz + 1);
    },
    /* The ground, from the bottom of the frame back to the horizon, taking
       the distance's colour as it goes; `lines` rules it across (each
       nearer the last, as distance draws them) and toward the vanishing
       point. Figures stand on it. */
    floor(f) {
      f = f || {};
      const near = f.color || '#8A8F96', far = f.color2 || (hazeCol ? swMix(near, hazeCol, hazeAmt) : swShade(near, 0.12));
      const g = ctx.createLinearGradient(0, hz, 0, H);
      g.addColorStop(0, far); g.addColorStop(1, near);
      ctx.fillStyle = g;
      ctx.fillRect(-W, hz, W * 3, H * 2 - hz);
      const n = Math.round(ecClamp(ecN(f.lines, 0), 0, 40));
      if (n) {
        ctx.save();
        ctx.strokeStyle = f.lineColor || swShade(near, -0.14);
        const every = ecN(f.every, d * 0.25);
        for (let i = 0; i < n; i++) {
          const y = at(0, i * every, 0).y;
          ctx.globalAlpha = 0.5 * k(i * every);
          ctx.lineWidth = Math.max(1, 3 * k(i * every));
          ctx.beginPath(); ctx.moveTo(-W, y); ctx.lineTo(W * 2, y); ctx.stroke();
        }
        ctx.globalAlpha = 0.22; ctx.lineWidth = 2;
        for (let i = -n; i <= n; i++) {
          const x = vx + i * every;
          ctx.beginPath(); ctx.moveTo(at(x + camX, -d * 0.6, 0).x, H); ctx.lineTo(vx, hz); ctx.stroke();
        }
        ctx.restore();
      }
      swNoteGround(ctx, -1e5, hz, 1e5, H);
    },
    /* A flat shape anywhere in the space: points [[x, z, y], ...], filled. */
    quad(points, color, z) {
      const depth = ecN(z, points.reduce((m, p) => m + ecN(p[1], 0), 0) / Math.max(1, points.length));
      later(depth, () => fill(points.map(p => at(p[0], p[1], p[2])), tone(color || '#888', depth)));
    },
    /* An upright wall facing the eye: {x, z, w, h, color, y}. Without x and
       w it runs past both edges of the frame, without h past its top: the
       back wall of a room. */
    wall(b) {
      const z = ecN(b.z, 0), y = ecN(b.y, 0), q = k(z) * zoom;
      const x0 = ecN(b.x, camX + vx - (vx + W) / q), w = ecN(b.w, b.x == null ? 2 * (vx + W) / q : 200);
      const h = ecN(b.h, (hz + (fy - hz) * k(z) + H) / q);
      later(z, () => fill([at(x0, z, y), at(x0 + w, z, y), at(x0 + w, z, y + h), at(x0, z, y + h)], tone(b.color || '#777', z)));
    },
    /* A block standing on the ground (or y above it): {x (its middle), z
       (its front), w, d, h, color, top (its top's colour), stand (false:
       nothing stands on it)}. Its top shows when it is under the eye, and
       the side that faces the middle of the picture; the faces are lit
       from `light`. Returns {x, z, y}: the middle of its top. */
    box(b) {
      const x = ecN(b.x, W / 2), z0 = ecN(b.z, 0), w = ecN(b.w, 200), dp = ecN(b.d, 200), h = ecN(b.h, 200), y0 = ecN(b.y, 0);
      const x0 = x - w / 2, x1 = x + w / 2, z1 = z0 + dp, y1 = y0 + h, col = b.color || '#8A8F96';
      if (b.stand !== false) standOn(x0, x1, z0, z1, y1);
      later(z0 + dp / 2, () => {
        const zc = z0 + dp / 2;
        if (y1 < eye) fill([at(x0, z0, y1), at(x1, z0, y1), at(x1, z1, y1), at(x0, z1, y1)], tone(b.top || col, zc, 0.16));
        /* the side turned to the vanishing point: lit when the light comes from that side */
        const mid = camX + vx;
        if (x0 > mid) fill([at(x0, z0, y0), at(x0, z1, y0), at(x0, z1, y1), at(x0, z0, y1)], tone(col, zc, lightX < 0 ? 0.06 : -0.22));
        else if (x1 < mid) fill([at(x1, z0, y0), at(x1, z1, y0), at(x1, z1, y1), at(x1, z0, y1)], tone(col, zc, lightX > 0 ? 0.06 : -0.22));
        fill([at(x0, z0, y0), at(x1, z0, y0), at(x1, z0, y1), at(x0, z0, y1)], tone(col, z0, -0.06));
      });
      return { x, z: z0 + dp / 2, y: y1 };
    },
    /* A flight of stairs: {x, z, width, steps, rise, run, dir: 'back'
       (climbing away from the eye; x is its middle, z its foot) | 'right'
       | 'left' (climbing across; x is its foot, z its front), color}.
       Each tread is ground. Returns {step(i): {x, z, y} — the middle of
       tread i, 0 the lowest — and top: the same for the last}. */
    stairs(st) {
      const n = Math.round(ecClamp(ecN(st.steps, 6), 1, 60)), rise = ecN(st.rise, 30), run = ecN(st.run, 60), width = ecN(st.width, 300);
      const x = ecN(st.x, W / 2), z = ecN(st.z, 0), dir = String(st.dir || 'back'), col = st.color || '#8A8F96';
      const treads = [];
      if (dir === 'back') {
        for (let i = 0; i < n; i++) treads.push(space.box({ x, z: z + i * run, w: width, d: run, h: (i + 1) * rise, color: col }));
        return { step: i => treads[Math.round(ecClamp(ecN(i, 0), 0, n - 1))], top: treads[n - 1] };
      }
      /* Across: one solid seen from its long side — its stepped face to the
         eye, a tread on every step and, where the eye can see them, the
         risers between. */
      const way = dir === 'left' ? -1 : 1, z1 = z + width, mid = camX + vx;
      const edge = i => x + way * i * run;
      for (let i = 0; i < n; i++) {
        standOn(Math.min(edge(i), edge(i + 1)), Math.max(edge(i), edge(i + 1)), z, z1, (i + 1) * rise);
        treads.push({ x: (edge(i) + edge(i + 1)) / 2, z: z + width / 2, y: (i + 1) * rise });
      }
      later(z + width / 2, () => {
        const zc = z + width / 2;
        /* the steps farthest from the middle of the picture first: a nearer one hides part of them */
        const order = treads.map((_, i) => i).sort((a, b) => Math.abs(treads[b].x - mid) - Math.abs(treads[a].x - mid));
        for (const i of order) {
          const xa = edge(i), xb = edge(i + 1), y0 = i * rise, y1 = (i + 1) * rise;
          if ((xa - mid) * way > 0) fill([at(xa, z, y0), at(xa, z1, y0), at(xa, z1, y1), at(xa, z, y1)], tone(col, zc, -0.2));
          if (y1 < eye) fill([at(xa, z, y1), at(xb, z, y1), at(xb, z1, y1), at(xa, z1, y1)], tone(col, zc, 0.14));
        }
        /* the high end, when it is turned to the eye */
        const end = edge(n);
        if ((end - mid) * way < 0) fill([at(end, z, 0), at(end, z1, 0), at(end, z1, n * rise), at(end, z, n * rise)], tone(col, zc, -0.26));
        const face = [at(edge(0), z, 0)];
        for (let i = 0; i < n; i++) { face.push(at(edge(i), z, (i + 1) * rise)); face.push(at(edge(i + 1), z, (i + 1) * rise)); }
        face.push(at(end, z, 0));
        fill(face, tone(col, z, -0.07));
      });
      return { step: i => treads[Math.round(ecClamp(ecN(i, 0), 0, n - 1))], top: treads[n - 1] };
    },
    /* The shadow a thing leaves where it touches the ground: {x, z, y, r}. */
    shadow(sh) {
      const z = ecN(sh.z, 0);
      later(z + 0.5, () => {
        const p = at(sh.x, z, sh.y), r = ecN(sh.r, 60) * p.scale;
        ctx.save();
        ctx.fillStyle = 'rgba(8, 12, 20, ' + ecClamp(ecN(sh.strength, 0.3), 0, 1) + ')';
        ctx.beginPath();
        ctx.ellipse(p.x + r * 0.25 * -lightX, p.y, r, Math.max(2, r * 0.22), 0, 0, Math.PI * 2);
        ctx.fill();
        ctx.restore();
      });
    },
    /* A character standing in the space: every option of sw.character,
       with {x, z, y} for where its feet are (a tread's step(i), a box's
       top) instead of a place in the picture. It is as large as its
       distance makes it and leaves a shadow under its feet. */
    figure(f) {
      f = f || {};
      const z = ecN(f.z, 0);
      if (f.shadow !== false && !f.floating) space.shadow({ x: f.x, z, y: f.y, r: 52 * ecN(f.scale, 1) });
      later(z, () => {
        const p = at(f.x, z, f.y), sc = ecN(f.scale, 1) * p.scale;
        const opts = Object.assign({ W, H, time: o.time, localTime: o.localTime, words: o.words, castTable: o.castTable, boxOf: o.boxOf, boxes: o.boxes }, f, { x: p.x, y: p.y - 170 * sc, scale: sc });
        delete opts.z;
        space.last = SWDraw.character(ctx, opts);
      });
    },
    /* Anything else at a distance: draw(ctx, p) is called in its turn with
       p = {x, y, scale}, where the point {x, z, y} is in the picture. */
    thing(t, draw) {
      const z = ecN(t && t.z, 0);
      later(z, () => draw(ctx, at(t.x, z, t.y)));
    },
    /* Draws what was described, the farthest first. */
    paint() {
      queue.sort((a, b) => b.z - a.z || a.n - b.n);
      for (const item of queue.splice(0)) { ctx.save(); item.draw(); ctx.restore(); }
    }
  };
  return space;
}
/* A place with depth to draw in: a ground running back to a horizon, with
   blocks, stairs, walls and figures standing at a distance, each as large
   as its distance makes it, hidden by what is nearer, the nearest drawn
   last. o {horizon, front (0..1 of H or px: where the horizon and the
   front line are), depth (px from the eye to the front line: less is a
   steeper perspective), camera {x, zoom}, light (-1 from the left .. 1),
   haze (the distance's colour)}. Returns the space: at(x, z, y) -> {x, y,
   scale}, sky(colors), floor({color, lines}), box({x, z, w, d, h, color}),
   stairs({x, z, width, steps, rise, run, dir}) -> {step(i), top},
   wall({x, z, w, h, color}), quad(points, color), shadow({x, z, r}),
   figure({x, z, y, ...character options}), thing({x, z, y}, draw) and
   paint(), which draws everything described, far to near. */
SWDraw.space = swSpace;

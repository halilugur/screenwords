#!/usr/bin/env node
/*
 * A few frames of a Screenwords player page, as pictures and as measurements.
 *
 *   node tools/preview-frames.mjs --html <player.html> --out-dir <dir>
 *        --times 0.8,3.2,6 [--scale 0.5] [--name preview] [--elements]
 *
 * Each time is drawn exactly as the MP4 render draws it (same page, same
 * deterministic t), captured with its DOM overlays, and written as
 * <name>-<ms>.png; all of them also go side by side into <name>-sheet.png,
 * each labelled with its time, so one look shows the whole film.
 *
 * Every component on screen at that time is also drawn ALONE on a canvas
 * with a margin around the frame, and the box of the pixels it really
 * painted is reported — measured, not estimated from its params — so a
 * caller can tell what runs off the frame, what covers what, and what
 * painted nothing. The report is one JSON object on stdout:
 *
 *   { width, height, duration, sheet, frames: [{ time, path, components:
 *     [{ id, componentId, box: {x, y, w, h} | null, cover, start, end,
 *        bleed, settled?: {x, y, w, h}, error? }], detail, look }] }
 *
 * look is a coarse brightness grid of the frame without the caption strip,
 * so two frames can be told apart (still_notes in preview.rs).
 *
 * detail is the share of the captured frame that has anything on it (HTML
 * scenes included): the frame is cut into a grid and a cell counts as empty
 * when it is flat and the colour of the frame's own background. A title
 * alone on a plain backdrop scores low; the captions' thin band barely
 * moves it.
 *
 * settled is the same component's box 0.9 s later, when it is still on
 * screen then: entrances overshoot (springs, pops, particles flying in),
 * so leaving the frame is judged on the settled box.
 *
 * box is in 0-1 of the frame (it goes below 0 or above 1 where the component
 * leaves the frame); cover is the share of the frame its box takes.
 *
 * With --elements an HTML scene also lists what it shows, piece by piece:
 * elements [{what, x, y, w, h}] in the scene's own 1080-wide pixels (the
 * units its CSS is written in), so two edges can be compared as numbers.
 *
 * Requires Chrome (CHROME_PATH overrides it).
 */
import { mkdtempSync, mkdirSync, writeFileSync, rmSync, writeSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { openStage, freePort } from './stage-page.mjs';

const args = process.argv.slice(2);
const arg = (name, fallback) => {
  const i = args.indexOf('--' + name);
  return i >= 0 && args[i + 1] ? args[i + 1] : fallback;
};
const htmlPath = arg('html');
const outDir = arg('out-dir');
const name = arg('name', 'preview');
const scale = Math.max(0.1, Math.min(1, Number(arg('scale', '0.5'))));
const times = String(arg('times', '')).split(',').map(Number).filter(n => Number.isFinite(n) && n >= 0);
const withElements = args.includes('--elements');
if (!htmlPath || !outDir || !times.length) {
  console.error('usage: preview-frames.mjs --html FILE --out-dir DIR --times 0.8,3.2 [--scale 0.5] [--name preview] [--elements]');
  process.exit(2);
}
const PORT = await freePort();
/* How long after a moment a component counts as settled (see `settled`). */
const SETTLE_S = 0.9;

const tmp = mkdtempSync(join(tmpdir(), 'sw-preview-'));
const children = [];
const cleanup = () => {
  for (const c of children) { try { c.kill('SIGKILL'); } catch {} }
  try { rmSync(tmp, { recursive: true, force: true }); } catch {}
};
process.on('SIGINT', () => { cleanup(); process.exit(130); });
process.on('SIGTERM', () => { cleanup(); process.exit(143); });

/* In the page: the painted box of each component active at time `at`. */
const PAGE_MEASURE = `(() => {
  /* What an HTML scene shows outside the card that holds it, or pressed
     against the card's border: a box is an element with a visible border,
     or a filled one holding other elements. Each finding names the piece
     and the box by their text and says by how many pixels (1080-wide). */
  const TOUCH = 4;
  const crampedIn = (root, leaves, stage, W) => {
    const px = v => v / stage.width * W;
    const out = [];
    const name = el => ((el.textContent || '').replace(/\\s+/g, ' ').trim().slice(0, 32)) || el.tagName.toLowerCase() + (el.classList[0] ? '.' + el.classList[0] : '');
    for (const box of root.querySelectorAll('*')) {
      if (box.tagName === 'STYLE' || !box.firstElementChild) continue;
      const look = getComputedStyle(box);
      if (look.visibility === 'hidden' || look.display === 'none' || Number(look.opacity) < 0.05) continue;
      const seen = c => c && !/rgba\\([^)]*,\\s*0\\)|transparent/.test(c);
      const bw = ['Top', 'Right', 'Bottom', 'Left'].map(k => look['border' + k + 'Style'] !== 'none' && seen(look['border' + k + 'Color']) ? parseFloat(look['border' + k + 'Width']) || 0 : 0);
      const bordered = bw.some(v => v > 0), filled = seen(look.backgroundColor) || look.backgroundImage !== 'none';
      if (!bordered && !filled) continue;
      const q = box.getBoundingClientRect();
      if (q.width >= stage.width * 0.95 && q.height >= stage.height * 0.95) continue;
      /* a line or a track with a knob on it is not a card */
      if (px(q.width) < 24 || px(q.height) < 24) continue;
      const inner = { l: q.left + bw[3], t: q.top + bw[0], r: q.right - bw[1], b: q.bottom - bw[2] };
      let worst = null;
      for (const f of leaves) {
        if (f.el === box || !box.contains(f.el)) continue;
        const gaps = { left: f.l - inner.l, top: f.t - inner.t, right: inner.r - f.r, bottom: inner.b - f.b };
        for (const side in gaps) {
          const g = px(gaps[side]);
          const kind = g < -1 ? 'spills' : bordered && g < TOUCH ? 'touches' : null;
          if (kind && (!worst || g < worst.gap)) worst = { what: name(f.el), box: name(box), side, kind, gap: Math.round(g), key: name(f.el) + '|' + name(box) };
        }
      }
      if (worst) out.push(worst);
    }
    return out;
  };
  const DOM = { titleCard: 'title', numberCounter: 'counter', lowerThird: 'lower', kineticWords: 'kinetic', captions: 'kinetic', subtitleBar: 'subbar' };
  const S = 4;                       /* measured at a quarter of the drawing space */
  return (at, withElements) => {
    const W = 1080, H = 1080 * (D.height || 1920) / (D.width || 1080);
    const M = Math.round(W * 0.3);   /* margin, so what leaves the frame is still seen */
    const cw = Math.ceil((W + 2 * M) / S), ch = Math.ceil((H + 2 * M) / S);
    const off = new OffscreenCanvas(cw, ch), o = off.getContext('2d', { willReadFrequently: true });
    const stage = document.getElementById('stage-box').getBoundingClientRect();
    const out = [];
    for (const c of (D.components || [])) {
      if (!(at >= c.start && at <= c.end)) continue;
      const row = { id: c.id || '', componentId: c.componentId, box: null, cover: 0, start: c.start, end: c.end, bleed: !!(c.params && c.params.bleed) };
      const domId = DOM[c.componentId];
      const scene = String(c.componentId).startsWith('htmlOverlay_') ? document.querySelector('[data-html-overlay="' + c.id + '"]') : null;
      if (scene) {
        /* an HTML scene: the boxes of what it shows, leaf by leaf */
        let l = Infinity, t = Infinity, r = -Infinity, b = -Infinity;
        const range = document.createRange();
        /* what a cropping frame inside the scene lets through: a tall picture in
           a short window paints only the window. The scene's own root is not
           counted, so content that leaves the frame is still reported. */
        const windowOf = el => {
          const w = { l: -Infinity, t: -Infinity, r: Infinity, b: Infinity };
          for (let p = el.parentElement; p && p.parentElement; p = p.parentElement) {
            const look = getComputedStyle(p);
            if (look.overflowX === 'visible' && look.overflowY === 'visible') continue;
            const q = p.getBoundingClientRect();
            w.l = Math.max(w.l, q.left); w.t = Math.max(w.t, q.top); w.r = Math.min(w.r, q.right); w.b = Math.min(w.b, q.bottom);
          }
          return w;
        };
        const leaves = [];
        for (const el of scene.shadowRoot.querySelectorAll('*')) {
          if (el.tagName === 'STYLE') continue;
          /* a leaf, or an element with text of its own beside its children
             (a line broken with <br>, a word next to a highlighted span):
             that text was skipped, so it could leave the frame unseen */
          const own = [...el.childNodes].filter(n => n.nodeType === 3 && n.textContent.trim());
          if (el.firstElementChild && !own.length) continue;
          const look = getComputedStyle(el);
          if (look.visibility === 'hidden' || look.display === 'none' || Number(look.opacity) < 0.05) continue;
          const rects = el.firstElementChild ? own.flatMap(n => { range.selectNodeContents(n); return [...range.getClientRects()]; }) : [el.getBoundingClientRect()];
          const w = windowOf(el);
          let el_l = Infinity, el_t = Infinity, el_r = -Infinity, el_b = -Infinity;
          for (const q of rects) {
            const ql = Math.max(q.left, w.l), qt = Math.max(q.top, w.t), qr = Math.min(q.right, w.r), qb = Math.min(q.bottom, w.b);
            if (qr <= ql || qb <= qt) continue;
            el_l = Math.min(el_l, ql); el_t = Math.min(el_t, qt); el_r = Math.max(el_r, qr); el_b = Math.max(el_b, qb);
          }
          if (el_r <= el_l) continue;
          leaves.push({ el, l: el_l, t: el_t, r: el_r, b: el_b });
          l = Math.min(l, el_l); t = Math.min(t, el_t); r = Math.max(r, el_r); b = Math.max(b, el_b);
          if (withElements) {
            const px = v => Math.round(v / stage.width * W);
            const said = (el.textContent || '').replace(/\\s+/g, ' ').trim();
            const what = said ? said.slice(0, 32) : el.tagName.toLowerCase() + (el.classList[0] ? '.' + el.classList[0] : '');
            (row.elements = row.elements || []).push({ what, x: px(el_l - stage.left), y: px(el_t - stage.top), w: px(el_r - el_l), h: px(el_b - el_t) });
          }
        }
        if (r > l && b > t) row.box = { x: (l - stage.left) / stage.width, y: (t - stage.top) / stage.height, w: (r - l) / stage.width, h: (b - t) / stage.height };
        row.cramped = crampedIn(scene.shadowRoot, leaves, stage, W);
        /* where the scene's words sit (pictures may bleed; text may not) */
        const words = leaves.filter(f => f.el.tagName !== 'IMG' && (f.el.textContent || '').trim());
        if (words.length) {
          const wl = Math.min(...words.map(f => f.l)), wt = Math.min(...words.map(f => f.t)), wr = Math.max(...words.map(f => f.r)), wb = Math.max(...words.map(f => f.b));
          row.text = { x: (wl - stage.left) / stage.width, y: (wt - stage.top) / stage.height, w: (wr - wl) / stage.width, h: (wb - wt) / stage.height };
          /* the first words that reach under the like / comment column of a Short (x > 870, y > 940 of 1080 x 1920) */
          const k = W / stage.width;
          const under = words.find(f => (f.r - stage.left) * k > 870 && (f.b - stage.top) * k > 940 && (f.l - stage.left) * k < 960);
          /* does a filled card around el (not around other) cover the other text? */
          const hides = (el, other) => {
            for (let p = el; p; p = p.parentElement) {
              if (p.contains(other.el)) return false;
              const look = getComputedStyle(p), bg = look.backgroundColor;
              const alpha = /rgba?\\(([^)]*)\\)/.exec(bg); const parts = alpha ? alpha[1].split(',') : [];
              const solid = parts.length === 3 || (parts.length === 4 && parseFloat(parts[3]) > 0.85);
              if (!solid) continue;
              const q = p.getBoundingClientRect();
              if (q.left <= other.l + 1 && q.top <= other.t + 1 && q.right >= other.r - 1 && q.bottom >= other.b - 1) return true;
            }
            return false;
          };
          /* two pieces of text over each other (neither holding the other): unreadable */
          const crossed = [];
          for (let i = 0; i < words.length && crossed.length < 3; i++) for (let j = i + 1; j < words.length; j++) {
            const a = words[i], c = words[j];
            if (a.el.contains(c.el) || c.el.contains(a.el)) continue;
            /* a card laid over the other text hides it (a dialog over a page): not a collision */
            if (hides(c.el, a) || hides(a.el, c)) continue;
            const ix = Math.min(a.r, c.r) - Math.max(a.l, c.l), iy = Math.min(a.b, c.b) - Math.max(a.t, c.t);
            if (ix <= 0 || iy <= 0) continue;
            const small = Math.min((a.r - a.l) * (a.b - a.t), (c.r - c.l) * (c.b - c.t));
            if (small > 0 && ix * iy / small > 0.2) {
              const say = f => (f.el.textContent || '').replace(/\\s+/g, ' ').trim().slice(0, 32);
              crossed.push({ a: say(a), b: say(c), key: say(a) + '|' + say(c), share: Math.round(ix * iy / small * 100) });
            }
          }
          if (crossed.length) row.crossed = crossed;
          if (under) row.underButtons = { what: (under.el.textContent || '').replace(/\\s+/g, ' ').trim().slice(0, 32), x: Math.round((under.r - stage.left) * k), y: Math.round((under.b - stage.top) * k) };
        }
      } else if (domId) {
        const el = document.getElementById(domId);
        const shown = el && getComputedStyle(el).display !== 'none' && getComputedStyle(el).visibility !== 'hidden'
          && (el.classList.contains('show') || domId === 'kinetic') && (el.textContent || '').trim();
        if (shown) {
          /* the text itself, not the full-width strip that holds it */
          let l = Infinity, t = Infinity, r = -Infinity, b = -Infinity;
          const range = document.createRange();
          range.selectNodeContents(el);
          for (const q of range.getClientRects()) {
            if (!q.width || !q.height) continue;
            l = Math.min(l, q.left); t = Math.min(t, q.top); r = Math.max(r, q.right); b = Math.max(b, q.bottom);
          }
          if (r > l && b > t) row.box = { x: (l - stage.left) / stage.width, y: (t - stage.top) / stage.height, w: (r - l) / stage.width, h: (b - t) / stage.height };
        }
      } else {
        o.setTransform(1, 0, 0, 1, 0, 0);
        o.globalAlpha = 1; o.globalCompositeOperation = 'source-over'; o.filter = 'none';
        o.clearRect(0, 0, cw, ch);
        o.save();
        o.scale(1 / S, 1 / S);
        o.translate(M, M);
        try { drawSharedComponents(o, W, H, at, [c], { canvas: off, docName: D.name, words: D.words || [], cast: D.cast || {} }); } catch (e) { row.error = String(e && e.message || e); }
        o.restore();
        const px = o.getImageData(0, 0, cw, ch).data;
        let l = cw, t = ch, r = -1, b = -1;
        for (let y = 0; y < ch; y++) for (let x = 0, i = y * cw * 4 + 3; x < cw; x++, i += 4) {
          if (px[i] > 48) { if (x < l) l = x; if (x > r) r = x; if (y < t) t = y; if (y > b) b = y; }
        }
        if (r >= l && b >= t) row.box = { x: (l * S - M) / W, y: (t * S - M) / H, w: (r - l + 1) * S / W, h: (b - t + 1) * S / H };
      }
      if (row.box) {
        for (const k of ['x', 'y', 'w', 'h']) row.box[k] = Math.round(row.box[k] * 1000) / 1000;
        const ix = Math.max(0, Math.min(1, row.box.x + row.box.w) - Math.max(0, row.box.x));
        const iy = Math.max(0, Math.min(1, row.box.y + row.box.h) - Math.max(0, row.box.y));
        row.cover = Math.round(ix * iy * 1000) / 1000;
      }
      out.push(row);
    }
    return out;
  };
})()`;

/* In the page: how much of the captured frame (a PNG, base64) has
   something on it (0-1). Measured on the screenshot, so HTML scenes count
   as much as canvas drawing; the captions are a thin band and barely move
   it. */
const PAGE_DETAIL = `(async png => {
  try {
    const src = await createImageBitmap(await (await fetch('data:image/png;base64,' + png)).blob());
    /* a Short is judged on what the phone shows clear of YouTube's controls
       (x 120-960, y 230-1400 of 1080 x 1920): the rest is covered anyway */
    const short = Math.abs(src.height / src.width - 16 / 9) < 0.01;
    const [vx, vy, vw, vh] = short ? [120 / 1080 * src.width, 230 / 1920 * src.height, 840 / 1080 * src.width, 1170 / 1920 * src.height] : [0, 0, src.width, src.height];
    const GW = 27, GH = Math.max(1, Math.round(27 * vh / vw)), CS = 8;
    const c = new OffscreenCanvas(GW * CS, GH * CS), o = c.getContext('2d', { willReadFrequently: true });
    o.drawImage(src, vx, vy, vw, vh, 0, 0, GW * CS, GH * CS);
    const px = o.getImageData(0, 0, GW * CS, GH * CS).data;
    const cells = [];
    for (let gy = 0; gy < GH; gy++) for (let gx = 0; gx < GW; gx++) {
      let s = 0, s2 = 0, n = 0;
      for (let y = gy * CS; y < (gy + 1) * CS; y++) for (let x = gx * CS; x < (gx + 1) * CS; x++) {
        const i = (y * GW * CS + x) * 4, l = 0.299 * px[i] + 0.587 * px[i + 1] + 0.114 * px[i + 2];
        s += l; s2 += l * l; n++;
      }
      const m = s / n;
      cells.push({ m, sd: Math.sqrt(Math.max(0, s2 / n - m * m)) });
    }
    /* the backdrop: the most common flat-cell brightness */
    const flat = cells.filter(q => q.sd < 5), hist = new Map();
    for (const q of flat) { const k = Math.round(q.m / 6); hist.set(k, (hist.get(k) || 0) + 1); }
    let bg = null, best = 0;
    for (const [k, v] of hist) if (v > best) { best = v; bg = k * 6; }
    const empty = cells.filter(q => q.sd < 5 && bg !== null && Math.abs(q.m - bg) < 9).length;
    return Math.round((1 - empty / cells.length) * 1000) / 1000;
  } catch (e) { return null; }
})`;

/* In the page: the frame's look, a coarse grid of brightness (27 cells wide)
   over the part the phone shows, the caption strip left out because it
   changes with every word. Two frames whose looks match are the same picture
   to a viewer: a run of them is a stretch where nothing new arrives. */
const PAGE_LOOK = `(async png => {
  try {
    const src = await createImageBitmap(await (await fetch('data:image/png;base64,' + png)).blob());
    const short = Math.abs(src.height / src.width - 16 / 9) < 0.01;
    const [vx, vy, vw, vh] = short ? [120 / 1080 * src.width, 230 / 1920 * src.height, 840 / 1080 * src.width, 1170 / 1920 * src.height] : [0, 0, src.width, src.height];
    const [cy0, cy1] = short ? [1130 / 1920 * src.height, 1350 / 1920 * src.height] : [0.78 * src.height, src.height];
    const GW = 27, GH = Math.max(1, Math.round(27 * vh / vw)), CS = 4;
    const c = new OffscreenCanvas(GW * CS, GH * CS), o = c.getContext('2d', { willReadFrequently: true });
    o.drawImage(src, vx, vy, vw, vh, 0, 0, GW * CS, GH * CS);
    const px = o.getImageData(0, 0, GW * CS, GH * CS).data, look = [];
    for (let gy = 0; gy < GH; gy++) {
      const y = vy + (gy + 0.5) * vh / GH;
      if (y >= cy0 && y <= cy1) continue;
      for (let gx = 0; gx < GW; gx++) {
        let s = 0, n = 0;
        for (let yy = gy * CS; yy < (gy + 1) * CS; yy++) for (let x = gx * CS; x < (gx + 1) * CS; x++) {
          const i = (yy * GW * CS + x) * 4;
          s += 0.299 * px[i] + 0.587 * px[i + 1] + 0.114 * px[i + 2]; n++;
        }
        look.push(Math.round(s / n));
      }
    }
    return look;
  } catch (e) { return null; }
})`;

/* In the page: the captured frames side by side, each under its time. */
const PAGE_SHEET = `(async shots => {
  const imgs = await Promise.all(shots.map(async s => createImageBitmap(await (await fetch('data:image/png;base64,' + s.png)).blob())));
  const gap = 12, label = 34, w = imgs[0].width, h = imgs[0].height;
  const perRow = Math.min(imgs.length, w > h ? 3 : 6), rows = Math.ceil(imgs.length / perRow);
  const c = document.createElement('canvas');
  c.width = perRow * w + (perRow + 1) * gap; c.height = rows * (h + label + gap) + gap;
  const x = c.getContext('2d');
  x.fillStyle = '#111418'; x.fillRect(0, 0, c.width, c.height);
  x.font = '600 22px -apple-system, Helvetica, Arial, sans-serif'; x.textBaseline = 'middle';
  imgs.forEach((img, i) => {
    const px = gap + (i % perRow) * (w + gap), py = gap + Math.floor(i / perRow) * (h + label + gap);
    x.fillStyle = '#E6EDF3'; x.fillText(shots[i].label, px + 2, py + label / 2);
    x.drawImage(img, px, py + label);
  });
  return c.toDataURL('image/png').split(',')[1];
})`;

try {
  mkdirSync(outDir, { recursive: true });
  const page = await openStage({ htmlPath, port: PORT, profileDir: join(tmp, 'profile'), onChild: c => children.push(c) });
  const info = page.info;
  await page.evaluate(`window.__measure = ${PAGE_MEASURE}; true`);
  const clip = { x: 0, y: 0, width: info.width, height: info.height, scale };
  const frames = [], shots = [];
  for (const raw of times) {
    const at = Math.min(raw, Math.max(0, info.duration - 0.001));
    await page.evaluate(`t = ${at.toFixed(5)}; safeDraw(); true`);
    /* images a component asked for load after its first draw */
    await page.evaluate(`(async () => {
      const pending = Object.values(typeof imgCache === 'object' ? imgCache : {}).filter(i => !i.complete);
      if (pending.length) { await Promise.race([Promise.all(pending.map(i => new Promise(r => { i.onload = i.onerror = r; }))), new Promise(r => setTimeout(r, 4000))]); safeDraw(); }
      return true;
    })()`);
    const components = JSON.parse(await page.evaluate(`JSON.stringify(__measure(${at.toFixed(5)}, ${withElements}))`));
    const shot = await page.send('Page.captureScreenshot', { format: 'png', clip });
    const detail = await page.evaluate(`(${PAGE_DETAIL})(${JSON.stringify(shot.data)})`);
    const look = await page.evaluate(`(${PAGE_LOOK})(${JSON.stringify(shot.data)})`);
    const file = join(outDir, `${name}-${String(Math.round(at * 1000)).padStart(6, '0')}.png`);
    writeFileSync(file, Buffer.from(shot.data, 'base64'));
    /* The same components SETTLE_S later: a spring's overshoot, a pop-in or
       particles flying in from outside cross the edge for a moment by design.
       Where a component is still on screen then, that box (settled) is what
       says whether it really leaves the frame. */
    const later = Math.min(at + SETTLE_S, Math.max(0, info.duration - 0.001));
    if (later > at + 0.05) {
      await page.evaluate(`t = ${later.toFixed(5)}; safeDraw(); true`);
      const settled = JSON.parse(await page.evaluate(`JSON.stringify(__measure(${later.toFixed(5)}, false))`));
      for (const row of components) {
        const s = settled.find(x => x.id === row.id);
        if (s && s.box && row.end - later > 0.02) row.settled = s.box;
        /* a card still popping in is not cramped: only what stays so counts */
        if (row.cramped && s && row.end - later > 0.02) row.cramped = row.cramped.filter(c => (s.cramped || []).some(d => d.key === c.key));
        if (row.crossed && s && row.end - later > 0.02) row.crossed = row.crossed.filter(c => (s.crossed || []).some(d => d.key === c.key));
      }
    }
    frames.push({ time: Math.round(at * 1000) / 1000, path: file, components, detail, look });
    shots.push({ png: shot.data, label: at.toFixed(2) + ' s' });
  }
  const sheetData = await page.evaluate(`(${PAGE_SHEET})(${JSON.stringify(shots)})`);
  const sheet = join(outDir, `${name}-sheet.png`);
  writeFileSync(sheet, Buffer.from(sheetData, 'base64'));
  page.ws.close();
  /* written synchronously: process.exit below would cut an asynchronous write to a pipe at 64 KB */
  writeSync(1, JSON.stringify({ width: info.width, height: info.height, duration: info.duration, sheet, frames }) + '\n');
  cleanup();
  process.exit(0);
} catch (e) {
  console.error('preview failed: ' + (e && e.message ? e.message : e));
  cleanup();
  process.exit(1);
}

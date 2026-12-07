/* The painted box of each component active at time `at`. */
(() => {
  /* What an HTML scene shows outside the card that holds it, or pressed
     against the card's border: a box is an element with a visible border,
     or a filled one holding other elements. Each finding names the piece
     and the box by their text and says by how many pixels (1080-wide). */
  const TOUCH = 4;
  const crampedIn = (root, leaves, stage, W) => {
    const px = v => v / stage.width * W;
    const out = [];
    const name = el => ((el.textContent || '').replace(/\s+/g, ' ').trim().slice(0, 32)) || el.tagName.toLowerCase() + (el.classList[0] ? '.' + el.classList[0] : '');
    for (const box of root.querySelectorAll('*')) {
      if (box.tagName === 'STYLE' || !box.firstElementChild) continue;
      const look = getComputedStyle(box);
      if (look.visibility === 'hidden' || look.display === 'none' || Number(look.opacity) < 0.05) continue;
      const seen = c => c && !/rgba\([^)]*,\s*0\)|transparent/.test(c);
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
            const said = (el.textContent || '').replace(/\s+/g, ' ').trim();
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
              const alpha = /rgba?\(([^)]*)\)/.exec(bg); const parts = alpha ? alpha[1].split(',') : [];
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
              const say = f => (f.el.textContent || '').replace(/\s+/g, ' ').trim().slice(0, 32);
              crossed.push({ a: say(a), b: say(c), key: say(a) + '|' + say(c), share: Math.round(ix * iy / small * 100) });
            }
          }
          if (crossed.length) row.crossed = crossed;
          if (under) row.underButtons = { what: (under.el.textContent || '').replace(/\s+/g, ' ').trim().slice(0, 32), x: Math.round((under.r - stage.left) * k), y: Math.round((under.b - stage.top) * k) };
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
        /* the figures it draws are watched: where each stands, how tall it is, what covers it */
        if (SWDraw.watchStage) SWDraw.watchStage();
        try { drawSharedComponents(o, W, H, at, [c], { canvas: off, docName: D.name, words: D.words || [], cast: D.cast || {} }); } catch (e) { row.error = String(e && e.message || e); }
        o.restore();
        const figures = SWDraw.stageReport ? SWDraw.stageReport(o) : [];
        if (figures.length) row.figures = figures.map(f => ({
          name: f.name, x: Math.round(f.feet.x * S - M), y: Math.round(f.feet.y * S - M), tall: Math.round(f.height * S),
          grounded: f.grounded, gap: f.gap == null ? null : Math.round(f.gap * S), covered: Math.round(f.covered * 100) / 100,
          seated: f.seated, floating: f.floating, distant: f.distant
        }));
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
})()

/* Showpieces: the moments a short is remembered for, built on one motion core.
 *
 * Every component here
 *   - moves on springs (spSpring), never on linear tweens, and staggers its
 *     parts 35–120 ms apart;
 *   - can be locked to the word that introduces it: params.at = a word id
 *     (or atSeconds), so it lands on the voice, not on a guessed second;
 *   - fits itself to the frame (text shrinks to its width, never runs off);
 *   - speaks the film's language: numbers grouped per locale (tr: 3.680.000),
 *     capitals per locale (tr: i → İ), the film's theme colours by default.
 * Sizes are pixels of the 1080-wide drawing space (u scales them to the
 * frame's short side). Nothing here reads the clock: every frame is a pure
 * function of time, so a paused frame and a rendered one are the same. */

const SP_IDS = [
  'heroTitle', 'kineticType', 'odometer', 'statBars', 'screenTour',
  'chatStream', 'particleText', 'physicsTags', 'globeArcs', 'deviceShowcase',
  'videoClip'
];
const SP_COMPONENT_SET = new Set(SP_IDS);
const SP_FONT = '"Mona Sans", "Space Grotesk", "Montserrat", sans-serif';

/* ---------- motion core ---------- */

/* Damped spring from 0 to 1, t seconds after release (0 before it).
   stiffness 180 / damping 20 overshoots ~3 % and settles in ~0.5 s. */
function spSpring(t, stiffness, damping) {
  if (!(t > 0)) return 0;
  const k = stiffness || 180, c = damping || 20;
  const w0 = Math.sqrt(k), z = c / (2 * w0);
  if (z < 1) {
    const wd = w0 * Math.sqrt(1 - z * z);
    return 1 - Math.exp(-z * w0 * t) * (Math.cos(wd * t) + (z * w0 / wd) * Math.sin(wd * t));
  }
  return 1 - Math.exp(-w0 * t) * (1 + w0 * t);
}
/* Fast start, soft landing; t clamped to 0..1. */
function spOut(t) { t = ecClamp(t, 0, 1); return 1 - Math.pow(1 - t, 4); }
function spInOut(t) { t = ecClamp(t, 0, 1); return t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2; }
/* A ball dropped from 1 to 0 that bounces twice, t 0..1. */
function spBounce(t) {
  t = ecClamp(t, 0, 1);
  const n = 7.5625, d = 2.75;
  let v;
  if (t < 1 / d) v = n * t * t;
  else if (t < 2 / d) { t -= 1.5 / d; v = n * t * t + 0.75; }
  else if (t < 2.5 / d) { t -= 2.25 / d; v = n * t * t + 0.9375; }
  else { t -= 2.625 / d; v = n * t * t + 0.984375; }
  return v;
}
/* Seeded random 0..1 (same seed, same number, every frame). */
function spRand(seed) { return ecHash(seed * 7.13 + 0.71); }

/* The timeline second a word is spoken, or null. */
function spWordTime(opts, id) {
  if (!id || !opts || !Array.isArray(opts.words)) return null;
  const w = opts.words.find(x => x && x.id === id);
  return w && typeof w.start === 'number' ? w.start : null;
}
/* When a part should arrive: a word id, a second on the timeline, or the
   component's own start plus a fallback delay. */
function spAt(opts, c, ref, fallback) {
  if (typeof ref === 'string') {
    const t = spWordTime(opts, ref);
    if (t != null) return t;
  } else if (typeof ref === 'number' && isFinite(ref)) return ref;
  return ecN(c.start, 0) + (fallback || 0);
}

/* ---------- type ---------- */

function spFontOf(p) { return ecS(p.font, SP_FONT); }
function spSetFont(ctx, px, weight, family) {
  ctx.font = (weight || 800) + ' ' + Math.max(1, Math.round(px)) + 'px ' + (family || SP_FONT);
}
/* The largest size (up to px) at which text fits maxW. */
function spFit(ctx, text, maxW, px, weight, family) {
  spSetFont(ctx, px, weight, family);
  const w = ctx.measureText(String(text)).width;
  return w > maxW ? Math.max(8, px * maxW / w) : px;
}
function spLang(opts, p) {
  return ecS(p.lang, ecS(opts && opts.lang, (typeof D !== 'undefined' && D && D.lang) || 'tr'));
}
function spUpper(text, lang) { return String(text).toLocaleUpperCase(lang || 'tr'); }
function spNumber(n, lang, decimals) {
  const d = Math.max(0, Math.min(4, ecN(decimals, 0)));
  try { return new Intl.NumberFormat(lang || 'tr', { minimumFractionDigits: d, maximumFractionDigits: d }).format(n); }
  catch (e) { return n.toFixed(d); }
}
/* Lines of at most maxW, split at spaces, balanced to n lines when asked. */
function spWrap(ctx, text, maxW) {
  const words = String(text || '').split(/\s+/).filter(Boolean);
  const lines = [];
  let line = '';
  for (const w of words) {
    const tryLine = line ? line + ' ' + w : w;
    if (line && ctx.measureText(tryLine).width > maxW) { lines.push(line); line = w; }
    else line = tryLine;
  }
  if (line) lines.push(line);
  return lines;
}
function spBalance(text, n) {
  const words = String(text || '').split(/\s+/).filter(Boolean);
  if (n <= 1 || words.length < 2) return [words.join(' ')];
  const total = words.join(' ').length;
  let best = null;
  for (let i = 1; i < words.length; i++) {
    const a = words.slice(0, i).join(' '), b = words.slice(i).join(' ');
    const score = Math.abs(a.length - total / 2) + Math.abs(b.length - total / 2);
    if (!best || score < best.score) best = { score, lines: [a, b] };
  }
  return best.lines;
}

/* ---------- colour ---------- */

function spHex(c) {
  const m = /^#?([0-9a-f]{6})/i.exec(String(c || ''));
  if (!m) return [244, 231, 212];
  const v = parseInt(m[1], 16);
  return [(v >> 16) & 255, (v >> 8) & 255, v & 255];
}
/* Mix two colours (0 = a, 1 = b) as rgba(…, alpha). */
function spMix(a, b, f, alpha) {
  const x = spHex(a), y = spHex(b);
  const k = ecClamp(f, 0, 1);
  const r = Math.round(x[0] + (y[0] - x[0]) * k), g = Math.round(x[1] + (y[1] - x[1]) * k), bl = Math.round(x[2] + (y[2] - x[2]) * k);
  return 'rgba(' + r + ',' + g + ',' + bl + ',' + (alpha == null ? 1 : alpha) + ')';
}
function spTheme(p) {
  const T0 = (typeof T !== 'undefined' && T) ? T : {};
  return {
    ink: ecS(p.color, ecS(T0.ink, '#F4E7D4')),
    accent: ecS(p.accentColor, ecS(T0.accent, '#E8873E')),
    accent2: ecS(p.accent2Color, ecS(T0.accent2, '#C9B49A')),
    paper: ecS(p.backgroundColor, ecS(T0.paper, '#1E120C'))
  };
}
function spRoundRect(ctx, x, y, w, h, r) {
  ctx.beginPath();
  if (ctx.roundRect) ctx.roundRect(x, y, w, h, r);
  else ctx.rect(x, y, w, h);
}

/* ---------- 1. heroTitle ---------- */
/* A headline the size of the frame: letters rise on springs one after
   another, an extruded depth gives it weight, a sheen crosses it once. */
function spHeroTitle(ctx, W, H, time, c, p, GA, opts, u) {
  const th = spTheme(p);
  const lang = spLang(opts, p);
  const family = spFontOf(p);
  const t0 = spAt(opts, c, p.at != null ? p.at : p.atSeconds, 0);
  const el = time - t0;
  if (el < 0) return;
  let text = ecS(p.text, ecS(p.title, ''));
  if (!text) return;
  if (p.upper !== false) text = spUpper(text, lang);
  const pos = ecXY(p, W, H, 0.5, 0.42);
  const maxW = ecN(p.maxWidth, 0.88) * W;
  const weight = ecN(p.weight, 900);
  let px = ecN(p.size, 230) * u;
  let lines = [text];
  const one = spFit(ctx, text, maxW, px, weight, family);
  if (one < px * 0.62 && text.indexOf(' ') > 0) {
    lines = spBalance(text, 2);
    px = Math.min(px, ...lines.map(l => spFit(ctx, l, maxW, px, weight, family)));
  } else px = one;
  const depth = Math.max(0, ecN(p.depth, 14)) * u * (px / (230 * u));
  const lh = px * 1.02;
  const top = pos.y - (lines.length - 1) * lh / 2;
  spSetFont(ctx, px, weight, family);
  ctx.textBaseline = 'middle';
  ctx.textAlign = 'left';
  if ('letterSpacing' in ctx) ctx.letterSpacing = Math.round(0.01 * px) + 'px';
  const sheen = p.sheen === false ? -1 : ((el - 0.9) / 1.1);
  let gi = 0;
  lines.forEach((line, li) => {
    const lineW = ctx.measureText(line).width;
    const x0 = pos.x - lineW / 2;
    const y = top + li * lh;
    const grad = ctx.createLinearGradient(x0, 0, x0 + lineW, 0);
    if (sheen > 0 && sheen < 1) {
      const s = sheen;
      grad.addColorStop(0, th.ink);
      grad.addColorStop(Math.max(0, s - 0.12), th.ink);
      grad.addColorStop(s, '#FFFFFF');
      grad.addColorStop(Math.min(1, s + 0.12), th.ink);
      grad.addColorStop(1, th.ink);
    } else { grad.addColorStop(0, th.ink); grad.addColorStop(1, th.ink); }
    for (let i = 0; i < line.length; i++) {
      const ch = line[i];
      const cx = x0 + ctx.measureText(line.slice(0, i)).width;
      const s = spSpring(el - 0.05 - gi * 0.035, 220, 21);
      gi++;
      if (ch === ' ' || s <= 0.001) continue;
      const dy = (1 - s) * px * 0.55;
      const a = ecClamp(s * 1.8, 0, 1);
      ctx.save();
      ecAlpha(ctx, GA, a);
      /* depth: darker copies of the letter behind it, down and to the right */
      const steps = Math.ceil(depth / Math.max(1, u * 1.5));
      for (let k = steps; k >= 1; k--) {
        const f = k / steps;
        ctx.fillStyle = spMix(th.accent, '#000000', 0.25 + 0.5 * f, 1);
        ctx.fillText(ch, cx + depth * f * 0.35, y + dy + depth * f);
      }
      ctx.shadowColor = 'rgba(0,0,0,0.45)'; ctx.shadowBlur = 24 * u; ctx.shadowOffsetY = 6 * u;
      ctx.fillStyle = grad;
      ctx.fillText(ch, cx, y + dy);
      ctx.restore();
    }
  });
  if ('letterSpacing' in ctx) ctx.letterSpacing = '0px';
  /* kicker above, subtitle below */
  const bottom = top + (lines.length - 1) * lh + px * 0.5 + depth;
  if (ecS(p.kicker, '')) {
    const k = spSpring(el - 0.25, 200, 20);
    if (k > 0) {
      const kp = Math.max(26 * u, px * 0.16);
      const label = spUpper(p.kicker, lang);
      spSetFont(ctx, kp, 800, family);
      if ('letterSpacing' in ctx) ctx.letterSpacing = Math.round(kp * 0.18) + 'px';
      const kw = ctx.measureText(label).width + kp * 1.6;
      /* clear of the capitals' accents (İ's dot, Ç's cedilla rise high) */
      const ky = top - px * 0.66 - kp * 1.5;
      ctx.save();
      ecAlpha(ctx, GA, ecClamp(k, 0, 1));
      ctx.translate(pos.x, ky + (1 - k) * 20 * u);
      ctx.strokeStyle = th.accent; ctx.lineWidth = Math.max(2, 3 * u);
      spRoundRect(ctx, -kw / 2, -kp * 0.95, kw, kp * 1.9, kp);
      ctx.stroke();
      ctx.fillStyle = th.accent; ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
      ctx.fillText(label, 0, kp * 0.06);
      ctx.restore();
      if ('letterSpacing' in ctx) ctx.letterSpacing = '0px';
    }
  }
  if (ecS(p.subtitle, '')) {
    const k = spSpring(el - 0.55, 180, 20);
    if (k > 0) {
      const sp = Math.max(30 * u, px * 0.26);
      const spx = spFit(ctx, p.subtitle, maxW, sp, 600, family);
      ctx.save();
      ecAlpha(ctx, GA, ecClamp(k, 0, 1));
      ctx.shadowColor = 'rgba(0,0,0,0.7)'; ctx.shadowBlur = 16 * u;
      ecText(ctx, p.subtitle, pos.x, bottom + spx * 1.1 + (1 - k) * 24 * u, spx, ecS(p.subtitleColor, th.ink), 'center', 650, family);
      ctx.restore();
    }
  }
}

/* ---------- 2. kineticType ---------- */
/* Lines that arrive on their words: each word springs up 50 ms after the
   one before, an emphasised line is larger, in the accent, underlined by a
   bar that sweeps in; lines already said step back. */
function spKineticType(ctx, W, H, time, c, p, GA, opts, u) {
  const th = spTheme(p);
  const lang = spLang(opts, p);
  const family = spFontOf(p);
  /* scalar params first, so a malformed lines list cannot hide them */
  const pos = ecXY(p, W, H, 0.5, 0.42);
  const maxW = ecN(p.maxWidth, 0.88) * W;
  const base = ecN(p.size, 120) * u;
  const weight = ecN(p.weight, 850);
  const gap = ecN(p.gap, 0.28);
  const align = ecS(p.align, 'center');
  const upper = !!p.upper, dimPrev = p.dimPrevious !== false, underline = p.underline !== false;
  const items = (Array.isArray(p.lines) ? p.lines : [{ text: ecS(p.text, '') }])
    .map(l => (typeof l === 'string' ? { text: l } : l || {}))
    .filter(l => ecS(l.text, ''));
  if (!items.length) return;
  const layout = items.map((l, i) => {
    const text = upper ? spUpper(l.text, lang) : String(l.text);
    const want = l.emphasis ? base * 1.35 : base * ecN(l.scale, 1);
    const px = spFit(ctx, text, maxW, want, weight, family);
    return { l, text, px, t: spAt(opts, c, l.at != null ? l.at : l.atSeconds, i * 0.6) };
  });
  const total = layout.reduce((s, x) => s + x.px, 0) + gap * base * (layout.length - 1);
  let y = pos.y - total / 2;
  const latest = layout.reduce((m, x) => (time >= x.t ? Math.max(m, x.t) : m), -Infinity);
  for (const it of layout) {
    const lineY = y + it.px / 2;
    y += it.px + gap * base;
    const el = time - it.t;
    if (el < 0) continue;
    const words = it.text.split(' ');
    spSetFont(ctx, it.px, weight, family);
    const full = ctx.measureText(it.text).width;
    let x = align === 'left' ? (W - maxW) / 2 : pos.x - full / 2;
    const color = ecS(it.l.color, it.l.emphasis ? th.accent : th.ink);
    const dim = dimPrev && it.t < latest ? 0.42 : 1;
    words.forEach((w, wi) => {
      const ww = ctx.measureText(w).width;
      const s = spSpring(el - wi * 0.05, 240, 22);
      if (s > 0.001) {
        ctx.save();
        ecAlpha(ctx, GA, ecClamp(s * 1.6, 0, 1) * dim);
        ctx.translate(x + ww / 2, lineY + (1 - s) * it.px * 0.45);
        const sc = 0.86 + 0.14 * s;
        ctx.scale(sc, sc);
        ctx.shadowColor = 'rgba(0,0,0,0.5)'; ctx.shadowBlur = 20 * u; ctx.shadowOffsetY = 4 * u;
        ctx.fillStyle = color; ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
        ctx.fillText(w, 0, 0);
        ctx.restore();
      }
      x += ww + ctx.measureText(' ').width;
    });
    if (it.l.emphasis && underline) {
      const k = spSpring(el - 0.18, 200, 24);
      if (k > 0) {
        ctx.save();
        ecAlpha(ctx, GA, dim);
        ctx.fillStyle = th.accent;
        const bh = Math.max(4, it.px * 0.08);
        const bx = align === 'left' ? (W - maxW) / 2 : pos.x - full / 2;
        spRoundRect(ctx, bx, lineY + it.px * 0.52, full * ecClamp(k, 0, 1.05), bh, bh / 2);
        ctx.fill();
        ctx.restore();
      }
    }
  }
}

/* ---------- 3. odometer ---------- */
/* A number whose digits roll like a meter, grouped per locale. */
function spOdometer(ctx, W, H, time, c, p, GA, opts, u) {
  const th = spTheme(p);
  const lang = spLang(opts, p);
  const family = spFontOf(p);
  const t0 = spAt(opts, c, p.at != null ? p.at : p.atSeconds, 0);
  const el = time - t0;
  if (el < 0) return;
  const to = ecN(p.to, ecN(p.value, 0)), from = ecN(p.from, 0);
  const dec = Math.max(0, Math.min(3, ecN(p.decimals, 0)));
  const dur = Math.max(0.2, ecN(p.duration, 1.8));
  const q = 1 - Math.pow(2, -10 * ecClamp(el / dur, 0, 1));
  const v = from + (to - from) * (el >= dur ? 1 : q);
  const target = spNumber(to, lang, dec);
  const prefix = ecS(p.prefix, ''), suffix = ecS(p.suffix, '');
  const pos = ecXY(p, W, H, 0.5, 0.44);
  const want = ecN(p.size, 190) * u;
  const px = spFit(ctx, prefix + target + suffix, ecN(p.maxWidth, 0.9) * W, want, 900, family);
  spSetFont(ctx, px, 900, family);
  ctx.textBaseline = 'middle';
  ctx.textAlign = 'left';
  const digitW = Math.max(...'0123456789'.split('').map(d => ctx.measureText(d).width));
  /* places: one slot per character of the target; digits roll, the rest stand */
  const scale = Math.pow(10, dec);
  const iv = Math.abs(v) * scale;
  const slots = [];
  let place = 0;
  for (let i = target.length - 1; i >= 0; i--) {
    const ch = target[i];
    if (ch >= '0' && ch <= '9') { slots.unshift({ digit: true, place }); place++; }
    else slots.unshift({ digit: false, ch });
  }
  const widthOf = s => (s.digit ? digitW : ctx.measureText(s.ch).width);
  const pw = ctx.measureText(prefix).width, sw = ctx.measureText(suffix).width;
  const total = pw + slots.reduce((a, s) => a + widthOf(s), 0) + sw;
  let x = pos.x - total / 2;
  const enter = spSpring(el, 200, 20);
  ctx.save();
  ecAlpha(ctx, GA, ecClamp(enter * 1.5, 0, 1));
  ctx.translate(0, (1 - enter) * 30 * u);
  ctx.shadowColor = spMix(th.accent, th.accent, 0, 0.55);
  ctx.shadowBlur = 26 * u;
  ctx.fillStyle = ecS(p.numberColor, th.accent);
  if (prefix) { ctx.fillText(prefix, x, pos.y); x += pw; }
  const lh = px * 1.1;
  for (const s of slots) {
    const w = widthOf(s);
    if (!s.digit) {
      ctx.fillText(s.ch, x, pos.y);
      x += w; continue;
    }
    const colVal = iv / Math.pow(10, s.place);
    if (colVal < 1 && s.place > dec) {
      /* a leading digit not reached yet: fade in as the value grows into it */
      ctx.save(); ctx.globalAlpha *= ecClamp(colVal, 0, 1);
    } else ctx.save();
    const d = colVal % 10;
    const lo = Math.floor(d), frac = el >= dur ? 0 : d - lo;
    ctx.beginPath(); ctx.rect(x - 2, pos.y - lh / 2, w + 4, lh); ctx.clip();
    ctx.fillText(String(lo % 10), x + (digitW - ctx.measureText(String(lo % 10)).width) / 2, pos.y - frac * lh);
    if (frac > 0.001) ctx.fillText(String((lo + 1) % 10), x + (digitW - ctx.measureText(String((lo + 1) % 10)).width) / 2, pos.y + (1 - frac) * lh);
    ctx.restore();
    x += w;
  }
  if (suffix) ctx.fillText(suffix, x, pos.y);
  ctx.restore();
  if (ecS(p.label, '')) {
    const k = spSpring(el - 0.25, 200, 20);
    const lp = Math.max(30 * u, px * 0.24);
    const label = p.upper === false ? p.label : spUpper(p.label, lang);
    ctx.save();
    ecAlpha(ctx, GA, ecClamp(k, 0, 1));
    if ('letterSpacing' in ctx) ctx.letterSpacing = Math.round(lp * 0.14) + 'px';
    const lpx = spFit(ctx, label, 0.86 * W, lp, 700, family);
    ecText(ctx, label, pos.x, pos.y + px * 0.62 + lpx * 0.9 + (1 - k) * 16 * u, lpx, ecS(p.labelColor, th.ink), 'center', 700, family);
    if ('letterSpacing' in ctx) ctx.letterSpacing = '0px';
    ctx.restore();
  }
}

/* ---------- 4. statBars ---------- */
/* Labelled bars that grow one after another, values counting up with them,
   the highlighted one in the accent and the rest stepped back. */
function spStatBars(ctx, W, H, time, c, p, GA, opts, u) {
  const th = spTheme(p);
  const lang = spLang(opts, p);
  const family = spFontOf(p);
  const items = (Array.isArray(p.items) ? p.items : []).filter(it => it && typeof it.value === 'number');
  if (!items.length) return;
  const t0 = spAt(opts, c, p.at != null ? p.at : p.atSeconds, 0);
  const el = time - t0;
  if (el < 0) return;
  const pos = ecXY(p, W, H, 0.5, 0.45);
  const width = ecN(p.width, 0.84) * W;
  const left = pos.x - width / 2;
  const max = ecN(p.max, Math.max(...items.map(it => it.value)) || 1);
  const bh = ecN(p.barHeight, 64) * u;
  const lp = ecN(p.labelSize, 46) * u;
  const rowH = lp * 1.25 + bh + ecN(p.gap, 44) * u;
  const anyHi = items.some(it => it.highlight);
  const titleH = ecS(p.title, '') ? lp * 1.9 : 0;
  let y = pos.y - (items.length * rowH + titleH) / 2;
  if (titleH) {
    const k = spSpring(el, 200, 20);
    ctx.save(); ecAlpha(ctx, GA, ecClamp(k, 0, 1));
    const tp = spFit(ctx, p.title, width, lp * 1.15, 800, family);
    ecText(ctx, p.title, pos.x, y + tp * 0.6 + (1 - k) * 18 * u, tp, th.ink, 'center', 800, family);
    ctx.restore();
    y += titleH;
  }
  items.forEach((it, i) => {
    const start = spAt(opts, c, it.at, 0) > t0 ? spAt(opts, c, it.at, 0) : t0 + i * ecN(p.stagger, 0.14);
    const e = time - start;
    if (e < 0) { y += rowH; return; }
    const k = spSpring(e, 170, 19);
    const hi = it.highlight || !anyHi;
    const color = ecS(it.color, hi ? th.accent : spMix(th.ink, th.paper, 0.55, 1));
    ctx.save();
    ecAlpha(ctx, GA, ecClamp(k * 1.6, 0, 1));
    ctx.translate(0, (1 - ecClamp(k, 0, 1)) * 22 * u);
    const label = String(it.label || '');
    const lpx = spFit(ctx, label, width * 0.68, lp, 700, family);
    ecText(ctx, label, left, y + lpx * 0.55, lpx, hi ? th.ink : spMix(th.ink, th.paper, 0.35, 1), 'left', 700, family);
    const shown = it.value * ecClamp(spOut(e / 1.1), 0, 1);
    const valueText = ecS(p.prefix, '') + spNumber(shown, lang, ecN(p.decimals, 0)) + ecS(it.suffix, ecS(p.suffix, ''));
    ecText(ctx, valueText, left + width, y + lp * 0.55, lp * 1.05, hi ? th.accent : th.ink, 'right', 900, family);
    const by = y + lp * 1.25;
    ctx.fillStyle = spMix(th.ink, th.paper, 0.86, 1);
    spRoundRect(ctx, left, by, width, bh, bh / 2); ctx.fill();
    const fw = Math.max(bh, width * ecClamp(it.value / max, 0.012, 1) * ecClamp(k, 0, 1.02));
    if (hi && it.highlight) { ctx.shadowColor = color; ctx.shadowBlur = 24 * u; }
    ctx.fillStyle = color;
    spRoundRect(ctx, left, by, fw, bh, bh / 2); ctx.fill();
    ctx.restore();
    y += rowH;
  });
}

/* ---------- 5. screenTour ---------- */
/* A real screenshot in a browser or phone frame; the camera moves between
   focus stops on their words and a highlight box dims everything else. */
function spScreenTour(ctx, W, H, time, c, p, GA, opts, u) {
  const th = spTheme(p);
  const family = spFontOf(p);
  const img = getImage(p.src || p.url);
  const stopsParam = p.stops, hlParam = p.highlight;
  const t0 = spAt(opts, c, p.at != null ? p.at : p.atSeconds, 0);
  const el = time - t0;
  if (el < 0) return;
  const frame = ecS(p.frame, 'browser');
  const pos = ecXY(p, W, H, 0.5, 0.45);
  const vw = ecN(p.width, frame === 'phone' ? 0.56 : 0.88) * W;
  const vh = ecN(p.height, frame === 'phone' ? 1.18 : 1.05) * (frame === 'phone' ? vw : W * 0.88) * (frame === 'phone' ? 1 : 1);
  const bar = frame === 'browser' ? 64 * u : 0;
  const pad = frame === 'phone' ? 18 * u : 0;
  const boxW = vw + pad * 2, boxH = vh + bar + pad * 2;
  const enter = spSpring(el, 170, 20);
  ctx.save();
  ecAlpha(ctx, GA, ecClamp(enter * 1.5, 0, 1));
  ctx.translate(pos.x, pos.y + (1 - enter) * 60 * u);
  const sc = 0.92 + 0.08 * enter;
  ctx.scale(sc, sc);
  const bx = -boxW / 2, by = -boxH / 2;
  const radius = frame === 'phone' ? 70 * u : 28 * u;
  ctx.shadowColor = 'rgba(0,0,0,0.55)'; ctx.shadowBlur = 60 * u; ctx.shadowOffsetY = 24 * u;
  ctx.fillStyle = frame === 'phone' ? '#0B0B0D' : spMix(th.paper, '#FFFFFF', 0.08, 1);
  spRoundRect(ctx, bx, by, boxW, boxH, radius); ctx.fill();
  ctx.shadowColor = 'transparent'; ctx.shadowBlur = 0; ctx.shadowOffsetY = 0;
  if (frame === 'browser') {
    ['#FF5F57', '#FEBC2E', '#28C840'].forEach((col, i) => {
      ctx.fillStyle = col; ctx.beginPath(); ctx.arc(bx + 34 * u + i * 30 * u, by + bar / 2, 9 * u, 0, Math.PI * 2); ctx.fill();
    });
    const pillX = bx + 140 * u, pillW = boxW - 180 * u;
    ctx.fillStyle = spMix(th.paper, '#FFFFFF', 0.16, 1);
    spRoundRect(ctx, pillX, by + bar * 0.2, pillW, bar * 0.6, bar * 0.3); ctx.fill();
    if (ecS(p.urlText, ecS(p.address, ''))) {
      const at = ecS(p.urlText, p.address);
      const fp = spFit(ctx, at, pillW - 40 * u, 26 * u, 600, family);
      ecText(ctx, at, pillX + pillW / 2, by + bar / 2, fp, spMix(th.ink, th.paper, 0.25, 1), 'center', 600, family);
    }
  }
  const vx = bx + pad, vy = by + bar + pad;
  ctx.save();
  spRoundRect(ctx, vx, vy, vw, vh, frame === 'phone' ? radius - pad : (frame === 'browser' ? 0 : radius));
  ctx.clip();
  ctx.fillStyle = '#FFFFFF'; ctx.fillRect(vx, vy, vw, vh);
  if (img) {
    const iw = img.naturalWidth || img.width, ih = img.naturalHeight || img.height;
    /* the camera: focus stops in image space (0..1), eased between their times */
    const stops = (Array.isArray(stopsParam) && stopsParam.length ? stopsParam : [{ x: 0.5, y: 0, zoom: 1 }])
      .map((s, i) => ({ t: spAt(opts, c, s.at != null ? s.at : s.atSeconds, i * 1.5), x: ecN(s.x, 0.5), y: ecN(s.y, 0), z: Math.max(1, ecN(s.zoom, 1)) }))
      .sort((a, b) => a.t - b.t);
    let cam = stops[0];
    for (let i = 0; i < stops.length - 1; i++) {
      const a = stops[i], b = stops[i + 1];
      if (time >= b.t) cam = b;
      else if (time > a.t) {
        const f = spInOut((time - a.t) / Math.max(0.3, Math.min(1.2, b.t - a.t)));
        cam = { x: a.x + (b.x - a.x) * f, y: a.y + (b.y - a.y) * f, z: a.z + (b.z - a.z) * f };
        break;
      }
    }
    if (time >= stops[stops.length - 1].t) cam = stops[stops.length - 1];
    const base = vw / iw;                                   /* fit width */
    const s = base * cam.z;
    const dw = iw * s, dh = ih * s;
    let ox = vx + vw / 2 - cam.x * dw, oy = vy + vh * 0.5 - cam.y * dh;
    ox = Math.min(vx, Math.max(vx + vw - dw, ox));
    oy = Math.min(vy, Math.max(vy + vh - dh, oy));
    if (dh < vh) oy = vy;
    ctx.drawImage(img, ox, oy, dw, dh);
    /* highlight: a box in image space, everything else dimmed */
    const hl = hlParam;
    if (hl && typeof hl === 'object') {
      const ht = spAt(opts, c, hl.at != null ? hl.at : hl.atSeconds, 1);
      const k = spSpring(time - ht, 180, 20);
      if (k > 0) {
        const hx = ox + ecN(hl.x, 0.1) * dw, hy = oy + ecN(hl.y, 0.1) * dh, hw = ecN(hl.w, 0.4) * dw, hh = ecN(hl.h, 0.1) * dh;
        ctx.save();
        ctx.fillStyle = 'rgba(0,0,0,' + (0.55 * ecClamp(k, 0, 1)) + ')';
        ctx.beginPath(); ctx.rect(vx, vy, vw, vh);
        if (ctx.roundRect) ctx.roundRect(hx, hy, hw, hh, 14 * u); else ctx.rect(hx, hy, hw, hh);
        ctx.fill('evenodd');
        ctx.strokeStyle = th.accent; ctx.lineWidth = 6 * u;
        const grow = 1 + (1 - ecClamp(k, 0, 1)) * 0.15;
        ctx.translate(hx + hw / 2, hy + hh / 2); ctx.scale(grow, grow);
        spRoundRect(ctx, -hw / 2, -hh / 2, hw, hh, 14 * u); ctx.stroke();
        ctx.restore();
      }
    }
  } else {
    ecText(ctx, 'screenshot loading…', vx + vw / 2, vy + vh / 2, 30 * u, '#888888', 'center', 600, family);
  }
  ctx.restore();
  if (frame === 'phone') {
    ctx.fillStyle = '#0B0B0D';
    spRoundRect(ctx, -60 * u, by + pad + 14 * u, 120 * u, 34 * u, 17 * u); ctx.fill();
  }
  ctx.restore();
  /* the highlight's label sits under the frame, readable at phone size */
  const hl = hlParam;
  if (hl && ecS(hl.label, '')) {
    const ht = spAt(opts, c, hl.at != null ? hl.at : hl.atSeconds, 1);
    const k = spSpring(time - ht - 0.15, 200, 20);
    if (k > 0) {
      const lp = spFit(ctx, hl.label, 0.84 * W, 50 * u, 800, family);
      ctx.save();
      ecAlpha(ctx, GA, ecClamp(k, 0, 1));
      spSetFont(ctx, lp, 800, family);
      const lw = ctx.measureText(hl.label).width + lp * 1.4;
      const ly = pos.y + boxH / 2 + lp * 1.3 + (1 - k) * 20 * u;
      ctx.fillStyle = th.accent;
      spRoundRect(ctx, pos.x - lw / 2, ly - lp * 0.85, lw, lp * 1.7, lp * 0.85); ctx.fill();
      ecText(ctx, hl.label, pos.x, ly, lp, ecS(p.accentInk, (typeof T !== 'undefined' && T && T.accentInk) || '#1E120C'), 'center', 800, family);
      ctx.restore();
    }
  }
}

/* ---------- 6. chatStream ---------- */
/* A chat: the question lands, the assistant thinks, then its answer streams
   in token by token (showTokens tints each token, to show what a token is). */
function spChatStream(ctx, W, H, time, c, p, GA, opts, u) {
  const th = spTheme(p);
  const family = spFontOf(p);
  const t0 = spAt(opts, c, p.at != null ? p.at : p.atSeconds, 0);
  const el = time - t0;
  if (el < 0) return;
  const pos = ecXY(p, W, H, 0.5, 0.44);
  const width = ecN(p.width, 0.88) * W;
  const left = pos.x - width / 2;
  const fp = ecN(p.size, 52) * u;
  const prompt = ecS(p.prompt, ''), answer = ecS(p.answer, '');
  const ansAt = spAt(opts, c, p.answerAt != null ? p.answerAt : p.answerAtSeconds, 1.2);
  const speed = Math.max(4, ecN(p.speed, 26));
  spSetFont(ctx, fp, 600, family);
  const promptLines = spWrap(ctx, prompt, width * 0.72);
  /* tokens: words with their following space, long words cut in ~4-letter
     pieces (the way a tokenizer splits rare words) */
  const tokens = [];      /* {text, word}: pieces of one word share its index */
  let wordIndex = 0;
  answer.split(/(\s+)/).forEach(part => {
    if (!part) return;
    if (/^\s+$/.test(part)) { if (tokens.length) tokens[tokens.length - 1].text += part; return; }
    if (part.length > 7 && p.showTokens) { for (let i = 0; i < part.length; i += 4) tokens.push({ text: part.slice(i, i + 4), word: wordIndex }); }
    else tokens.push({ text: part, word: wordIndex });
    wordIndex++;
  });
  const shownChars = Math.max(0, (time - ansAt - 0.5) * speed);
  let acc = 0, shown = 0;
  for (; shown < tokens.length; shown++) { acc += tokens[shown].text.length; if (acc > shownChars) break; }
  const header = 76 * u;
  const lh = fp * 1.38;
  /* answer layout: tokens flowed into lines */
  /* lines break between words, never inside one (its token pieces stay together) */
  const lines = [[]];
  let lw = 0;
  const maxAns = width * 0.86;
  for (let i = 0; i < tokens.length;) {
    let j = i, groupW = 0;
    while (j < tokens.length && tokens[j].word === tokens[i].word) { groupW += ctx.measureText(tokens[j].text).width; j++; }
    if (lw + groupW > maxAns && lines[lines.length - 1].length) { lines.push([]); lw = 0; }
    for (let k = i; k < j; k++) {
      const tw = ctx.measureText(tokens[k].text).width;
      lines[lines.length - 1].push({ text: tokens[k].text, w: tw, i: k });
    }
    lw += groupW;
    i = j;
  }
  const visibleLines = lines.filter(l => l.some(tk => tk.i < shown)).length;
  const promptH = promptLines.length ? promptLines.length * lh + fp * 1.1 : 0;
  const ansH = Math.max(1, visibleLines) * lh + fp * 1.2;
  const total = header + 30 * u + promptH + 34 * u + ansH + 30 * u;
  const enter = spSpring(el, 170, 20);
  ctx.save();
  ecAlpha(ctx, GA, ecClamp(enter * 1.5, 0, 1));
  ctx.translate(0, (1 - enter) * 50 * u);
  const top = pos.y - total / 2;
  ctx.shadowColor = 'rgba(0,0,0,0.5)'; ctx.shadowBlur = 50 * u; ctx.shadowOffsetY = 20 * u;
  ctx.fillStyle = spMix(th.paper, '#FFFFFF', 0.07, 1);
  spRoundRect(ctx, left, top, width, total, 36 * u); ctx.fill();
  ctx.shadowColor = 'transparent'; ctx.shadowBlur = 0; ctx.shadowOffsetY = 0;
  /* header: assistant name with a live dot */
  ctx.fillStyle = th.accent; ctx.beginPath(); ctx.arc(left + 44 * u, top + header / 2, 10 * u, 0, Math.PI * 2); ctx.fill();
  ecText(ctx, ecS(p.assistant, 'Asistan'), left + 68 * u, top + header / 2, 34 * u, th.ink, 'left', 800, family);
  ctx.fillStyle = spMix(th.ink, th.paper, 0.85, 1); ctx.fillRect(left, top + header, width, Math.max(1, 2 * u));
  /* the question */
  let y = top + header + 30 * u;
  const pk = spSpring(el - 0.1, 220, 21);
  if (pk > 0 && promptLines.length) {
    spSetFont(ctx, fp, 600, family);
    const pw = Math.max(...promptLines.map(l => ctx.measureText(l).width)) + fp * 1.2;
    const px0 = left + width - 30 * u - pw;
    ctx.save();
    ctx.globalAlpha *= ecClamp(pk * 1.5, 0, 1);
    ctx.translate((1 - pk) * 40 * u, 0);
    ctx.fillStyle = th.accent;
    spRoundRect(ctx, px0, y, pw, promptH, 28 * u); ctx.fill();
    promptLines.forEach((l, i) => ecText(ctx, l, px0 + fp * 0.6, y + fp * 0.55 + lh * (i + 0.5), fp, (typeof T !== 'undefined' && T && T.accentInk) || '#1E120C', 'left', 650, family));
    ctx.restore();
  }
  y += promptH + (promptH ? 34 * u : 0);
  /* thinking dots, then the streamed answer */
  if (time >= ansAt) {
    if (shownChars <= 0) {
      for (let i = 0; i < 3; i++) {
        const b = 0.5 + 0.5 * Math.sin((time - ansAt) * 9 - i * 0.9);
        ctx.fillStyle = spMix(th.ink, th.paper, 0.3 + 0.4 * (1 - b), 1);
        ctx.beginPath(); ctx.arc(left + 50 * u + i * 30 * u, y + fp * 0.7 - b * 8 * u, 9 * u, 0, Math.PI * 2); ctx.fill();
      }
    } else {
      const tint = [0.16, 0.28];
      let cursor = null;
      lines.forEach((line, li) => {
        let x = left + 36 * u;
        const ly = y + fp * 0.6 + li * lh;
        line.forEach(tk => {
          if (tk.i >= shown) return;
          if (p.showTokens) {
            ctx.fillStyle = spMix(th.accent, th.paper, 1 - tint[tk.i % 2] * 2.2, 0.9);
            const inkW = ctx.measureText(tk.text.replace(/\s+$/, '')).width;
            spRoundRect(ctx, x - 3 * u, ly - fp * 0.62, inkW + 6 * u, fp * 1.24, 8 * u); ctx.fill();
          }
          ecText(ctx, tk.text, x, ly, fp, th.ink, 'left', 550, family);
          x += tk.w;
          cursor = { x, y: ly };
        });
      });
      if (cursor && shown < tokens.length && Math.floor((time - ansAt) * 2.4) % 2 === 0) {
        ctx.fillStyle = th.accent;
        ctx.fillRect(cursor.x + 4 * u, cursor.y - fp * 0.5, 5 * u, fp);
      }
    }
  }
  ctx.restore();
}

/* ---------- 7. particleText ---------- */
/* Thousands of particles fly in from the frame and settle into the word;
   the crisp word fades in over them once they land. */
const SP_PARTICLE_CACHE = new Map();
function spParticleTargets(text, px, weight, family, W, step) {
  const key = text + '|' + Math.round(px) + '|' + weight + '|' + family + '|' + Math.round(W) + '|' + step;
  if (SP_PARTICLE_CACHE.has(key)) return SP_PARTICLE_CACHE.get(key);
  const h = Math.ceil(px * 1.5), w = Math.ceil(W);
  let cv = null;
  if (typeof OffscreenCanvas !== 'undefined') cv = new OffscreenCanvas(w, h);
  else if (typeof document !== 'undefined') { cv = document.createElement('canvas'); cv.width = w; cv.height = h; }
  if (!cv) return [];
  const g = cv.getContext('2d');
  g.font = weight + ' ' + Math.round(px) + 'px ' + family;
  g.textAlign = 'center'; g.textBaseline = 'middle'; g.fillStyle = '#fff';
  g.fillText(text, w / 2, h / 2);
  const data = g.getImageData(0, 0, w, h).data;
  const pts = [];
  for (let y = 0; y < h; y += step) for (let x = 0; x < w; x += step) {
    if (data[(y * w + x) * 4 + 3] > 140) pts.push([x - w / 2, y - h / 2]);
  }
  SP_PARTICLE_CACHE.set(key, pts);
  if (SP_PARTICLE_CACHE.size > 24) SP_PARTICLE_CACHE.delete(SP_PARTICLE_CACHE.keys().next().value);
  return pts;
}
function spParticleText(ctx, W, H, time, c, p, GA, opts, u) {
  const th = spTheme(p);
  const lang = spLang(opts, p);
  const family = spFontOf(p);
  let text = ecS(p.text, '');
  if (!text) return;
  if (p.upper !== false) text = spUpper(text, lang);
  const t0 = spAt(opts, c, p.at != null ? p.at : p.atSeconds, 0);
  const el = time - t0;
  if (el < 0) return;
  const pos = ecXY(p, W, H, 0.5, 0.42);
  const px = spFit(ctx, text, 0.88 * W, ecN(p.size, 210) * u, 900, family);
  const step = Math.max(3, Math.round(ecN(p.density, 5) * u));
  const pts = spParticleTargets(text, px, 900, family, W, step);
  const dot = Math.max(2, step * 0.9);
  const settle = 1.05;
  ctx.save();
  for (let i = 0; i < pts.length; i++) {
    const r1 = spRand(i + 1), r2 = spRand(i + 7.3), r3 = spRand(i + 13.1);
    const ang = r1 * Math.PI * 2, dist = (0.25 + r2 * 0.55) * W;
    const sx = Math.cos(ang) * dist, sy = Math.sin(ang) * dist;
    const k = spSpring(el - r3 * 0.35, 130, 16);
    const x = pos.x + sx + (pts[i][0] - sx) * k;
    const y = pos.y + sy + (pts[i][1] - sy) * k;
    ctx.globalAlpha = GA * ecClamp(0.25 + k, 0, 1);
    ctx.fillStyle = k > 0.97 ? th.ink : th.accent;
    ctx.fillRect(x - dot / 2, y - dot / 2, dot, dot);
  }
  const crisp = ecClamp((el - settle) / 0.5, 0, 1);
  if (crisp > 0) {
    ctx.globalAlpha = GA * crisp;
    ecText(ctx, text, pos.x, pos.y, px, th.ink, 'center', 900, family);
  }
  ctx.restore();
}

/* ---------- 8. physicsTags ---------- */
/* Tags drop in one after another, bounce and come to rest stacked on a
   floor, each at its own small tilt. */
function spPhysicsTags(ctx, W, H, time, c, p, GA, opts, u) {
  const th = spTheme(p);
  const family = spFontOf(p);
  const tags = (Array.isArray(p.tags) ? p.tags : []).map(t => (typeof t === 'string' ? { text: t } : t || {})).filter(t => ecS(t.text, ''));
  if (!tags.length) return;
  const t0 = spAt(opts, c, p.at != null ? p.at : p.atSeconds, 0);
  const el = time - t0;
  if (el < 0) return;
  const fp = ecN(p.size, 48) * u;
  const floor = ecN(p.floor, 0.72) * H;
  const width = ecN(p.width, 0.9) * W;
  const palette = Array.isArray(p.colors) && p.colors.length ? p.colors : [th.accent, th.ink, th.accent2, spMix(th.accent, th.ink, 0.5, 1)];
  spSetFont(ctx, fp, 800, family);
  const padX = fp * 0.8, h = fp * 1.9;
  /* pack rows bottom-up, centred */
  const rows = [[]];
  let rw = 0;
  tags.forEach((t, i) => {
    const w = ctx.measureText(t.text).width + padX * 2;
    if (rw + w > width && rows[rows.length - 1].length) { rows.push([]); rw = 0; }
    rows[rows.length - 1].push({ t, w, i });
    rw += w + 14 * u;
  });
  let order = 0;
  rows.forEach((row, ri) => {
    const total = row.reduce((s, x) => s + x.w, 0) + 14 * u * (row.length - 1);
    let x = W / 2 - total / 2;
    const yRest = floor - h / 2 - ri * (h + 6 * u);
    row.forEach(cell => {
      const delay = order++ * ecN(p.stagger, 0.16);
      const e = el - delay;
      x += cell.w / 2;
      if (e > 0) {
        const fall = spBounce(e / 0.85);
        const drop = (1 - fall) * (yRest + h * 2);
        const tilt0 = (spRand(cell.i + 3) - 0.5) * 1.2, tilt1 = (spRand(cell.i + 9) - 0.5) * 0.22;
        const r = tilt1 + (tilt0 - tilt1) * (1 - spSpring(e - 0.2, 120, 12));
        const jitter = (spRand(cell.i + 21) - 0.5) * 10 * u;
        ctx.save();
        ecAlpha(ctx, GA, 1);
        ctx.translate(x + jitter, yRest - drop);
        ctx.rotate(r);
        const col = ecS(cell.t.color, palette[cell.i % palette.length]);
        ctx.shadowColor = 'rgba(0,0,0,0.4)'; ctx.shadowBlur = 16 * u; ctx.shadowOffsetY = 8 * u;
        ctx.fillStyle = col;
        spRoundRect(ctx, -cell.w / 2, -h / 2, cell.w, h, h / 2); ctx.fill();
        ctx.shadowColor = 'transparent';
        const lum = spHex(col); const dark = (lum[0] * 0.3 + lum[1] * 0.59 + lum[2] * 0.11) > 150;
        ecText(ctx, cell.t.text, 0, fp * 0.04, fp, dark ? '#1E120C' : '#FFFFFF', 'center', 800, family);
        ctx.restore();
      }
      x += cell.w / 2 + 14 * u;
    });
  });
}

/* ---------- 9. globeArcs ---------- */
/* A dotted globe turning slowly; arcs rise between places one after another
   and the places pulse where they land. */
function spGlobeArcs(ctx, W, H, time, c, p, GA, opts, u) {
  const th = spTheme(p);
  const family = spFontOf(p);
  const t0 = spAt(opts, c, p.at != null ? p.at : p.atSeconds, 0);
  const el = time - t0;
  if (el < 0) return;
  const pos = ecXY(p, W, H, 0.5, 0.44);
  const R = ecN(p.radius, 0.38) * Math.min(W, H);
  const enter = spSpring(el, 140, 18);
  const lon0 = (ecN(p.centerLon, 20) + ecN(p.rotate, 6) * el) * Math.PI / 180;
  const tilt = ecN(p.tilt, 18) * Math.PI / 180;
  const proj = (lat, lon, lift) => {
    const la = lat * Math.PI / 180, lo = lon * Math.PI / 180 - lon0;
    let x = Math.cos(la) * Math.sin(lo), y = Math.sin(la), z = Math.cos(la) * Math.cos(lo);
    const y2 = y * Math.cos(tilt) - z * Math.sin(tilt), z2 = y * Math.sin(tilt) + z * Math.cos(tilt);
    const r = R * (1 + (lift || 0)) * (0.85 + 0.15 * enter);
    return { x: pos.x + x * r, y: pos.y - y2 * r, z: z2 };
  };
  ctx.save();
  ecAlpha(ctx, GA, ecClamp(enter * 1.4, 0, 1));
  const glow = ctx.createRadialGradient(pos.x, pos.y, R * 0.2, pos.x, pos.y, R * 1.25);
  glow.addColorStop(0, spMix(th.accent, th.paper, 0.75, 0.25)); glow.addColorStop(1, spMix(th.accent, th.paper, 1, 0));
  ctx.fillStyle = glow; ctx.beginPath(); ctx.arc(pos.x, pos.y, R * 1.25, 0, Math.PI * 2); ctx.fill();
  const stepDeg = ecN(p.dotStep, 5);
  for (let lat = -80; lat <= 80; lat += stepDeg) {
    const n = Math.max(1, Math.round(360 / stepDeg * Math.cos(lat * Math.PI / 180)));
    for (let k = 0; k < n; k++) {
      const q = proj(lat, k * 360 / n, 0);
      if (q.z < -0.05) continue;
      ctx.fillStyle = spMix(th.ink, th.accent, 0.25 * q.z, 0.22 + 0.7 * q.z);
      const d = (2.4 + 2.6 * q.z) * u;
      ctx.fillRect(q.x - d / 2, q.y - d / 2, d, d);
    }
  }
  const points = Array.isArray(p.points) ? p.points : [];
  const arcs = Array.isArray(p.arcs) ? p.arcs : [];
  const idx = ref => (typeof ref === 'number' ? ref : points.findIndex(pt => pt && pt.label === ref));
  arcs.forEach((pair, ai) => {
    const a = points[idx(pair[0])], b = points[idx(pair[1])];
    if (!a || !b) return;
    const start = spAt(opts, c, pair.at != null ? pair.at : (Array.isArray(pair) ? pair[2] : null), 0.5 + ai * 0.45);
    const k = spOut((time - start) / 1.1);
    if (k <= 0) return;
    const va = [Math.cos(a.lat * Math.PI / 180) * Math.cos(a.lon * Math.PI / 180), Math.sin(a.lat * Math.PI / 180), Math.cos(a.lat * Math.PI / 180) * Math.sin(a.lon * Math.PI / 180)];
    const vb = [Math.cos(b.lat * Math.PI / 180) * Math.cos(b.lon * Math.PI / 180), Math.sin(b.lat * Math.PI / 180), Math.cos(b.lat * Math.PI / 180) * Math.sin(b.lon * Math.PI / 180)];
    const dot = ecClamp(va[0] * vb[0] + va[1] * vb[1] + va[2] * vb[2], -1, 1);
    const om = Math.acos(dot) || 1e-6;
    const N = 48;
    ctx.strokeStyle = th.accent; ctx.lineWidth = 4 * u; ctx.lineCap = 'round';
    ctx.shadowColor = th.accent; ctx.shadowBlur = 12 * u;
    ctx.beginPath();
    let head = null;
    for (let i = 0; i <= N * k; i++) {
      const f = i / N;
      const s1 = Math.sin((1 - f) * om) / Math.sin(om), s2 = Math.sin(f * om) / Math.sin(om);
      const v = [va[0] * s1 + vb[0] * s2, va[1] * s1 + vb[1] * s2, va[2] * s1 + vb[2] * s2];
      const lat = Math.asin(ecClamp(v[1], -1, 1)) * 180 / Math.PI, lon = Math.atan2(v[2], v[0]) * 180 / Math.PI;
      const q = proj(lat, lon, Math.sin(Math.PI * f) * 0.22 * (om / Math.PI + 0.3));
      if (i === 0) ctx.moveTo(q.x, q.y); else ctx.lineTo(q.x, q.y);
      head = q;
    }
    ctx.stroke();
    ctx.shadowBlur = 0;
    if (head && k < 1) { ctx.fillStyle = '#FFFFFF'; ctx.beginPath(); ctx.arc(head.x, head.y, 7 * u, 0, Math.PI * 2); ctx.fill(); }
  });
  points.forEach((pt, i) => {
    const q = proj(ecN(pt.lat, 0), ecN(pt.lon, 0), 0);
    if (q.z < 0) return;
    const pulse = ((el * 0.9 + i * 0.37) % 1);
    ctx.strokeStyle = spMix(th.accent, th.accent, 0, 1 - pulse); ctx.lineWidth = 3 * u;
    ctx.beginPath(); ctx.arc(q.x, q.y, 8 * u + pulse * 26 * u, 0, Math.PI * 2); ctx.stroke();
    ctx.fillStyle = th.accent; ctx.beginPath(); ctx.arc(q.x, q.y, 8 * u, 0, Math.PI * 2); ctx.fill();
    if (ecS(pt.label, '')) {
      const lp = ecN(p.labelSize, 40) * u;
      spSetFont(ctx, lp, 800, family);
      const lw = ctx.measureText(pt.label).width + lp;
      ctx.fillStyle = spMix(th.paper, '#000000', 0.2, 0.85);
      spRoundRect(ctx, q.x + 18 * u, q.y - lp * 0.8, lw, lp * 1.6, lp * 0.8); ctx.fill();
      ecText(ctx, pt.label, q.x + 18 * u + lp / 2, q.y, lp, th.ink, 'left', 800, family);
    }
  });
  ctx.restore();
}

/* ---------- 10. deviceShowcase ---------- */
/* A phone that turns toward the viewer in true perspective, or a laptop
   whose lid opens, with a real screenshot on the screen. */
function spDeviceShowcase(ctx, W, H, time, c, p, GA, opts, u) {
  const th = spTheme(p);
  const img = getImage(p.src || p.url);
  const t0 = spAt(opts, c, p.at != null ? p.at : p.atSeconds, 0);
  const el = time - t0;
  if (el < 0) return;
  const device = ecS(p.device, 'phone');
  const pos = ecXY(p, W, H, 0.5, 0.46);
  const s = spSpring(el, 70, 11);
  const bob = p.float === false ? 0 : Math.sin(el * 1.4) * 10 * u * ecClamp(el - 1, 0, 1);
  const focal = 1400 * u;
  ctx.save();
  ecAlpha(ctx, GA, ecClamp(el * 3, 0, 1));
  if (device === 'phone') {
    const pw = ecN(p.width, 0.62) * W, ph = pw * 2.05;
    const ang = (ecN(p.angle, -58) * (1 - s)) * Math.PI / 180;
    const map = (fx, fy) => {
      const x = (fx - 0.5) * pw, y = (fy - 0.5) * ph;
      const z = x * Math.sin(ang);
      const k = focal / (focal + z);
      return { x: pos.x + x * Math.cos(ang) * k, y: pos.y + bob + y * k };
    };
    const tl = map(0, 0), tr = map(1, 0), br = map(1, 1), bl = map(0, 1);
    ctx.shadowColor = 'rgba(0,0,0,0.55)'; ctx.shadowBlur = 70 * u; ctx.shadowOffsetY = 30 * u;
    ctx.fillStyle = '#0B0B0D';
    ctx.beginPath(); ctx.moveTo(tl.x, tl.y); ctx.lineTo(tr.x, tr.y); ctx.lineTo(br.x, br.y); ctx.lineTo(bl.x, bl.y); ctx.closePath(); ctx.fill();
    ctx.shadowColor = 'transparent';
    ctx.strokeStyle = spMix(th.ink, '#888888', 0.6, 0.6); ctx.lineWidth = 3 * u; ctx.stroke();
    const inset = 0.035;
    const screenMap = (fx, fy) => map(inset + fx * (1 - 2 * inset), inset * 0.5 + fy * (1 - inset));
    ctx.save();
    const a = screenMap(0, 0), b = screenMap(1, 0), cc = screenMap(1, 1), d = screenMap(0, 1);
    ctx.beginPath(); ctx.moveTo(a.x, a.y); ctx.lineTo(b.x, b.y); ctx.lineTo(cc.x, cc.y); ctx.lineTo(d.x, d.y); ctx.closePath(); ctx.clip();
    ctx.fillStyle = '#FFFFFF'; ctx.fill();
    if (img) {
      const iw = img.naturalWidth || img.width, ih = img.naturalHeight || img.height;
      const n = 48, crop = Math.min(ih, iw * (ph / pw));
      for (let i = 0; i < n; i++) {
        const p0 = screenMap(i / n, 0), p1 = screenMap((i + 1) / n, 0), q0 = screenMap(i / n, 1);
        ctx.drawImage(img, i * iw / n, 0, iw / n + 0.5, crop, p0.x, p0.y, Math.max(0.5, p1.x - p0.x + 0.8), Math.max(0.5, q0.y - p0.y));
      }
    }
    /* the far side darkens as it turns away */
    const shade = Math.abs(Math.sin(ang)) * 0.55;
    if (shade > 0.01) {
      const g = ctx.createLinearGradient(a.x, 0, b.x, 0);
      g.addColorStop(ang < 0 ? 0 : 1, 'rgba(0,0,0,' + shade + ')'); g.addColorStop(ang < 0 ? 1 : 0, 'rgba(0,0,0,0)');
      ctx.fillStyle = g; ctx.fillRect(Math.min(a.x, d.x), Math.min(a.y, b.y), Math.abs(b.x - a.x) + 2, Math.abs(d.y - a.y) + 2);
    }
    ctx.restore();
    const n0 = map(0.42, 0.012), n1 = map(0.58, 0.012);
    ctx.fillStyle = '#0B0B0D'; spRoundRect(ctx, n0.x, n0.y, n1.x - n0.x, 30 * u, 15 * u); ctx.fill();
  } else {
    /* laptop: the lid turns about its bottom edge from closed to open */
    const lw = ecN(p.width, 0.9) * W, lh = lw * 0.64;
    const open = (90 - 85 * s) * Math.PI / 180;
    const baseY = pos.y + lh * 0.42 + bob;
    const map = (fx, fy) => {
      const x = (fx - 0.5) * lw, yy = (1 - fy) * lh;
      const y = -yy * Math.cos(open), z = -yy * Math.sin(open);
      const k = focal / (focal + z + 300 * u);
      return { x: pos.x + x * k, y: baseY + y * k };
    };
    ctx.fillStyle = spMix(th.ink, '#9A9A9A', 0.7, 1);
    const bw = lw * 1.12;
    ctx.beginPath(); ctx.moveTo(pos.x - lw / 2 * 0.98, baseY); ctx.lineTo(pos.x + lw / 2 * 0.98, baseY);
    ctx.lineTo(pos.x + bw / 2, baseY + 34 * u); ctx.lineTo(pos.x - bw / 2, baseY + 34 * u); ctx.closePath(); ctx.fill();
    const tl = map(0, 0), tr = map(1, 0), br = map(1, 1), bl = map(0, 1);
    ctx.fillStyle = '#111114';
    ctx.beginPath(); ctx.moveTo(tl.x, tl.y); ctx.lineTo(tr.x, tr.y); ctx.lineTo(br.x, br.y); ctx.lineTo(bl.x, bl.y); ctx.closePath(); ctx.fill();
    if (img && tl.y < bl.y - 2) {
      const iw = img.naturalWidth || img.width, ih = img.naturalHeight || img.height;
      const inset = 0.03, n = 36;
      const crop = Math.min(ih, iw * (lh / lw));
      for (let i = 0; i < n; i++) {
        const f0 = inset + (i / n) * (1 - 2 * inset), f1 = inset + ((i + 1) / n) * (1 - 2 * inset);
        const a = map(0.03, f0), b = map(0.97, f0), d = map(0.03, f1);
        ctx.drawImage(img, 0, i * crop / n, iw, crop / n + 0.5, a.x, a.y, b.x - a.x, Math.max(0.5, d.y - a.y + 0.8));
      }
    }
  }
  ctx.restore();
}

/* ---------- 11. videoClip ---------- */
/* Footage (an AI-generated clip, B-roll) played frame by frame from the
   still frames import_video wrote: the frame for any time is known, so the
   render stays deterministic. Fills its box (cover) or fits it (contain),
   drifts in slowly (kenBurns) and can be dimmed under text. */
function spVideoClip(ctx, W, H, time, c, p, GA, opts, u) {
  const frames = Array.isArray(p.frames) ? p.frames.filter(f => typeof f === 'string') : [];
  const fps = Math.max(1, ecN(p.fps, 24));
  const speed = ecN(p.speed, 1);
  const fit = ecS(p.fit, 'cover'), zoom = ecN(p.zoom, 0.08), kenBurns = p.kenBurns !== false;
  const focusX = ecN(p.focusX, 0.5), focusY = ecN(p.focusY, 0.5);
  const dim = ecClamp(ecN(p.dim, 0), 0, 1), loop = !!p.loop;
  const t0 = spAt(opts, c, p.at != null ? p.at : p.atSeconds, 0);
  const el = time - t0;
  if (el < 0 || !frames.length) return;
  let i = Math.floor(el * fps * speed + 1e-6);
  i = loop ? ((i % frames.length) + frames.length) % frames.length : Math.min(frames.length - 1, Math.max(0, i));
  /* Live playback asks for frames faster than the browser decodes them:
     load the next second ahead, and while frame i is not ready show the
     nearest earlier one that is (never a black box: that flashed). */
  for (let k = 1; k <= Math.ceil(fps); k++) getImage(frames[Math.min(frames.length - 1, i + k)]);
  let img = getImage(frames[i]);
  for (let k = i - 1; !img && k >= 0 && k >= i - 2 * fps; k--) img = getImage(frames[k]);
  /* the box: full frame unless width / height (0..1 of the frame) are given */
  const pos = ecXY(p, W, H, 0.5, 0.5);
  const bw = ecN(p.width, 1) * W, bh = ecN(p.height, ecN(p.width, 0) ? ecN(p.width, 1) * W * 9 / 16 / H : 1) * H;
  const radius = ecN(p.radius, bw >= W - 1 ? 0 : 28) * u;
  const x = pos.x - bw / 2, y = pos.y - bh / 2;
  ctx.save();
  ecAlpha(ctx, GA, 1);
  spRoundRect(ctx, x, y, bw, bh, radius);
  ctx.clip();
  if (img) {
    const iw = img.naturalWidth || img.width, ih = img.naturalHeight || img.height;
    const sc = (fit === 'contain' ? Math.min(bw / iw, bh / ih) : Math.max(bw / iw, bh / ih));
    const dur = Math.max(0.1, ecN(c.end, t0 + 5) - t0);
    const kb = kenBurns ? 1 + zoom * spInOut(el / dur) : 1;
    const dw = iw * sc * kb, dh = ih * sc * kb;
    const fx = focusX, fy = focusY;
    ctx.drawImage(img, pos.x - dw * fx, pos.y - dh * fy, dw, dh);
  } else {
    ctx.fillStyle = '#000000'; ctx.fillRect(x, y, bw, bh);
  }
  if (dim > 0) {
    /* darker toward the bottom, where captions and titles sit */
    const g = ctx.createLinearGradient(0, y, 0, y + bh);
    g.addColorStop(0, 'rgba(0,0,0,' + (dim * 0.45) + ')');
    g.addColorStop(1, 'rgba(0,0,0,' + dim + ')');
    ctx.fillStyle = g; ctx.fillRect(x, y, bw, bh);
  }
  ctx.restore();
}

function drawShowpiece(ctx, W, H, time, prog, c, p, GA, opts) {
  const u = Math.min(W, H) / 1080;
  ctx.save();
  try {
    switch (c.componentId) {
      case 'heroTitle': spHeroTitle(ctx, W, H, time, c, p, GA, opts, u); break;
      case 'kineticType': spKineticType(ctx, W, H, time, c, p, GA, opts, u); break;
      case 'odometer': spOdometer(ctx, W, H, time, c, p, GA, opts, u); break;
      case 'statBars': spStatBars(ctx, W, H, time, c, p, GA, opts, u); break;
      case 'screenTour': spScreenTour(ctx, W, H, time, c, p, GA, opts, u); break;
      case 'chatStream': spChatStream(ctx, W, H, time, c, p, GA, opts, u); break;
      case 'particleText': spParticleText(ctx, W, H, time, c, p, GA, opts, u); break;
      case 'physicsTags': spPhysicsTags(ctx, W, H, time, c, p, GA, opts, u); break;
      case 'globeArcs': spGlobeArcs(ctx, W, H, time, c, p, GA, opts, u); break;
      case 'deviceShowcase': spDeviceShowcase(ctx, W, H, time, c, p, GA, opts, u); break;
      case 'videoClip': spVideoClip(ctx, W, H, time, c, p, GA, opts, u); break;
    }
  } finally {
    ctx.restore();
  }
}

/* The same motion core for the scenes an agent writes itself (sw in a code
   overlay), so a hand-made scene moves like the showpieces (sw.spring was
   already there and is kept as it is). Never overwrite a toolkit name. */
if (typeof SWDraw === 'object') Object.assign(SWDraw, Object.fromEntries(Object.entries({
  /* The delay of the i-th part of a staggered entrance, in seconds (ms
     apart, default 60): parts arrive one after another, not all at once. */
  stagger: (i, ms) => i * ecN(ms, 60) / 1000,
  /* A dropped ball's bounce, 0..1 → 0..1, settling at 1. */
  bounce: t => spBounce(t),
  /* The largest font size (up to px) at which text fits maxW px wide, in
     weight and font: text that fits the frame instead of running off it. */
  fit: (ctx, text, maxW, px, weight, font) => spFit(ctx, text, maxW, px, weight, font),
  /* A number grouped and rounded for the language: number(5e9, 'tr') is
     "5.000.000.000", number(0.5, 'tr', 1) is "0,5". */
  number: (n, lang, decimals) => spNumber(n, lang, decimals),
  /* Capitals for the language: upper('istanbul', 'tr') is "İSTANBUL". */
  upper: (text, lang) => spUpper(text, lang),
  /* A sentence in n lines of near-equal length (n 1 or 2). */
  balance: (text, n) => spBalance(text, n)
}).filter(([name]) => !(name in SWDraw))));

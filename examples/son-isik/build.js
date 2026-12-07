/*
 * Build “Son Işık” — a 9:16, Turkish-narrated short about an old lighthouse
 * keeper’s last night: five places with depth (sw.space), the keeper standing
 * in each, under the golden film look.
 *
 *   screenwords run examples/son-isik/build.js --project examples/son-isik --new
 */
const FONT = "'Iowan Old Style', 'Palatino', Georgia, serif";
const PALETTE = {
  paper: '#08141F',
  ink: '#F5E3C2',
  accent: '#F3B467',
  accent2: '#4A8DA1',
  accentInk: '#08141F'
};

const LINES = [
  'Sahilin ucunda son bir fener duruyordu.',
  'Kırk yıl boyunca Nuri Bey aynı merdivenleri tırmandı.',
  'Bu gece son ışığı yakacak, sabah denize veda edecekti.',
  'Rüzgâr camları titretti; lamba sabırla yandı.',
  'Işık, karanlıkta denize uzandı.',
  'Deftere son satırı yazdı: Işık sürecek.',
  'Sabahın ilk kırmızısı denize düştü.',
  'Kapıyı kapattı; fener otomatikti, deniz o geceyi hatırladı.'
];

/* Every scene is a place with depth (sw.space): a ground running back to a
   horizon, the keeper standing on something in it at his distance, lit
   from one side. The lighthouse is drawn the same way in the two scenes
   that show it. */
const TOWER = String.raw`
const tower = (ctx, p, lit, glow, size) => {
  const u = p.scale * size, h = 860 * u, wb = 150 * u, wt = 96 * u, x = p.x, y = p.y;
  const band = (y0, y1, col) => {
    const w0 = wb + (wt - wb) * (y - y0) / h, w1 = wb + (wt - wb) * (y - y1) / h;
    ctx.fillStyle = col;
    ctx.beginPath(); ctx.moveTo(x - w0 / 2, y0); ctx.lineTo(x + w0 / 2, y0); ctx.lineTo(x + w1 / 2, y1); ctx.lineTo(x - w1 / 2, y1); ctx.closePath(); ctx.fill();
  };
  for (let i = 0; i < 5; i++) band(y - h * i / 5, y - h * (i + 1) / 5, i % 2 ? '#F4EFE6' : '#C8553D');
  /* the side away from the light */
  ctx.save(); ctx.globalAlpha = 0.22; ctx.fillStyle = '#0B1B33';
  ctx.beginPath(); ctx.moveTo(x, y); ctx.lineTo(x + wb / 2, y); ctx.lineTo(x + wt / 2, y - h); ctx.lineTo(x, y - h); ctx.closePath(); ctx.fill(); ctx.restore();
  ctx.fillStyle = '#2F3B4C'; ctx.fillRect(x - wt * 0.78, y - h - 14 * u, wt * 1.56, 14 * u);
  ctx.fillStyle = lit ? '#FFE9A8' : '#B9D3E0'; ctx.fillRect(x - wt * 0.42, y - h - 104 * u, wt * 0.84, 90 * u);
  ctx.strokeStyle = '#2F3B4C'; ctx.lineWidth = Math.max(2, 5 * u);
  ctx.strokeRect(x - wt * 0.42, y - h - 104 * u, wt * 0.84, 90 * u);
  ctx.beginPath(); ctx.moveTo(x, y - h - 104 * u); ctx.lineTo(x, y - h - 14 * u); ctx.stroke();
  ctx.fillStyle = '#C8553D';
  ctx.beginPath(); ctx.moveTo(x - wt * 0.56, y - h - 104 * u); ctx.lineTo(x + wt * 0.56, y - h - 104 * u); ctx.lineTo(x, y - h - 168 * u); ctx.closePath(); ctx.fill();
  ctx.fillStyle = '#3A2B22'; ctx.beginPath(); ctx.roundRect(x - 22 * u, y - 82 * u, 44 * u, 82 * u, [22 * u, 22 * u, 0, 0]); ctx.fill();
  return { x, y: y - h - 60 * u, r: glow * u };
};
`;

/* A Short shows its picture between y 250 and 1040 and its captions under
   that: every place has its front line near y 1050, so what happens in it
   is above the captions and the ground runs on beneath them. */
const CODE_OPENING = TOWER + String.raw`
const t = localTime, D = params.duration;
const s = sw.space(ctx, { horizon: 0.34, front: 0.56, depth: 1500, light: 0.6, haze: '#F2A968', hazeAmount: 0.85, camera: { x: sw.lerp(-50, 50, sw.easeInOut(t / D)) } });
s.sky(['#27356F', '#7B5AA6', '#F5A867']);
sw.fx.glow(ctx, { x: 330, y: s.horizon - 10, r: 240, color: '#FFD9A0', time: t, pulse: 0.03 });
s.floor({ color: '#1F6F8C', lines: 16, lineColor: '#BFE6EE', every: 200 });
s.box({ x: 1080, z: 1300, w: 900, d: 520, h: 50, color: '#6B5A4E', top: '#8F7B68' });
let lamp = null;
s.thing({ x: 1200, z: 1560, y: 50 }, (c, p) => { lamp = tower(c, p, true, 110, 1.45); });
s.figure({ cast: 'keeper', x: 900, z: 1340, y: 50, scale: 0.9, view: 'side', facing: 1, pose: 'walk', walkAmount: 0.5, distant: true });
s.paint();
sw.fx.glow(ctx, { x: lamp.x, y: lamp.y, r: lamp.r, color: '#FFE9A8', time: t, pulse: 0.08 });
sw.fx.rays(ctx, { x: lamp.x, y: lamp.y, angle: 196 + Math.sin(t * 0.5) * 10, spread: 14, count: 2, length: 1100, color: '#FFE9A8', time: t, intensity: 0.32 });
const a = sw.easeOut(t / 1.2);
ctx.globalAlpha = a;
/* the title on the open sky, left of the tower */
ctx.textAlign = 'left';
ctx.fillStyle = '#FFF4DC';
ctx.font = '800 104px ' + params.font;
ctx.fillText(params.title, 130, 360 + (1 - a) * 30);
ctx.font = '500 42px ' + params.font;
ctx.fillStyle = '#FFE1B0';
ctx.fillText(params.subtitle, 134, 430 + (1 - a) * 30);
`;

const CODE_STAIRS = String.raw`
const t = localTime, D = params.duration, q = sw.clamp(t / D, 0, 1);
const s = sw.space(ctx, { horizon: 0.27, front: 0.55, depth: 1100, light: -0.7, haze: '#E9C593', hazeAmount: 0.3, camera: { x: sw.lerp(-30, 90, q) } });
s.floor({ color: '#A07C57', lines: 7, lineColor: '#75573B' });
s.wall({ z: 640, color: '#D3B288' });
/* the window the evening comes in by */
s.thing({ x: 220, z: 636, y: 330 }, (c, p) => {
  const w = 220 * p.scale, h = 330 * p.scale;
  c.fillStyle = '#7FB4D4';
  c.beginPath(); c.moveTo(p.x - w / 2, p.y); c.lineTo(p.x - w / 2, p.y - h * 0.6); c.quadraticCurveTo(p.x, p.y - h * 1.1, p.x + w / 2, p.y - h * 0.6); c.lineTo(p.x + w / 2, p.y); c.closePath(); c.fill();
  c.strokeStyle = '#7A5A3C'; c.lineWidth = 14 * p.scale; c.stroke();
  c.beginPath(); c.moveTo(p.x, p.y); c.lineTo(p.x, p.y - h * 0.84); c.stroke();
  sw.fx.rays(c, { x: p.x, y: p.y - h * 0.45, angle: 58, spread: 22, count: 3, length: 620, color: '#FFF1CF', time: t, intensity: 0.3 });
});
const st = s.stairs({ x: 250, z: 230, width: 260, steps: 7, rise: 48, run: 96, dir: 'right', color: '#B88F64' });
/* he climbs: from one tread to the next, a foot on each */
const f = q * 5.4, i = Math.floor(f), u = sw.easeInOut(f - i);
const a = st.step(i), b = st.step(i + 1);
s.figure({ cast: 'keeper', x: sw.lerp(a.x, b.x, u), z: a.z, y: sw.lerp(a.y, b.y, u), scale: 1.45, view: 'side', facing: 1, pose: 'walk', walkAmount: 0.7, cadence: 1.2, emotion: 'focused', stoop: 0.12 });
s.paint();
sw.fx.dust(ctx, { x: 100, y: 300, w: 760, h: 620, count: 40, color: '#FFF4D8', time: t, seed: 11 });
`;

const CODE_LAMP = String.raw`
const t = localTime, D = params.duration;
const on = sw.easeOut((t - 1.0) / 1.4);
const s = sw.space(ctx, { horizon: 0.27, front: 0.55, depth: 1100, light: 0.5, haze: '#F0C999', hazeAmount: 0.3 });
s.sky(['#27356F', '#6E5AA0', '#EFA06A']);
s.floor({ color: '#80603F', lines: 6, lineColor: '#5E4329' });
/* the lamp room's glass: posts and a sill, the evening behind them */
s.wall({ z: 720, h: 110, color: '#5A667A' });
for (let n = 0; n < 7; n++) s.wall({ x: -260 + n * 270, z: 716, w: 30, h: 900, color: '#4A566B' });
const base = s.box({ x: 730, z: 330, w: 240, d: 240, h: 230, color: '#6A778A', top: '#93A0B2' });
let lens = null;
s.thing({ x: base.x, z: base.z, y: base.y }, (c, p) => {
  const r = 135 * p.scale;
  lens = { x: p.x, y: p.y - r, r };
  c.fillStyle = sw.mix('#A9CFE0', '#FFE9A0', on);
  c.beginPath(); c.ellipse(p.x, p.y - r, r * 0.8, r, 0, 0, Math.PI * 2); c.fill();
  c.strokeStyle = sw.mix('#E8F4FA', '#FFF8DC', on); c.lineWidth = 7 * p.scale;
  for (let n = 1; n <= 4; n++) { c.beginPath(); c.ellipse(p.x, p.y - r, r * 0.8 * n / 4, r * n / 4, 0, 0, Math.PI * 2); c.stroke(); }
});
const reach = s.at(base.x - 150, base.z, base.y + 150);
s.figure({ cast: 'keeper', x: 370, z: 300, scale: 1.6, view: 'side', facing: 1, pose: 'point', pointAt: { x: reach.x, y: reach.y }, emotion: 'focused' });
s.paint();
if (on > 0) {
  ctx.globalAlpha = on;
  sw.fx.rays(ctx, { x: lens.x + lens.r * 0.5, y: lens.y, angle: -8, spread: 14, count: 3, length: 700, color: '#FFF1C4', time: t, intensity: 0.5 });
  sw.fx.glow(ctx, { x: lens.x, y: lens.y, r: lens.r * 1.5, color: '#FFE9A8', time: t, pulse: 0.06 });
}
`;

const CODE_LOG = String.raw`
const t = localTime, D = params.duration;
const s = sw.space(ctx, { horizon: 0.27, front: 0.55, depth: 1100, light: -0.5, haze: '#E9C593', hazeAmount: 0.3 });
s.floor({ color: '#8F6C4B', lines: 6, lineColor: '#6B4D33' });
s.wall({ z: 700, color: '#D6B88E' });
/* shelves on the wall: forty years of logs */
for (let r = 0; r < 2; r++) {
  s.wall({ x: 610, z: 696, y: 300 + r * 200, w: 520, h: 18, color: '#7A5A3C' });
  for (let n = 0; n < 10; n++) s.wall({ x: 624 + n * 50, z: 694, y: 318 + r * 200, w: 38, h: 110 + (n * 37 % 44), color: ['#8C3B2E', '#2F5D7C', '#C99A3B', '#4B6B4A'][(n + r) % 4] });
}
const desk = s.box({ x: 520, z: 180, w: 640, d: 230, h: 230, color: '#6B4A32', top: '#8E6848' });
/* the open log on the desk, and the lamp at its far end */
s.quad([[desk.x - 170, desk.z - 70, desk.y], [desk.x + 60, desk.z - 70, desk.y], [desk.x + 60, desk.z + 60, desk.y], [desk.x - 170, desk.z + 60, desk.y]], '#FBF3DC', desk.z - 1);
let flame = null;
s.thing({ x: desk.x + 250, z: desk.z, y: desk.y }, (c, p) => {
  c.fillStyle = '#3A4558'; c.fillRect(p.x - 24 * p.scale, p.y - 18 * p.scale, 48 * p.scale, 18 * p.scale);
  c.fillStyle = '#FFD772'; c.beginPath(); c.ellipse(p.x, p.y - 66 * p.scale, 26 * p.scale, 48 * p.scale, 0, 0, Math.PI * 2); c.fill();
  flame = { x: p.x, y: p.y - 66 * p.scale };
});
s.figure({ cast: 'keeper', x: 440, z: 440, scale: 1.7, seated: true, pose: 'think', emotion: 'thinking' });
s.paint();
sw.fx.glow(ctx, { x: flame.x, y: flame.y, r: 120, color: '#FFE3A0', time: t, pulse: 0.07 });
/* the line he writes, shown as he writes it */
const wrote = sw.easeOut((t - 0.8) / 1.6);
ctx.globalAlpha = wrote;
ctx.fillStyle = '#FBF3DC';
ctx.beginPath(); ctx.roundRect(150, 270, 780, 150, 22); ctx.fill();
ctx.fillStyle = '#4A3423';
ctx.textAlign = 'center';
ctx.font = 'italic 600 64px ' + params.font;
ctx.fillText(params.logText.slice(0, Math.ceil(params.logText.length * wrote)), W / 2, 368);
`;

const CODE_DAWN = TOWER + String.raw`
const t = localTime, D = params.duration, q = sw.clamp(t / D, 0, 1);
const s = sw.space(ctx, { horizon: 0.34, front: 0.56, depth: 1500, light: 0.7, haze: '#FFC98A', hazeAmount: 0.8, camera: { x: sw.lerp(40, -40, q) } });
s.sky(['#86C8E8', '#FBDDAA', '#FFA56B']);
const sunY = s.horizon + 30 - 150 * sw.easeOut(q);
sw.fx.glow(ctx, { x: 700, y: sunY, r: 230, color: '#FFE3A6', time: t, pulse: 0.03 });
ctx.fillStyle = '#FFF3C9';
ctx.beginPath(); ctx.arc(700, sunY, 78, 0, Math.PI * 2); ctx.fill();
s.floor({ color: '#43A2BA', lines: 16, lineColor: '#FFF0C8', every: 200 });
s.box({ x: 1320, z: 1900, w: 1000, d: 600, h: 50, color: '#7A6858', top: '#9F8C78' });
s.thing({ x: 1380, z: 2200, y: 50 }, (c, p) => { tower(c, p, false, 0, 1.5); });
/* the quay he stands on, looking out at the morning */
const quay = s.box({ x: 540, z: 60, w: 1700, d: 330, h: 60, color: '#8C7B6A', top: '#B8A894' });
s.figure({ cast: 'keeper', x: 520, z: quay.z, y: quay.y, scale: 1.75, view: 'side', facing: 1, pose: 'idle', emotion: 'happy' });
s.paint();
/* gulls over the water */
ctx.strokeStyle = '#3A4558'; ctx.lineWidth = 5; ctx.lineCap = 'round';
for (let n = 0; n < 5; n++) {
  const gx = 420 + n * 84 + Math.sin(t * 0.6 + n) * 24, gy = 520 - n * 26 + Math.cos(t * 0.8 + n) * 10, w = 24 - n * 2, flap = Math.sin(t * 5 + n) * 8;
  ctx.beginPath(); ctx.moveTo(gx - w, gy + flap); ctx.quadraticCurveTo(gx - w / 2, gy - 12, gx, gy); ctx.quadraticCurveTo(gx + w / 2, gy - 12, gx + w, gy + flap); ctx.stroke();
}
const a = sw.easeOut((t - D + 3.2) / 1.2);
ctx.globalAlpha = sw.clamp(a, 0, 1);
ctx.fillStyle = '#3A2B22';
ctx.textAlign = 'left';
ctx.font = '700 56px ' + params.font;
const lines = params.endTitle.split(', ');
ctx.fillText(lines[0] + ',', 130, 320);
ctx.fillText(lines[1] || '', 130, 392);
`;

function norm(s) {
  return String(s).toLocaleLowerCase('tr')
    .replace(/[^\p{L}\p{N}\s]/gu, ' ')
    .replace(/\s+/g, ' ')
    .trim();
}
function firstWordOf(line, words) {
  const needle = norm(line).split(' ').slice(0, 3);
  for (let i = 0; i <= words.length - needle.length; i++) {
    let ok = true;
    for (let j = 0; j < needle.length; j++) {
      if (norm(words[i + j].text) !== needle[j]) { ok = false; break; }
    }
    if (ok) return words[i];
  }
  throw new Error(`cannot find line in words: ${line}`);
}
function wordIdContaining(text, words) {
  const n = norm(text);
  const hit = words.find(w => norm(w.text) === n);
  if (!hit) throw new Error(`cannot find word: ${text}`);
  return hit.id;
}

async function main() {
  await call('apply_edits', { edits: [{ tool: 'set_project_settings', arguments: { width: 1080, height: 1920, fps: 30 } }] });

  await call('apply_edits', {
    label: 'cast',
    edits: [{
      tool: 'set_project_settings',
      arguments: {
        name: 'Son Işık',
        cast: {
          keeper: {
            name: 'Nuri Bey',
            kit: 'editorial',
            style: 'flat',
            hair: 'short',
            beard: 'full',
            age: 'elder',
            outfit: 'robe',
            shoes: 'boot',
            skinColor: '#D8A87A',
            hairColor: '#B9B5AD',
            eyeColor: '#2A2E34',
            jacketColor: '#28455A',
            shirtColor: '#E5D8B8',
            pantsColor: '#1B2A36',
            shoeColor: '#3A2B22',
            accentColor: '#F0B45E'
          }
        }
      }
    }]
  });

  await call('set_theme', {
    paper: PALETTE.paper,
    ink: PALETTE.ink,
    accent: PALETTE.accent,
    accent2: PALETTE.accent2,
    accentInk: PALETTE.accentInk,
    look: {
      preset: 'golden',
      tone: { lift: 0.046, knee: 0.82, contrast: 0.24, split: 0.035 },
      grade: { exposure: 0, contrast: 0.06, saturation: 0, warmth: 0.05 },
      bloom: { threshold: 0.9, intensity: 0.22, radius: 0.3, halation: 0.18 },
      lens: { chromatic: 0.6, distortion: 0.008, vignette: 0.16 },
      grain: { amount: 0.075, size: 1.05, hold: 1, chroma: 0.12 }
    }
  });

  await call('apply_edits', {
    label: 'transcript',
    edits: [{
      tool: 'author_transcript',
      arguments: {
        turns: LINES.map(text => ({ speaker: 'narrator', text })),
        language: 'tr',
        replace: true
      }
    }]
  });

  const synth = await call('synthesize_speech', { lang: 'tr', voice: 'M2', rate: 1.05 });
  console.log(`speech: ${synth.durationSeconds.toFixed(2)}s`);

  const spoken = await words();
  const starts = LINES.map(line => firstWordOf(line, spoken).start);
  const total = Math.ceil(Math.max(...spoken.map(w => w.end)) + 2.2);
  const sceneBoundaries = [
    0,
    Math.max(0, starts[2] - 0.25),
    Math.max(0, starts[4] - 1.20),
    Math.max(0, starts[5] + 0.80),
    Math.max(0, starts[6] + 1.60),
    total
  ];
  const [s0, s1, s2, s3, s4, s5] = sceneBoundaries;
  console.log(`film: ${total}s; scenes: ${sceneBoundaries.map(v => v.toFixed(2)).join(' → ')}`);

  const sceneComponents = [
    {
      componentId: 'codeOverlay_opening',
      start: s0, end: s1, zIndex: 10, bleed: true,
      params: {
        code: CODE_OPENING, colors: PALETTE, font: FONT, duration: s1 - s0,
        title: 'SON IŞIK', subtitle: 'bir fenercinin son gecesi'
      }
    },
    {
      componentId: 'codeOverlay_stairs',
      start: s1, end: s2, zIndex: 10, bleed: true,
      params: { code: CODE_STAIRS, colors: PALETTE, font: FONT, duration: s2 - s1 }
    },
    {
      componentId: 'codeOverlay_lamp',
      start: s2, end: s3, zIndex: 10, bleed: true,
      params: { code: CODE_LAMP, colors: PALETTE, font: FONT, duration: s3 - s2 }
    },
    {
      componentId: 'codeOverlay_log',
      start: s3, end: s4, zIndex: 10, bleed: true,
      params: { code: CODE_LOG, colors: PALETTE, font: FONT, duration: s4 - s3, logText: 'Son ışık yandı.' }
    },
    {
      componentId: 'codeOverlay_dawn',
      start: s4, end: s5, zIndex: 10, bleed: true,
      params: { code: CODE_DAWN, colors: PALETTE, font: FONT, duration: s5 - s4, endTitle: 'Son ışık, sabaha bırakıldı.' }
    }
  ];

  const cameraComponents = [
    { componentId: 'cameraPushIn', start: s0, end: s1, zIndex: 2, params: { amount: 0.05 } },
    { componentId: 'cameraSway', start: s1, end: s2, zIndex: 2, params: { amount: 0.014 } },
    { componentId: 'cameraPushIn', start: s2, end: s3, zIndex: 2, params: { amount: 0.065 } },
    { componentId: 'cameraSway', start: s3, end: s4, zIndex: 2, params: { amount: 0.012 } },
    { componentId: 'cameraPushIn', start: s4, end: s5, zIndex: 2, params: { amount: 0.055 } }
  ];

  const transitions = [s1, s2, s3, s4].map((at, i) => ({
    componentId: 'transitionDipToColor',
    start: Math.max(0, at - 0.24), end: at + 0.24, zIndex: 30, bleed: true,
    params: { color: '#081826', strength: i === 3 ? 0.55 : 0.42 }
  }));

  await call('apply_edits', {
    label: 'scenes',
    edits: [
      ...sceneComponents.map(c => ({ tool: 'add_component', arguments: c })),
      ...cameraComponents.map(c => ({ tool: 'add_component', arguments: c })),
      ...transitions.map(c => ({ tool: 'add_component', arguments: c })),
      {
        tool: 'add_component',
        arguments: {
          componentId: 'kineticWords',
          start: 0, end: total, zIndex: 60,
          /* where a phone shows them, clear of the Shorts controls */
          position: { x: 0.5, y: 0.645 },
          params: {
            size: 56, width: 0.58,
            activeColor: PALETTE.ink,
            emphasis: ['fener', 'ışık', 'kırmızısı', 'sürecek'],
            emphasisColor: PALETTE.accent,
            fontFamily: FONT,
            speakerColors: { narrator: PALETTE.ink }
          }
        }
      }
    ]
  });

  await call('apply_edits', {
    label: 'sound',
    edits: [
      { tool: 'add_music', arguments: { mood: 'calm', gainDB: -6.5 } },
      { tool: 'add_sound', arguments: { kind: 'whoosh', start: { wordId: wordIdContaining('rüzgâr', spoken) }, gainDB: -8 } },
      { tool: 'add_sound', arguments: { kind: 'tick', start: { wordId: wordIdContaining('lamba', spoken) }, gainDB: -7 } },
      { tool: 'add_sound', arguments: { kind: 'shimmer', start: { wordId: wordIdContaining('ışık', spoken) }, gainDB: -6 } },
      { tool: 'add_sound', arguments: { kind: 'rise', start: { wordId: wordIdContaining('kırmızısı', spoken) }, gainDB: -6.5 } }
    ]
  });
  const exp = await call('export_html', {});
  console.log('HTML:', exp.path);
  if (!args.includes('--no-mp4')) {
  const mp4 = await call('render_video', { wait: true });
  console.log('MP4:', mp4.path, `(${(mp4.bytes / 1048576).toFixed(2)} MB)`);
  }
}

await main();

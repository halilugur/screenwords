/*
 * Build “Son Işık” — a 9:16, Turkish-narrated short about an old lighthouse
 * keeper’s last night, drawn with codeOverlay scenes and the golden film look.
 *
 *   cargo build --release && node examples/son-isik/build.mjs
 */
import { spawn, spawnSync } from 'node:child_process';
import { mkdirSync } from 'node:fs';
import { resolve, join } from 'node:path';

const PORT = 47900;
const BASE = `http://127.0.0.1:${PORT}`;
const PROJECT_DIR = resolve('examples/son-isik');
const HTML_PATH = join(PROJECT_DIR, 'son-isik.html');
const MP4_PATH = join(PROJECT_DIR, 'son-isik.mp4');
mkdirSync(PROJECT_DIR, { recursive: true });

const sleep = ms => new Promise(r => setTimeout(r, ms));
const post = async (path, body) => {
  const res = await fetch(`${BASE}${path}`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body || {})
  });
  const data = await res.json().catch(() => ({}));
  if (!res.ok || data.error) throw new Error(`${path} failed (${res.status}): ${JSON.stringify(data)}`);
  return data;
};
const get = async path => {
  const res = await fetch(`${BASE}${path}`);
  if (!res.ok) throw new Error(`${path} HTTP ${res.status}`);
  return res.json();
};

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

const CODE_OPENING = String.raw`
const P = params.colors;
const D = params.duration;
const t = localTime;
const rnd = (i => { let h = 2166136261 ^ i; return () => { h = Math.imul(h ^ (h >>> 15), 2246822519) >>> 0; h = Math.imul(h ^ (h >>> 13), 3266489917) >>> 0; return ((h ^ (h >>> 16)) >>> 0) / 4294967296; }; })(19);

const sky = ctx.createLinearGradient(0, 0, 0, H);
sky.addColorStop(0, '#05111C');
sky.addColorStop(0.42, '#0B2338');
sky.addColorStop(0.52, '#1B3547');
sky.addColorStop(0.68, '#0E2233');
sky.addColorStop(1, '#050D17');
ctx.fillStyle = sky;
ctx.fillRect(0, 0, W, H);

ctx.save();
for (let i = 0; i < 90; i++) {
  const x = rnd() * W, y = rnd() * 850, r = 0.5 + rnd() * 1.5, a = 0.15 + rnd() * 0.55;
  ctx.globalAlpha = a;
  ctx.fillStyle = '#F7E7C6';
  ctx.beginPath(); ctx.arc(x, y, r, 0, Math.PI * 2); ctx.fill();
}
ctx.restore();

const sea = ctx.createLinearGradient(0, 880, 0, H);
sea.addColorStop(0, '#103347');
sea.addColorStop(0.25, '#0A2338');
sea.addColorStop(1, '#050D17');
ctx.fillStyle = sea;
ctx.fillRect(0, 880, W, H - 880);
ctx.strokeStyle = 'rgba(245, 220, 170, 0.10)';
ctx.lineWidth = 2;
for (let i = 0; i < 30; i++) {
  const y = 910 + i * 34;
  const a = Math.sin(t * 0.5 + i * 0.34) * 12;
  ctx.beginPath();
  ctx.moveTo(0, y);
  ctx.bezierCurveTo(240, y + a, 720, y - a, W, y + a * 0.5);
  ctx.stroke();
}

ctx.save();
ctx.translate(235, 905);
ctx.fillStyle = '#0B1A26';
ctx.beginPath(); ctx.moveTo(-40, 0); ctx.lineTo(40, 0); ctx.lineTo(25, 14); ctx.lineTo(-25, 14); ctx.closePath(); ctx.fill();
ctx.fillRect(-6, -24, 12, 24);
ctx.restore();

ctx.save();
const tower = ctx.createLinearGradient(660, 0, 900, 0);
tower.addColorStop(0, '#0A1D2A');
tower.addColorStop(0.5, '#132F43');
tower.addColorStop(1, '#081824');
ctx.fillStyle = tower;
ctx.beginPath();
ctx.moveTo(670, 950);
ctx.lineTo(715, 470);
ctx.lineTo(835, 470);
ctx.lineTo(880, 950);
ctx.closePath();
ctx.fill();
ctx.fillStyle = '#0D2536';
for (let y = 570; y < 900; y += 92) ctx.fillRect(688 + (900 - y) * 0.015, y, 172 - (900 - y) * 0.03, 22);
ctx.fillStyle = '#0A2030';
ctx.fillRect(665, 430, 220, 40);
ctx.fillStyle = '#122C3F';
ctx.fillRect(685, 382, 180, 48);
ctx.restore();

sw.fx.glow(ctx, { x: 775, y: 406, r: 180, color: '#FFD796', time: t, pulse: 0.12 });
sw.fx.rays(ctx, {
  x: 775, y: 406,
  angle: 96 + Math.sin(t * 0.38) * 16,
  spread: 28, count: 5, length: 1220,
  color: '#FFE0A5', time: t, intensity: 0.82
});

const fade = Math.min(1, t / 0.65) * Math.max(0, 1 - Math.max(0, t - (D - 0.9)) / 0.9);
ctx.save();
ctx.globalAlpha = fade;
sw.text(ctx, params.title, W / 2, 330, { size: 78, color: P.title, align: 'center', weight: '700', font: params.font });
sw.text(ctx, params.subtitle, W / 2, 412, { size: 34, color: P.subtitle, align: 'center', weight: '400', font: params.font });
ctx.restore();
`;

const CODE_STAIRS = String.raw`
const P = params.colors;
const t = localTime;

const wall = ctx.createLinearGradient(0, 0, 0, H);
wall.addColorStop(0, '#0A1D2C');
wall.addColorStop(0.45, '#142E40');
wall.addColorStop(1, '#07111C');
ctx.fillStyle = wall;
ctx.fillRect(0, 0, W, H);

ctx.save();
const win = ctx.createLinearGradient(160, 300, 410, 760);
win.addColorStop(0, '#254F64');
win.addColorStop(1, '#0E2231');
ctx.fillStyle = win;
ctx.beginPath();
ctx.moveTo(180, 760);
ctx.lineTo(180, 450);
ctx.quadraticCurveTo(295, 290, 410, 450);
ctx.lineTo(410, 760);
ctx.closePath();
ctx.fill();
ctx.strokeStyle = 'rgba(193, 217, 226, 0.30)';
ctx.lineWidth = 10;
ctx.stroke();
ctx.beginPath(); ctx.moveTo(295, 330); ctx.lineTo(295, 760); ctx.stroke();
ctx.restore();
sw.fx.rays(ctx, { x: 295, y: 480, angle: 72, spread: 24, count: 4, length: 920, color: '#C7D9E3', time: t, intensity: 0.68 });

ctx.save();
ctx.strokeStyle = 'rgba(198, 218, 226, 0.16)';
ctx.lineWidth = 2;
for (let i = 0; i < 16; i++) {
  const y = 1580 - i * 58;
  const x = 110 + i * 22;
  const w = 720 - i * 20;
  const h = 26 - i * 0.6;
  const step = ctx.createLinearGradient(x, y, x + w, y + h);
  step.addColorStop(0, '#142E40');
  step.addColorStop(1, '#0A1D2B');
  ctx.fillStyle = step;
  ctx.beginPath();
  ctx.roundRect(x, y, w, h, 10);
  ctx.fill();
  ctx.stroke();
}
ctx.restore();

sw.fx.glow(ctx, { x: 710, y: 1220, r: 340, color: '#F5B76C', time: t, pulse: 0.07 });
sw.fx.glow(ctx, { x: 460, y: 1200, r: 320, color: '#F0A95F', time: t, pulse: 0.06 });
sw.fx.dust(ctx, { x: 150, y: 480, w: 700, h: 650, count: 90, color: '#F7E4C2', time: t, seed: 11 });

sw.character(ctx, {
  cast: 'keeper',
  x: 430, y: 1235, scale: 0.88,
  view: 'side', facing: 1,
  pose: 'walk', walkAmount: 0.75, cadence: 1.3,
  emotion: 'focused', stoop: 0.14,
  style: 'flat'
});
`;

const CODE_LAMP = String.raw`
const P = params.colors;
const t = localTime;

const glass = ctx.createLinearGradient(0, 0, 0, H);
glass.addColorStop(0, '#0A1D2B');
glass.addColorStop(0.5, '#123042');
glass.addColorStop(1, '#06111C');
ctx.fillStyle = glass;
ctx.fillRect(0, 0, W, H);

ctx.strokeStyle = 'rgba(189, 211, 220, 0.22)';
ctx.lineWidth = 10;
ctx.strokeRect(90, 260, 900, 1050);
ctx.beginPath();
ctx.moveTo(540, 260); ctx.lineTo(540, 1310);
ctx.moveTo(90, 780); ctx.lineTo(990, 780);
ctx.stroke();

ctx.save();
ctx.translate(720, 720);
const base = ctx.createLinearGradient(-190, 0, 190, 0);
base.addColorStop(0, '#3B3025');
base.addColorStop(0.5, '#725037');
base.addColorStop(1, '#2C2520');
ctx.fillStyle = base;
ctx.beginPath(); ctx.roundRect(-210, 170, 420, 78, 18); ctx.fill();
ctx.restore();

const lensR = 190;
for (let i = 0; i < 5; i++) {
  const r = lensR - i * 28;
  ctx.save();
  ctx.translate(720, 690);
  ctx.rotate(t * (0.38 + i * 0.04) + i);
  ctx.strokeStyle = 'rgba(245, 216, 151, ' + (0.55 - i * 0.07).toFixed(3) + ')';
  ctx.lineWidth = 11 - i;
  ctx.beginPath(); ctx.ellipse(0, 0, r, r * 0.78, 0, 0, Math.PI * 2); ctx.stroke();
  ctx.restore();
}

const core = ctx.createRadialGradient(720, 690, 0, 720, 690, 240);
core.addColorStop(0, '#FFF3C3');
core.addColorStop(0.35, '#F0B058');
core.addColorStop(1, 'rgba(240, 176, 88, 0)');
ctx.fillStyle = core;
ctx.beginPath(); ctx.arc(720, 690, 240, 0, Math.PI * 2); ctx.fill();
sw.fx.glow(ctx, { x: 720, y: 690, r: 360, color: '#FFD894', time: t, pulse: 0.09 });
sw.fx.rays(ctx, {
  x: 720, y: 690,
  angle: 176 + Math.sin(t * 0.42) * 14,
  spread: 32, count: 6, length: 1250,
  color: '#FFE2A8', time: t, intensity: 1.05
});

sw.character(ctx, {
  cast: 'keeper',
  x: 320, y: 1260, scale: 0.80,
  view: 'side', facing: 1,
  pose: 'point', pointAt: { x: 720, y: 720 }, pointAmount: 0.78,
  lookAt: { x: 720, y: 720 },
  emotion: 'focused', stoop: 0.12,
  style: 'flat'
});
`;

const CODE_LOG = String.raw`
const P = params.colors;
const t = localTime;

const room = ctx.createLinearGradient(0, 0, 0, H);
room.addColorStop(0, '#101E27');
room.addColorStop(0.55, '#26221D');
room.addColorStop(1, '#0B1116');
ctx.fillStyle = room;
ctx.fillRect(0, 0, W, H);

ctx.fillStyle = '#30231B';
ctx.beginPath(); ctx.roundRect(90, 1220, 900, 76, 18); ctx.fill();
ctx.fillStyle = '#241814';
ctx.fillRect(150, 1290, 34, 330);
ctx.fillRect(890, 1290, 34, 330);
ctx.fillStyle = '#392720';
ctx.beginPath(); ctx.roundRect(690, 540, 190, 108, 20); ctx.fill();
ctx.fillStyle = '#4C352B';
ctx.fillRect(750, 640, 60, 300);
sw.fx.glow(ctx, { x: 785, y: 595, r: 300, color: '#F1B45E', time: t, pulse: 0.07 });

ctx.save();
ctx.translate(540, 1010);
ctx.rotate(-0.03);
ctx.fillStyle = '#E8D7B2';
ctx.beginPath();
ctx.moveTo(-390, 30); ctx.quadraticCurveTo(0, 78, 390, 30);
ctx.lineTo(390, 200); ctx.quadraticCurveTo(0, 250, -390, 200);
ctx.closePath();
ctx.fill();
ctx.strokeStyle = 'rgba(93, 73, 52, 0.35)';
ctx.lineWidth = 2;
for (let i = 0; i < 7; i++) {
  const y = 80 + i * 22;
  ctx.beginPath(); ctx.moveTo(-310, y); ctx.quadraticCurveTo(0, y + 6, 310, y); ctx.stroke();
}
const shown = Math.max(0, Math.min(params.logText.length, Math.floor((t - 0.3) * 34)));
sw.text(ctx, params.logText.slice(0, shown), 0, 75, { size: 32, color: '#4C3A2B', align: 'center', weight: '500', font: params.font });
ctx.restore();
sw.fx.dust(ctx, { x: 220, y: 700, w: 700, h: 500, count: 70, color: '#F7E1B8', time: t, seed: 23 });

sw.character(ctx, {
  cast: 'keeper',
  x: 410, y: 1230, scale: 0.82,
  view: 'side', facing: 1, seated: true,
  pose: 'hold', prop: 'book',
  lookAt: { x: 580, y: 1000 },
  emotion: 'sad', stoop: 0.18,
  style: 'flat'
});
`;

const CODE_DAWN = String.raw`
const P = params.colors;
const t = localTime;
const D = params.duration;

const sky = ctx.createLinearGradient(0, 0, 0, H);
sky.addColorStop(0, '#4B2419');
sky.addColorStop(0.20, '#9E4F2C');
sky.addColorStop(0.45, '#C97F43');
sky.addColorStop(0.63, '#3E6570');
sky.addColorStop(1, '#0B1D26');
ctx.fillStyle = sky;
ctx.fillRect(0, 0, W, H);

sw.fx.glow(ctx, { x: 760, y: 750, r: 220, color: '#F5B76C', time: t, pulse: 0.04 });
const sea = ctx.createLinearGradient(0, 880, 0, H);
sea.addColorStop(0, '#5B7B78');
sea.addColorStop(0.30, '#24454D');
sea.addColorStop(1, '#0C1C25');
ctx.fillStyle = sea;
ctx.fillRect(0, 880, W, H - 880);
ctx.strokeStyle = 'rgba(255, 214, 154, 0.14)';
ctx.lineWidth = 2;
for (let i = 0; i < 26; i++) {
  const y = 910 + i * 39;
  const a = Math.sin(t * 0.55 + i * 0.4) * 14;
  ctx.beginPath();
  ctx.moveTo(0, y);
  ctx.bezierCurveTo(260, y + a, 760, y - a, W, y + a * 0.6);
  ctx.stroke();
}

ctx.fillStyle = '#1C3746';
ctx.beginPath();
ctx.moveTo(250, 900);
ctx.lineTo(283, 500);
ctx.lineTo(357, 500);
ctx.lineTo(390, 900);
ctx.closePath();
ctx.fill();
ctx.fillRect(245, 465, 150, 34);
ctx.fillStyle = '#26525F';
ctx.fillRect(267, 425, 106, 34);

ctx.strokeStyle = 'rgba(27, 43, 52, 0.55)';
ctx.lineWidth = 4;
for (let i = 0; i < 7; i++) {
  const x = 210 + i * 78 + Math.sin(t * 0.4 + i) * 12;
  const y = 430 + i * 28 + Math.cos(t * 0.5 + i) * 10;
  ctx.beginPath();
  ctx.moveTo(x - 16, y);
  ctx.quadraticCurveTo(x, y - 12, x + 16, y);
  ctx.stroke();
}

sw.character(ctx, {
  cast: 'keeper',
  x: 420 + t * 20, y: 1300, scale: 0.84,
  view: 'side', facing: 1,
  pose: 'walk', walkAmount: 0.72, cadence: 1.2, bag: true,
  emotion: 'sad', stoop: 0.16,
  style: 'flat'
});

const fade = Math.max(0, Math.min(1, (t - (D - 3.2)) / 1.3));
ctx.save();
ctx.globalAlpha = fade;
sw.text(ctx, params.endTitle, W / 2, 1500, { size: 48, color: P.title, align: 'center', weight: '500', font: params.font });
ctx.restore();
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
  const srv = spawn('./target/release/screenwords', ['app', PROJECT_DIR, '--create', '--port', String(PORT)], { stdio: ['ignore', 'pipe', 'pipe'] });
  srv.stderr.on('data', d => process.stderr.write(d));
  for (let i = 0; i < 60; i++) {
    try { await get('/api/summary'); break; } catch { await sleep(150); }
  }
  try {
    await post('/api/frame', { width: 1080, height: 1920, fps: 30 });

    const timeline = await get('/api/timeline');
    for (const track of timeline.tracks || []) {
      for (const item of track.items || []) {
        if (item.kind === 'component') {
          await post('/api/edit', { tool: 'remove_component', arguments: { instanceId: item.id } });
        } else if (item.kind === 'audio') {
          await post('/api/edit', { tool: 'remove_audio', arguments: { eventId: item.id } });
        }
      }
    }

    await post('/api/edit', {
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

    await post('/api/theme', {
      paper: PALETTE.paper,
      ink: PALETTE.ink,
      accent: PALETTE.accent,
      accent2: PALETTE.accent2,
      accentInk: PALETTE.accentInk,
      look: {
        preset: 'golden',
        tone: { lift: 0.046, knee: 0.82, contrast: 0.24, split: 0.035 },
        grade: { exposure: -0.08, contrast: 0.09, saturation: -0.08, warmth: 0.08 },
        bloom: { threshold: 0.68, intensity: 0.68, radius: 0.38, halation: 0.42 },
        lens: { chromatic: 1.20, distortion: 0.010, vignette: 0.28 },
        grain: { amount: 0.075, size: 1.05, hold: 1, chroma: 0.12 }
      }
    });

    await post('/api/edit', {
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

    const synth = await post('/api/synthesize', { lang: 'tr', voice: 'M2', rate: 1.05 });
    console.log(`speech: ${synth.durationSeconds.toFixed(2)}s`);

    const words = (await get('/api/words')).words || [];
    const starts = LINES.map(line => firstWordOf(line, words).start);
    const total = Math.ceil(Math.max(...words.map(w => w.end)) + 2.2);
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

    await post('/api/edit', {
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
            position: { x: 0.5, y: 0.87 },
            params: {
              size: 44,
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

    await post('/api/edit', {
      label: 'sound',
      edits: [
        { tool: 'add_music', arguments: { mood: 'calm', gainDB: -6.5 } },
        { tool: 'add_sound', arguments: { kind: 'whoosh', start: { wordId: wordIdContaining('rüzgâr', words) }, gainDB: -8 } },
        { tool: 'add_sound', arguments: { kind: 'tick', start: { wordId: wordIdContaining('lamba', words) }, gainDB: -7 } },
        { tool: 'add_sound', arguments: { kind: 'shimmer', start: { wordId: wordIdContaining('ışık', words) }, gainDB: -6 } },
        { tool: 'add_sound', arguments: { kind: 'rise', start: { wordId: wordIdContaining('kırmızısı', words) }, gainDB: -6.5 } }
      ]
    });
  } finally {
    srv.kill('SIGTERM');
    await new Promise(resolve => srv.once('close', resolve));
  }

  const html = spawnSync('./target/release/screenwords', ['render', PROJECT_DIR, '--out', HTML_PATH], { stdio: 'inherit' });
  if (html.status !== 0) throw new Error(`screenwords render failed (${html.status})`);

  if (!process.argv.includes('--no-mp4')) {
    const mp4 = spawnSync('./target/release/screenwords', ['render', HTML_PATH, '--out', MP4_PATH], { stdio: 'inherit' });
    if (mp4.status !== 0) throw new Error(`screenwords render (mp4) failed (${mp4.status})`);
  }
  console.log(`HTML: ${HTML_PATH}`);
  if (!process.argv.includes('--no-mp4')) console.log(`MP4:  ${MP4_PATH}`);
}

main().catch(err => { console.error(err); process.exit(1); });

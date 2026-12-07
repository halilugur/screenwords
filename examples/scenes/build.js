/*
 * Builds examples/scenes: a 9:16 Short whose pictures are HTML scenes — a
 * title, a list that fills in word by word, a number — with nothing but
 * the words' own times to hang them on (no voice: the times are the
 * estimates author_transcript gives, so the example builds anywhere).
 *
 *   screenwords run examples/scenes/build.js --project examples/scenes --new
 *
 * Everything sits where a phone shows a Short: x 130-950, y 250-1040 of
 * 1080 x 1920, captions under it. The built project is committed: it is
 * the HTML-scene film that tests/golden records.
 */
const LINES = [
  'Bir video kelimelerden nasıl kurulur?',
  'Önce metin yazılır. Sonra her kelimeye bir zaman verilir. Sahneler o kelimelere bağlanır.',
  'Altı yüz on üç hazır parça bu yüzden hep doğru anda görünür.',
  'Metni değiştir, film kendini yeniden kursun.'
];

const CSS = `
.scene { position: absolute; inset: 0; overflow: hidden; color: var(--ink); font-family: 'Mona Sans', sans-serif;
  background: radial-gradient(900px 900px at 85% 12%, color-mix(in srgb, var(--accent) 34%, transparent), transparent 70%),
    radial-gradient(1000px 1000px at 10% 62%, color-mix(in srgb, var(--accent2) 22%, transparent), transparent 70%), var(--paper); }
.scene::after { content: ''; position: absolute; left: -10%; right: -10%; top: 1010px; height: 4px; background: color-mix(in srgb, var(--ink) 22%, transparent); transform: rotate(-4deg); }
.in { animation: in 0.45s cubic-bezier(.2, .8, .2, 1) both; }
@keyframes in { from { opacity: 0; transform: translateY(40px); } to { opacity: 1; transform: none; } }
.kicker { position: absolute; left: 130px; top: 300px; font-size: 40px; font-weight: 700; letter-spacing: 6px; color: var(--accent); }
.title { position: absolute; left: 130px; top: 380px; width: 820px; font-size: 104px; line-height: 1.08; font-weight: 800; }
.title b { color: var(--accent2); }
.card { position: absolute; left: 130px; top: 300px; width: 820px; padding: 48px; border: 3px solid var(--accent); border-radius: 36px; }
.card h2 { font-size: 56px; font-weight: 800; margin-bottom: 36px; }
.step { display: flex; align-items: center; gap: 28px; font-size: 48px; font-weight: 600; margin-top: 28px; }
.step i { flex: none; width: 76px; height: 76px; border-radius: 50%; background: var(--accent); color: var(--accent-ink); font-style: normal; font-weight: 800; display: flex; align-items: center; justify-content: center; }
.big { position: absolute; left: 130px; top: 320px; width: 820px; text-align: center; font-size: 300px; font-weight: 900; color: var(--accent2); line-height: 1; }
.under { position: absolute; left: 130px; top: 660px; width: 820px; text-align: center; font-size: 56px; font-weight: 700; }
.bar { position: absolute; left: 190px; top: 800px; width: 700px; height: 22px; border-radius: 11px; background: color-mix(in srgb, var(--ink) 18%, transparent); overflow: hidden; }
.bar u { display: block; height: 100%; background: var(--accent); animation: fill 1.6s ease-out both; }
@keyframes fill { from { width: 0; } to { width: 100%; } }
.when { position: absolute; left: 130px; top: 870px; width: 820px; text-align: center; font-size: 44px; font-weight: 700; color: var(--accent); }
.end { position: absolute; left: 130px; top: 420px; width: 820px; font-size: 92px; line-height: 1.12; font-weight: 800; }
.end em { font-style: normal; color: var(--accent); }
`;

async function main() {
  await call('set_theme', { preset: 'midnight' });
  await call('apply_edits', {
    label: 'script',
    edits: [
      { tool: 'set_project_settings', arguments: { name: 'Kelimelerden Video' } },
      { tool: 'author_transcript', arguments: { text: LINES.join('\n'), language: 'tr', replace: true } }
    ]
  });
  const said = await words();
  /* the first word of each line, and the words the list's rows come in on */
  const starts = [];
  let at = 0;
  for (const line of LINES) { starts.push(said[at].id); at += line.split(/\s+/).length; }
  const word = text => said.find(w => w.text.replace(/[^\p{L}]/gu, '').toLowerCase() === text).id;
  const last = said[said.length - 1];

  const scenes = [
    { name: 'soru', html: `<div class="scene"><div class="kicker in">KELİMEDEN KAREYE</div><div class="title in" data-at="${word('kelimelerden')}">Bir video <b>kelimelerden</b> nasıl kurulur?</div></div>` },
    {
      name: 'adimlar', at: starts[1], captionColor: '#38BDF8',
      html: `<div class="scene"><div class="card in"><h2>Üç adım</h2>
        <div class="step in" data-at="${word('metin')}"><i>1</i>Metin yazılır</div>
        <div class="step in" data-at="${word('zaman')}"><i>2</i>Kelimeye zaman verilir</div>
        <div class="step in" data-at="${word('sahneler')}"><i>3</i>Sahne kelimeye bağlanır</div></div></div>`
    },
    {
      name: 'sayi', at: starts[2], captionColor: '#F59E0B',
      html: `<div class="scene"><div class="big in">613</div><div class="under in" data-at="${word('hazır')}">hazır parça</div><div class="bar in" data-at="${word('doğru')}"><u></u></div><div class="when in" data-at="${word('anda')}">tam kelimesinde</div></div>`
    },
    { name: 'kapanis', at: starts[3], html: `<div class="scene"><div class="end in">Metni değiştir,<br><em data-at="${word('film')}" class="in">film kendini yeniden kursun.</em></div></div>` }
  ];
  const placed = await call('set_scenes', { css: CSS, scenes });
  console.log('scenes:', placed.scenes.map(s => `${s.name} ${s.start.toFixed(2)}-${s.end.toFixed(2)}`).join(', '));
  await call('apply_edits', {
    label: 'captions',
    edits: [{ tool: 'add_component', arguments: { componentId: 'kineticWords', start: 0, end: { wordId: last.id, edge: 'end', offset: 0.3 }, params: { position: { x: 0.5, y: 0.645 }, width: 0.58, size: 60 } } }]
  });
  if (args.includes('--mp4')) {
    const mp4 = await call('render_video', { wait: true });
    console.log('MP4:', mp4.path);
  }
}

await main();

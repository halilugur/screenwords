/* What a build script stands on (screenwords run): `call(tool, arguments)`
   asks the program for a tool and resolves with its result, `read(path)`
   gives a file's text (beside the script), `words()` the film's words
   [{id, start, end, text, speaker?}], `args` what followed the script on the command
   line, and console.log prints there. The program takes one request at a
   time with __next() and answers it with __reply(). */
(() => {
  const asks = [], pending = new Map();
  let taker = null, count = 0;
  const push = ask => { if (taker) { const t = taker; taker = null; t(JSON.stringify(ask)); } else asks.push(ask); };
  const line = a => a.map(v => (typeof v === 'string' ? v : v instanceof Error ? String(v.stack || v) : JSON.stringify(v))).join(' ');
  const call = (tool, args) => new Promise((res, rej) => {
    const id = ++count;
    pending.set(id, { res, rej });
    push({ id, tool, arguments: args || {} });
  });
  return {
    call,
    read: path => call('@read', { path }),
    async words() {
      const said = (await call('get_transcript', {})).transcript || '';
      /* a line reads `w12 3.400 3.810 word`, with `  [speaker]` after it when the line has one */
      return said.split('\n').map(l => /^(w\d+) ([\d.]+) ([\d.]+) (.*?)(?:  \[([^\]]*)\])?$/.exec(l)).filter(Boolean)
        .map(m => Object.assign({ id: m[1], start: Number(m[2]), end: Number(m[3]), text: m[4] }, m[5] ? { speaker: m[5] } : {}));
    },
    console: { log: (...a) => push({ log: line(a) }), error: (...a) => push({ log: line(a) }), warn: (...a) => push({ log: line(a) }) },
    start(main) {
      main().then(() => push({ done: true }), e => push({ done: true, error: String(e && e.stack || e) }));
      return true;
    },
    next: () => new Promise(res => { if (asks.length) res(JSON.stringify(asks.shift())); else taker = res; }),
    reply(id, ok, value) {
      const p = pending.get(id);
      pending.delete(id);
      if (ok) p.res(value); else p.rej(new Error(value));
      return true;
    }
  };
})()

/* What the scripts in this folder stand on, when `screenwords dev` runs them
   in headless Chrome: the repository's files as text (__files, handed in by
   src/devtools.rs), a place to put what they write (__written), console
   output kept for the caller, and scopes of their own for library code. */
const __out = [], __err = [], __written = {};
const __line = a => a.map(v => (typeof v === 'string' ? v : v instanceof Error ? String(v.stack || v) : JSON.stringify(v))).join(' ');
const console = { log: (...a) => __out.push(__line(a)), info: (...a) => __out.push(__line(a)), error: (...a) => __err.push(__line(a)), warn: (...a) => __err.push(__line(a)) };
class __Exit { constructor(code) { this.code = code; } }
const process = { argv: ['screenwords', 'dev'].concat(__args), exit(code) { throw new __Exit(code || 0); } };

/* Paths are relative to the repository's root, '/' between the parts. */
function join(...parts) {
  const out = [];
  for (const part of parts.join('/').split('/')) {
    if (part === '' || part === '.') continue;
    if (part === '..') out.pop(); else out.push(part);
  }
  return out.join('/');
}
function readFileSync(path) {
  const text = __files[join(path)];
  if (typeof text !== 'string') throw new Error('no such file: ' + path);
  return text;
}
function readdirSync(dir) {
  const under = join(dir) + '/';
  return Object.keys(__files).filter(f => f.startsWith(under) && !f.slice(under.length).includes('/')).map(f => f.slice(under.length)).sort();
}
function writeFileSync(path, text) { __written[join(path)] = String(text); }
function __base64(buffer) {
  const bytes = new Uint8Array(buffer);
  let s = '';
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
  return btoa(s);
}

/* Library code runs in a scope of its own: it sees the names it is given,
   `globalThis` is the object they came in, and what a page would add (a
   document, a window, an OffscreenCanvas) is not there, so the library takes
   the same paths as with no page around it. */
const vm = {
  createContext: scope => scope,
  runInContext(code, scope) {
    const names = Object.keys(scope).filter(n => /^[A-Za-z_$][\w$]*$/.test(n));
    const hidden = ['document', 'window', 'self', 'OffscreenCanvas', 'navigator', 'Image', 'requestAnimationFrame', 'performance'].filter(n => !(n in scope));
    return new Function('globalThis', ...names, ...hidden, code)(scope, ...names.map(n => scope[n]));
  }
};

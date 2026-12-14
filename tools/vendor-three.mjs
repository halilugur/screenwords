// Builds src/assets/three/three.js from an unpacked `three` npm package:
//
//   npm pack three@0.171.0 && tar -xzf three-0.171.0.tgz
//   node tools/vendor-three.mjs ./package
//
// The page loads it as one classic script before the component library, so
// `THREE` is there, synchronously, before the first frame is drawn (a module
// would load after it). build/three.cjs is wrapped to fill `window.THREE`, and
// the RoomEnvironment addon (a studio's light for reflections) is appended,
// its `import ... from 'three'` read from THREE. Only films with a 3D scene
// carry it (render::render_html_in); three.js keeps its MIT licence header.
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const pkg = process.argv[2];
if (!pkg) throw new Error('usage: node tools/vendor-three.mjs <unpacked three package>');
const here = dirname(fileURLToPath(import.meta.url));
const out = join(here, '..', 'src', 'assets', 'three');

const version = JSON.parse(readFileSync(join(pkg, 'package.json'), 'utf8')).version;
const cjs = readFileSync(join(pkg, 'build', 'three.cjs'), 'utf8');

function addon(path, names) {
  let src = readFileSync(join(pkg, path), 'utf8');
  src = src.replace(/import\s*\{([^}]*)\}\s*from\s*['"]three['"];?/g, (_, list) => `const {${list}} = THREE;`);
  src = src.replace(/^export\s*\{[^}]*\};?\s*$/gm, '');
  src = src.replace(/^export\s+(class|function|const)\s/gm, '$1 ');
  if (/^\s*import\s/m.test(src)) throw new Error(path + ' imports something other than three');
  return `(function () {\n${src}\n${names.map(n => `THREE.${n} = ${n};`).join('\n')}\n})();\n`;
}

const body = [
  `/* three.js r${version.split('.')[1]} (npm three@${version}), MIT licence: see LICENSE. Built by tools/vendor-three.mjs. */`,
  'window.THREE = (function () {\nvar exports = {};\n' + cjs + '\nreturn exports;\n})();',
  addon('examples/jsm/environments/RoomEnvironment.js', ['RoomEnvironment']),
].join('\n');

// The page parses `</script` even inside a JavaScript string.
const safe = body.replace(/<\/script/gi, '<\\/script');
mkdirSync(out, { recursive: true });
writeFileSync(join(out, 'three.js'), safe);
writeFileSync(join(out, 'LICENSE'), readFileSync(join(pkg, 'LICENSE'), 'utf8'));
console.log(`three.js ${version}: ${(safe.length / 1024).toFixed(0)} KB → src/assets/three/three.js`);

// Regenerates desktop/ui/icons/*.svg and desktop/ui/i18n.json from the web UI (ui/icons.js,
// ui/i18n.js), so the native app uses exactly the same icons and texts.
// Run: node desktop/tools/gen-assets.mjs
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const ui = path.join(here, '../../ui');
const out = path.join(here, '../ui');

const src = fs.readFileSync(path.join(ui, 'icons.js'), 'utf8');
const { icon } = await import(pathToFileURL(path.join(ui, 'icons.js')));
const names = [...src.matchAll(/^\s+'?([\w-]+)'?: (?:'<|STROKE)/gm)].map((m) => m[1]);
fs.mkdirSync(path.join(out, 'icons'), { recursive: true });
for (const n of new Set(names)) {
  // white, so Slint's `colorize` can paint it any colour
  const svg = icon(n).replace(/ class="[^"]*"/, ' xmlns="http://www.w3.org/2000/svg" width="24" height="24"').replace(/ aria-hidden="true"/, '').replaceAll('currentColor', '#ffffff');
  fs.writeFileSync(path.join(out, 'icons', `${n}.svg`), svg + '\n');
}

const i18n = fs.readFileSync(path.join(ui, 'i18n.js'), 'utf8');
const body = i18n.slice(i18n.indexOf('const D = {') + 'const D = '.length, i18n.indexOf('function detect'));
const D = new Function(`return ${body.trim().replace(/;$/, '')}`)();
fs.writeFileSync(path.join(out, 'i18n.json'), JSON.stringify(D, null, 1) + '\n');
console.log(`${new Set(names).size} icons, ${Object.keys(D).length} languages`);

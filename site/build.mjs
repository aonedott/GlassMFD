// Puts the website together: node site/build.mjs [folder]. The demo is the app's own page with demo.js in place of the hub.
import { cpSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
const root = new URL('..', import.meta.url), out = process.argv[2] || '_site';
const swap = (text, from, to) => { if (!text.includes(from)) throw new Error('src/index.html changed, not found: ' + from); return text.replace(from, () => to) };
mkdirSync(out + '/demo', { recursive: true });
cpSync(new URL('site/index.html', root), out + '/index.html');
cpSync(new URL('site/img', root), out + '/img', { recursive: true });
cpSync(new URL('site/demo.js', root), out + '/demo/demo.js');
cpSync(new URL('src/ships.js', root), out + '/demo/ships.js');
cpSync(new URL('src/mining.js', root), out + '/demo/mining.js');
cpSync(new URL('src/warnings.js', root), out + '/demo/warnings.js');
cpSync(new URL('src/map.json', root), out + '/demo/map.json');
cpSync(new URL('src/guide.json', root), out + '/demo/guide.json');
cpSync(new URL('src/demo-trips.json', root), out + '/demo/demo-trips.json');
cpSync(new URL('src/planets', root), out + '/demo/planets', { recursive: true });
let page = readFileSync(new URL('src/index.html', root), 'utf8');
page = swap(page, '<link rel="manifest" href="/manifest.json"><link rel="icon" href="/icon.png"><link rel="apple-touch-icon" href="/icon.png">', '<link rel="icon" href="../img/icon.svg"><meta name="robots" content="noindex">');
page = swap(page, '\n<script src="ships.js"></script>\n', '\n<script src="ships.js"></script>\n<script src="demo.js"></script>\n');
writeFileSync(out + '/demo/index.html', page);

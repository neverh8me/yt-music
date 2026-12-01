// Serves the web UI (ui/) with the fake backend (mock-tauri.js) for parity screenshots.
// Usage: node serve.mjs <ui dir> (port 5181)
import http from 'node:http'; import fs from 'node:fs'; import path from 'node:path'; import { fileURLToPath } from 'node:url';
const here = path.dirname(fileURLToPath(import.meta.url));
const ui = process.argv[2];
// 2 s of silence (8 kHz, mono, 8-bit) so the web player has something to load
const SILENCE = (() => { const n = 16000, b = Buffer.alloc(44 + n, 128); b.write('RIFF', 0); b.writeUInt32LE(36 + n, 4); b.write('WAVEfmt ', 8); b.writeUInt32LE(16, 16); b.writeUInt16LE(1, 20); b.writeUInt16LE(1, 22); b.writeUInt32LE(8000, 24); b.writeUInt32LE(8000, 28); b.writeUInt16LE(1, 32); b.writeUInt16LE(8, 34); b.write('data', 36); b.writeUInt32LE(n, 40); return b; })();
const types = { '.js': 'text/javascript', '.css': 'text/css', '.html': 'text/html', '.woff2': 'font/woff2', '.svg': 'image/svg+xml', '.png': 'image/png' };
http.createServer((q, s) => {
  const p = decodeURIComponent(q.url.split('?')[0]);
  if (p.startsWith('/stream/')) { s.writeHead(200, { 'content-type': 'audio/wav', 'access-control-allow-origin': '*' }); s.end(SILENCE); return; }
  if (p === '/') { // the real index.html with the mock loaded first
    const html = fs.readFileSync(path.join(ui, 'index.html'), 'utf8').replace('<head>', '<head><script src="/mock-tauri.js"></script>');
    s.writeHead(200, { 'content-type': 'text/html' }); s.end(html); return;
  }
  if (p === '/mock-tauri.js') { s.writeHead(200, { 'content-type': types['.js'] }); s.end(fs.readFileSync(path.join(here, 'mock-tauri.js'))); return; }
  const root = path.resolve(ui), f = path.resolve(root, '.' + path.normalize(p));
  if (!f.startsWith(root + path.sep)) { s.writeHead(403); s.end(); return; }
  fs.readFile(f, (e, d) => { if (e) { s.writeHead(404); s.end(); return; } s.writeHead(200, { 'content-type': types[path.extname(f)] || 'application/octet-stream' }); s.end(d); });
}).listen(5181, '127.0.0.1', () => console.log('parity mock on 5181'));

// Screenshot of the web UI (mock data) + geometry of key elements (JSON beside the PNG), via the
// DevTools protocol of a headless Edge/Chrome. Usage: node shot.mjs <port> <url> <out.png> <w> <h>
import fs from 'node:fs';
const [port, url, out, w, h] = process.argv.slice(2);
const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
const page = list.find((t) => t.type === 'page');
const ws = new WebSocket(page.webSocketDebuggerUrl);
let id = 0; const pending = new Map();
ws.onmessage = (m) => { const d = JSON.parse(m.data); if (d.id && pending.has(d.id)) { pending.get(d.id)(d.result ?? d.error); pending.delete(d.id); } };
await new Promise((r) => (ws.onopen = r));
const send = (method, params = {}) => new Promise((r) => { const i = ++id; pending.set(i, r); ws.send(JSON.stringify({ id: i, method, params })); });
await send('Emulation.setDeviceMetricsOverride', { width: +w, height: +h, deviceScaleFactor: 1, mobile: false });
await send('Page.navigate', { url });
for (let i = 0; i < 60; i++) {
  await new Promise((r) => setTimeout(r, 250));
  const r = await send('Runtime.evaluate', { expression: 'document.body && document.body.dataset.shot', returnByValue: true });
  if (r?.result?.value === 'ready') break;
}
await new Promise((r) => setTimeout(r, 500));
const { data } = await send('Page.captureScreenshot', { format: 'png' });
fs.writeFileSync(out, Buffer.from(data, 'base64'));
const expr = `(() => {
  const sel = ['#topbar','.home-btn','.brand-mark','.brand-name','.brand-sub','.search-wrap','#search-input','.kbd-hint','.avatar','.win-ctrls','.win-btn','#rail','.rail-nav','.rail-link','.rail-link .ic','.rail-head','.rail-head b','.rail-head .iconbtn','.rail-item','.rail-item .qc','.rail-item img','.rail-item b','.rail-item small','.rail-sep','#main','.page','.search-h','.top-result-row','.top-result','.top-result img','.tr-name','.tr-kind','.top-tracks','.top-tracks h2','.trow','.tnum','.tcover','.ttitle','.tartist','.talbum','.tdur','.trow .icon-btn','.dl-mark','.shelf','.shelf h2','.card','.card-art','.card-title','.card-sub','#capsule','.cap-art','.cap-meta b','.cap-meta span','.cap-mid','.cap-mid .tbtn','#cap-play','.cap-right','.cap-right .tbtn','#cap-seek','#capvol','.capvol-btn','#ambient','#view h2'];
  const pick = (e) => { const r = e.getBoundingClientRect(), c = getComputedStyle(e);
    return { x: Math.round(r.x*10)/10, y: Math.round(r.y*10)/10, w: Math.round(r.width*10)/10, h: Math.round(r.height*10)/10,
      font: c.fontWeight + ' ' + c.fontSize + '/' + c.lineHeight + ' ' + c.fontFamily.split(',')[0], ls: c.letterSpacing, color: c.color, bg: c.backgroundColor, bgi: c.backgroundImage.slice(0, 200), radius: c.borderRadius, border: c.borderTopWidth + ' ' + c.borderTopColor, shadow: c.boxShadow, op: c.opacity, text: (e.textContent||'').trim().slice(0, 40) }; };
  const o = {}; for (const s of sel) { const els = [...document.querySelectorAll(s)]; if (els.length) o[s] = els.slice(0, s === '.trow' || s === '.rail-item' || s === '.rail-link' ? 20 : 3).map(pick); }
  o.vars = Object.fromEntries(['--tint-a','--rail','--cap-w','--cap-x','--top-h'].map(v => [v, getComputedStyle(document.documentElement).getPropertyValue(v)]));
  return JSON.stringify(o);
})()`;
const g = await send('Runtime.evaluate', { expression: expr, returnByValue: true });
fs.writeFileSync(out.replace(/\.png$/, '.json'), g.result.value);
await send('Browser.close').catch(() => {});
console.log('saved', out);

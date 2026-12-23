// Run with a trusted, standalone Neon Circuit Guppie HTML export as argv[2].
// Exercise the actual worker and structured cloning, without a GPU or browser.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const html = fs.readFileSync(process.argv[2], 'utf8');
const game = JSON.parse(html.split('const GAME=')[1].split('; const MODULE=')[0]);
const worker = Buffer.from(html.split('const WORKER="')[1].split('"')[0], 'base64').toString();
let last, copies = 0;
const self = {
  postMessage(data) {
    last = structuredClone(data);
    if (data.state) copies++;
  },
};
vm.runInNewContext(worker, { self, console, TextEncoder, TextDecoder, URL, performance, atob, btoa });
function send(data) {
  self.onmessage({ data });
  if (last.type === 'error') throw Error(last.message);
}
send({ type: 'boot', ...game.worker, persistence: game.persistence, savedState: null });
for (let i = 0; i < 2; i++) {
  send({ type: 'down', code: 'Enter' });
  send({ type: 'up', code: 'Enter' });
}
assert.equal(last.state.status, 'playing');
const times = [];
for (let i = 0; i < 180; i++) {
  if (i === 30) copies = 0;
  const start = performance.now();
  send({ type: 'input', values: {} });
  send({ type: 'frame', now: i * 1000 / 60 });
  assert.equal(last.type, 'frame');
  if (i >= 30) times.push(performance.now() - start);
}
console.log({ copies, elapsedMs: times.reduce((a, b) => a + b), p95Ms: times.sort((a, b) => a - b)[142] });
assert.equal(copies, 75, 'one state copy per tick at 30 Hz');

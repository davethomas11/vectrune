// Run with a trusted, standalone Neon Circuit Guppie HTML export as argv[2].
// Exercise the actual worker and structured cloning, without a GPU or browser.
const assert = require('node:assert/strict');
const worker = require('./guppie_worker.cjs')(process.argv[2]);
const { send } = worker;
let initial;
for (let i = 0; i < 2; i++) {
  send({ type: 'down', code: 'Enter' });
  send({ type: 'up', code: 'Enter' });
}
assert.equal(worker.last().state.status, 'playing');
const times = [];
for (let i = 0; i < 180; i++) {
  if (i === 30) initial = worker.copies();
  const start = performance.now();
  send({ type: 'input', values: {} });
  send({ type: 'frame', now: i * 1000 / 60 });
  assert.equal(worker.last().type, 'frame');
  if (i >= 30) times.push(performance.now() - start);
}
const copies = worker.copies() - initial;
console.log({ copies, elapsedMs: times.reduce((a, b) => a + b), p95Ms: times.sort((a, b) => a - b)[142] });
assert.equal(copies, 75, 'one state copy per tick at 30 Hz');

// Traverse every room with keyboard events. No state injection or teleportation.
const assert = require('node:assert/strict');
const { send, last } = require('./guppie_worker.cjs')(process.argv[2]);
const key = (code, held) => send({ type: held ? 'down' : 'up', code });
function press(code) {
  key(code, true);
  key(code, false);
}
let clock = 0;
const sounds = new Set();
const tick = () => {
  const frame = send({ type: 'frame', now: ++clock * 34 });
  for (const event of frame.audio || []) sounds.add(event.args[0]);
  return frame.state;
};
tick();
tick();

// Start X, end X, target altitude. Coast down between segments to recharge.
const routes = [
  [[20, 27, 6], [72, 97, 13], [120, 124, 6]],
  [[17, 26, 7], [28, 44, 10]],
  [[18, 23, 6], [25, 50, 10], [59, 77, 16]],
  [[15, 27, 10], [27, 56, 15]],
  [[12, 18, 13], [24, 38, 13], [42, 54, 17]],
  [[42, 47, 6]],
  [[42, 47, 6]],
];
for (const [sector, route] of routes.entries()) {
  press('Enter');
  assert.equal(last().state.sector, sector);
  press('KeyP');
  assert.equal(tick().status, 'paused');
  press('KeyP');
  let state = last().state;
  let thrust = false;
  key('KeyJ', true);
  key('KeyD', true);
  for (let frame = 0; frame < 730 && state.status === 'playing'; frame++) {
    const { x, z, vz } = state.player;
    const segment = route.find(([start, end]) => x >= start && x < end);
    const climb = !!segment && z + vz * 6 < segment[2];
    if (thrust !== climb) key('Space', climb);
    thrust = climb;
    if (x >= state.gate.x - 0.2) key('KeyD', false);
    state = tick();
  }
  assert.equal(state.status, 'clear', state.zone);
  assert.equal(state.lights.length, 3);
  assert.equal(state.best[sector], state.ticks);
  assert.match(state.details, /^(GOLD|SILVER|BRONZE)/);
  assert.equal(state.clock, (Math.floor(state.ticks * 100 / 30) / 100).toFixed(2).padStart(5, '0'));
  console.log(state.zone, state.ticks, 'ticks');
  for (const code of ['KeyD', 'KeyJ', 'Space']) key(code, false);
}
assert.ok(sounds.has('relay_laser'));
assert.ok(sounds.has('relay_burst'));

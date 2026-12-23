// Run against a standalone Guppie campaign export. Use real controls throughout.
const assert = require('node:assert/strict');
const { send } = require('./guppie_worker.cjs')(process.argv[2]);
let frames = 0;
let state;
function tick() {
  state = send({ type: 'frame', now: ++frames * 34 }).state;
}
function key(code, held) {
  send({ type: held ? 'down' : 'up', code });
}
function tap(code) {
  key(code, true);
  key(code, false);
}
tick();
tick();
assert.equal(state.status, 'title');
assert.equal(state.logo, 'STARFALL');
assert.equal(state.scenery[1].model, 'sf/kepler_exterior');
assert.equal(state.launch_text, 'Begin expedition');
const startZ = state.ship.z;
tick();
assert.notEqual(state.ship.z, startZ);
tap('Enter');
tick();
assert.ok(state.blackout > 0 && state.blackout < 1);
while (frames < 35 && (state.status === 'title' || state.blackout > 0)) tick();
assert.equal(state.status, 'intro');
assert.equal(state.logo, '');
assert.equal(state.launch_text, '');
assert.ok(state.crawl_text.includes('HELIOS'));
assert.ok(state.crawl_distance > 0);
tap('Enter');
while (frames < 55 && state.status === 'intro') tick();
assert.equal(state.status, 'landing');
assert.equal(state.crawl_text, '');
while (frames < 180 && (state.status !== 'playing' || state.blackout > 0)) tick();
assert.equal(state.status, 'playing');
tap('KeyP');
const start = state.player.x;
key('KeyD', true);
tick();
assert.equal(state.hold, true);
assert.equal(state.player.x, start);
tap('KeyP');
key('KeyJ', true);
let jumping = false;
while (frames < 410 && state.player.x < 48.5) {
  const jump = state.player.x > 21.5 && state.player.x < 25;
  if (jump !== jumping) key('Space', jump);
  jumping = jump;
  tick();
}
key('KeyD', false);
key('KeyJ', false);
const stationWidth = state.world.width;
const patrols = state.enemies.length;
key('KeyE', true);
tick();
assert.equal(state.sector_id, 'jet_vault');
assert.notEqual(state.world.width, stationWidth);
assert.equal(state.upgrade_snapshot.enemies.length, patrols);
key('KeyE', false);
tick();
key('KeyE', true);
tick();
assert.equal(state.sector_id, 'station');
assert.equal(state.upgrade_snapshot, null);
assert.equal(state.world.width, stationWidth);
assert.equal(state.enemies.length, patrols);
assert.equal(state.player.x, 46);
console.log('Campaign landing, pause, vault entry and station restoration passed');

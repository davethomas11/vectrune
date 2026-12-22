const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const test = require('node:test');
const vm = require('node:vm');

const source = fs.readFileSync(path.join(__dirname, '../../runtime/guppie/web.js'), 'utf8');
const start = source.indexOf('function stateValue(');
const end = source.indexOf('function encodeWrites(', start);
assert.ok(start >= 0 && end > start);
const context = {};
vm.runInNewContext(source.slice(start, end), context);

test('optional UI text and selection follow nullable menu state', () => {
  for (const state of [{ ui: { panel: null } }, { ui: {} }]) {
    assert.equal(context.uiValue(state, 'optional(ui.panel.title)'), '');
    assert.equal(context.uiValue(state, 'paragraphs(ui.panel.body)'), '');
    assert.equal(context.uiValue(state, 'selected(ui.panel.selected, 1)'), '');
  }
  const state = { ui: { panel: { title: 'MENU', body: 'FIRST|SECOND', choices: ['ONE', 'TWO'], selected: 1 } } };
  assert.equal(context.uiValue(state, 'optional(ui.panel.title)'), 'MENU');
  assert.equal(context.uiValue(state, 'paragraphs(ui.panel.body)'), 'FIRST\nSECOND');
  assert.equal(context.uiValue(state, 'optional(ui.panel.choices[1])'), 'TWO');
  assert.equal(context.uiValue(state, 'optional(ui.panel.choices[2])'), '');
  assert.equal(context.uiValue(state, 'selected(ui.panel.selected, 0)'), '');
  assert.equal(context.uiValue(state, 'selected(ui.panel.selected, 1)'), '>');
});

test('meter bindings track values and hide missing rows', () => {
  const state = { ui: { meters: [
    {label: 'AXEL', value: 4, max: 8},
    {label: 'BOSS', value: 5, max: 20}
  ] } };
  assert.equal(context.uiValue(state, 'meter(ui.meters, 0)'), 'AXEL [########--------] 4/8');
  assert.equal(context.uiValue(state, 'meter(ui.meters, 1)'), 'BOSS [####------------] 5/20');
  assert.equal(context.uiValue(state, 'meter(ui.meters, 2)'), '');
  state.ui.meters[0].value = 20;
  assert.equal(context.uiValue(state, 'meter(ui.meters, 0)'), 'AXEL [################] 20/8');
  state.ui.meters[0].max = 0;
  assert.equal(context.uiValue(state, 'meter(ui.meters, 0)'), 'AXEL [INVALID METER]');
  state.ui.meters[0].label = 1;
  assert.throws(() => context.uiValue(state, 'meter(ui.meters, 0)'), /Invalid Guppie meter label/);
});

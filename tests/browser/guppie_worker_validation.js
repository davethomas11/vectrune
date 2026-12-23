const assert = require('assert');
const fs = require('fs');
const vm = require('vm');

const source = fs.readFileSync('runtime/guppie/web-worker.js', 'utf8');
vm.runInNewContext(source + `
schema = {};
collections = [];
collectionSchemas = {};
validation = {
  implicitCollections: [], implicitModelStates: [], implicitFlatRecords: [],
  openModelRecords: [], omittedScalarFields: [], omittedRecordFields: [],
  omittedEmptyArrays: [], hostRecords: [], nullableRecords: {maybe: {}},
  recordFields: {config: ['enabled', 'fixed']},
  fixedArrayLengths: {'config.fixed': 2},
  nestedStringArrays: ['maybe.names'],
  nestedRecordArrays: {'maybe.items': {name: 'String'}},
  nestedRecordSources: {}, recordModelArrays: ['maybe.models'],
  mapTypes: {scores: 'Number'},
};
const valid = {config: {enabled: true, fixed: [1, 2]}, maybe: null, scores: {a: 1}};
validateState(valid);
validateState({...valid, maybe: {names: ['a'], items: [{name: 'a'}], models: [{x: 1, y: 2, model: 'm'}]}});
for (const state of [
  {...valid, config: {...valid.config, extra: 1}},
  {...valid, config: {...valid.config, fixed: [1]}},
  {...valid, scores: {a: 'bad'}},
  {...valid, maybe: {names: [1], items: [], models: []}},
  {...valid, maybe: {names: [], items: [{name: 1}], models: []}},
  {...valid, maybe: {names: [], items: [], models: [{x: 1, y: 2}]}},
]) assert.throws(() => validateState(state));
`, { assert, self: {} });

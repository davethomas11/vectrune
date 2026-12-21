let game;
let schema;
let implicitNumbers = [];
let collections;
let collectionSchemas;
let baseControls;
let rendererControls = null;
let controlCase = null;
let browserCommands = new Set();

function addBrowserCommands(profile) {
  if (!profile) return;
  for (const binding of Object.values(profile.gamepad)) {
    if (binding && typeof binding === 'object' && binding.command) browserCommands.add(binding.command);
  }
  if (profile.touch?.tap?.command) browserCommands.add(profile.touch.tap.command);
  for (const button of profile.touch?.buttons || []) if (button.command) browserCommands.add(button.command);
}

function syncControls() {
  if (!rendererControls) return;
  const state = JSON.parse(__RuneWeb.snapshot()).state;
  const value = stateValue(state, rendererControls.state);
  const selected = Object.hasOwn(rendererControls.cases, value) ? value : null;
  if (selected === controlCase) return;
  controlCase = selected;
  const controls = selected === null ? baseControls : rendererControls.cases[selected];
  game.setControls(controls.keys, controls.commands);
}

function stateValue(state, path) {
  let value = state;
  for (const part of path.replace(/\[(\d+)\]/g, '.$1').split('.')) {
    if (value == null || !(part in Object(value))) throw new Error(`Missing Guppie state ${path}`);
    value = value[part];
  }
  return value;
}

function checkType(value, type, path) {
  const valid = type === 'Number' ? typeof value === 'number' && Number.isFinite(value)
    : type === 'Bool' ? typeof value === 'boolean'
    : type === 'OptionalVoxelWorld' ? value === null || (typeof value === 'object' && !Array.isArray(value))
    : type === 'String' && typeof value === 'string';
  if (!valid) throw new Error(`Invalid Guppie state ${path}`);
}

function validateState(state) {
  for (const [path, type] of Object.entries(schema)) {
    if (collections.some(name => path === `@dynamic:${name}` || path === `${name}.length` || path.startsWith(`${name}[`))) continue;
    if (implicitNumbers.includes(path)) {
      if (!Object.hasOwn(state, path)) continue;
      checkType(state[path], 'Number', path);
      continue;
    }
    checkType(stateValue(state, path), type, path);
  }
  for (const name of collections) {
    const items = state[name];
    if (!Array.isArray(items) || items.length > 1024) throw new Error(`Invalid Guppie collection ${name}`);
    const fields = collectionSchemas[name];
    if (!fields) throw new Error(`Missing Guppie collection schema ${name}`);
    for (const item of items) {
      if (!item || typeof item !== 'object' || Array.isArray(item) ||
          Object.keys(item).length !== Object.keys(fields).length) {
        throw new Error(`Invalid Guppie collection item ${name}`);
      }
      for (const [field, type] of Object.entries(fields)) checkType(item[field], type, `${name}.${field}`);
    }
  }
}

self.onmessage = ({ data }) => {
  try {
    if (data.type === 'boot') {
      schema = data.schema;
      implicitNumbers = data.implicitNumbers || [];
      collections = data.collections;
      collectionSchemas = data.collectionSchemas;
      baseControls = { keys: data.keys, commands: data.commands };
      addBrowserCommands(data.browserControls);
      __RuneWeb.guppieCollections(data.collections, data.genericCollections, data.sharedCollections);
      __RuneWeb.guppieFixedArrays(data.fixedArrays);
      __RuneWeb.guppieSoundAssets(data.soundNames || []);
      __RuneWeb.guppieModelReferenceArrays(data.modelReferenceArrays || {});
      __RuneWeb.guppieImplicitNumbers(implicitNumbers, Object.keys(schema).filter(path => schema[path] === 'Number'));
      const invoke = (name, args = []) => __RuneWeb.invoke(name, args);
      game = GuppieLifecycle.create({
        tickRate: data.tickRate, keys: data.keys, commands: data.commands,
        initialize: () => invoke('initialize'),
        tick: input => { invoke('tick', [input]); syncControls(); },
        command: name => { invoke(name); syncControls(); },
        render: () => {},
      });
      game.start();
    } else if (data.type === 'controls') {
      rendererControls = data.controls;
      for (const profile of Object.values(rendererControls?.cases || {})) addBrowserCommands(profile.browserControls);
      controlCase = null;
      game.setControls(baseControls.keys, baseControls.commands);
      syncControls();
    } else if (data.type === 'frame') {
      game.advance(data.now);
    } else if (data.type === 'down') {
      game.keyDown(data.code, data.repeat);
    } else if (data.type === 'up') {
      game.keyUp(data.code);
    } else if (data.type === 'input') {
      game.setExternalInputs(data.values);
    } else if (data.type === 'command') {
      if (!browserCommands.has(data.name)) throw new Error(`Unknown Guppie browser command: ${data.name}`);
      game.runCommand(data.name);
    } else if (data.type === 'suspend') {
      game.suspend();
    } else {
      throw new Error(`Unknown Guppie worker message: ${data.type}`);
    }
    const snapshot = JSON.parse(__RuneWeb.snapshot());
    validateState(snapshot.state);
    const audio = JSON.parse(__RuneWeb.takeAudio());
    self.postMessage({ type: data.type, state: snapshot.state, audio });
  } catch (error) {
    self.postMessage({ type: 'error', message: String(error && (error.stack || error.message) || error) });
  }
};

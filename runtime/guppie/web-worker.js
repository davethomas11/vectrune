let game;
let schema;
let implicitNumbers = [];
let collections;
let collectionSchemas;
let baseControls;
let rendererControls = null;
let controlCase = null;
let browserCommands = new Set();
let persistence = null;
let persistenceDefaults = null;
let validation = {};
const OPTIONAL_TYPES = new Set(['OptionalBool', 'OptionalNumber', 'OptionalString']);
const MODEL_REQUIRED_FIELDS = [['x', 'Number'], ['y', 'Number'], ['model', 'String']];
const MODEL_OPTIONAL_FIELDS = [['z', 'Number'], ['angle', 'Number'], ['pitch', 'Number'], ['scale', 'Number'], ['visible', 'Bool'], ['dissolve', 'Number']];
let preparedSchema = [];
let preparedCollectionFields = {};

function restoreRecord(defaults, saved, path, maps) {
  const isRecord = value => value !== null && typeof value === 'object' && !Array.isArray(value);
  if (Object.hasOwn(maps, path)) {
    if (!isRecord(saved)) throw new Error(`Invalid saved state ${path}`);
    for (const value of Object.values(saved)) checkType(value, maps[path], path);
    return saved;
  }
  if (isRecord(defaults)) {
    if (!isRecord(saved)) throw new Error(`Invalid saved state ${path}`);
    return Object.fromEntries(Object.entries(defaults).map(([key, value]) => {
      if (!Object.hasOwn(saved, key)) throw new Error(`Missing saved state ${path}.${key}`);
      return [key, restoreRecord(value, saved[key], `${path}.${key}`, maps)];
    }));
  }
  const valid = typeof defaults === typeof saved &&
    (typeof saved !== 'number' || Number.isFinite(saved));
  if (!valid) throw new Error(`Invalid saved state ${path}`);
  return saved;
}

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
    : type === 'OptionalNumber' ? value === null || typeof value === 'number' && Number.isFinite(value)
    : type === 'OptionalBool' ? value === null || typeof value === 'boolean'
    : type === 'OptionalString' ? value === null || typeof value === 'string'
    : type === 'Null' ? value === null
    : type === 'OptionalRecord' ? value === null || typeof value === 'object' && !Array.isArray(value)
    : type === 'StringArray2' ? Array.isArray(value) && value.length === 2 && value.every(v => typeof v === 'string')
    : type === 'StringList' ? Array.isArray(value) && value.every(v => typeof v === 'string')
    : type === 'NumberList' ? Array.isArray(value) && value.length <= 1024 && value.every(v => typeof v === 'number' && Number.isFinite(v))
    : type === 'OptionalVoxelWorld' ? value === null || (typeof value === 'object' && !Array.isArray(value))
    : type === 'String' && typeof value === 'string';
  if (!valid) throw new Error(`Invalid Guppie state ${path}`);
}

function validateState(state) {
  const missing = (path) => {
    let value = state;
    for (const part of path.replace(/\[(\d+)\]/g, '.$1').split('.')) {
      if (value == null || !Object.hasOwn(value, part)) return true;
      value = value[part];
    }
    return false;
  };
  const absentParent = path => Object.keys(validation.nullableRecords).some(parent => {
    if (!path.startsWith(parent + '.') && !path.startsWith(parent + '[')) return false;
    if (missing(parent) && (validation.omittedRecordFields.includes(parent) ||
        validation.implicitFlatRecords.includes(parent) && !Object.hasOwn(state, parent))) return true;
    return stateValue(state, parent) === null;
  });
  const omitted = path => missing(path) && (
    validation.omittedRecordFields.includes(path) || validation.omittedEmptyArrays.includes(path) ||
    validation.implicitFlatRecords.includes(path));
  const record = value => value !== null && typeof value === 'object' && !Array.isArray(value);
  for (const [path, fields] of Object.entries(validation.recordFields)) {
    if (omitted(path) || absentParent(path)) continue;
    const value = stateValue(state, path);
    if (value === null && Object.hasOwn(validation.nullableRecords, path)) continue;
    if (!record(value) || Object.keys(value).some(field => !fields.includes(field)) ||
        fields.some(field => !Object.hasOwn(value, field) && !validation.openModelRecords.includes(path) &&
          !validation.omittedScalarFields.includes(`${path}.${field}`) &&
          !validation.omittedRecordFields.includes(`${path}.${field}`) &&
          !validation.omittedEmptyArrays.includes(`${path}.${field}`))) {
      throw new Error(`Invalid Guppie record ${path}`);
    }
  }
  for (const [path, length] of Object.entries(validation.fixedArrayLengths)) {
    if (omitted(path) || absentParent(path)) continue;
    const value = stateValue(state, path);
    if (!Array.isArray(value) || value.length !== length) throw new Error(`Invalid fixed array ${path}`);
  }
  for (const path of validation.nestedStringArrays) {
    if (absentParent(path)) continue;
    const value = stateValue(state, path);
    if (!Array.isArray(value) || value.length > 1024 || !value.every(item => typeof item === 'string')) {
      throw new Error(`Invalid string array ${path}`);
    }
  }
  const validRecord = (item, fields, optionalField) => {
    if (!record(item) || Object.keys(item).some(field => !Object.hasOwn(fields, field))) return false;
    return Object.entries(fields).every(([field, type]) => {
      const optional = optionalField(field, type);
      if (!Object.hasOwn(item, field)) return optional;
      if (optional && item[field] === null) return false;
      try { checkType(item[field], type, field); return true; } catch { return false; }
    });
  };
  for (const [path, fields] of Object.entries(validation.nestedRecordArrays)) {
    if (absentParent(path)) continue;
    const items = stateValue(state, path);
    const shared = collectionSchemas[validation.nestedRecordSources[path]];
    if (!Array.isArray(items) || items.length > 1024 || items.some(item =>
      !(Object.keys(fields).length && validRecord(item, fields, field => validation.omittedScalarFields.includes(`${path}[0].${field}`))) &&
      !(shared && validRecord(item, shared, (_, type) => ['OptionalBool', 'OptionalNumber', 'OptionalString'].includes(type))))) {
      throw new Error(`Invalid record array ${path}`);
    }
  }
  for (const path of validation.recordModelArrays) {
    if (absentParent(path)) continue;
    const items = stateValue(state, path);
    if (!Array.isArray(items) || items.length > 1024) throw new Error(`Invalid model array ${path}`);
    for (const item of items) {
      if (!record(item)) throw new Error(`Invalid model in ${path}`);
      for (const [field, type] of MODEL_REQUIRED_FIELDS) checkType(item[field], type, `${path}.${field}`);
      for (const [field, type] of MODEL_OPTIONAL_FIELDS) {
        if (item[field] !== undefined) checkType(item[field], type, `${path}.${field}`);
      }
    }
  }
  for (const [path, type] of Object.entries(validation.mapTypes)) {
    const value = stateValue(state, path);
    if (!record(value)) throw new Error(`Invalid Guppie map ${path}`);
    for (const item of Object.values(value)) checkType(item, type, path);
  }
  for (const entry of preparedSchema) {
    if (entry.isImplicitNumber) {
      if (!Object.hasOwn(state, entry.path)) continue;
      checkType(state[entry.path], 'Number', entry.path);
      continue;
    }
    if (entry.skipImplicitRoot && !Object.hasOwn(state, entry.root)) continue;
    let value = state, isMissing = false;
    for (let i = 0; i < entry.parts.length; i++) {
      const part = entry.parts[i];
      if (value == null || !Object.hasOwn(value, part)) { isMissing = true; break; }
      value = value[part];
    }
    if (isMissing) {
      if (entry.allowMissing || absentParent(entry.path)) continue;
      throw new Error(`Missing Guppie state ${entry.path}`);
    }
    checkType(value, entry.type, entry.path);
  }
  for (const name of collections) {
    const items = state[name];
    const isImplicit = validation.implicitCollections.includes(name);
    if (isImplicit && items === undefined) continue;
    if (!Array.isArray(items) || items.length > 1024) throw new Error(`Invalid Guppie collection ${name}`);
    const fields = collectionSchemas[name];
    if (!fields) {
      for (const item of items) {
        if (!item || typeof item !== 'object' || Array.isArray(item)) throw new Error(`Invalid model in ${name}`);
        for (const [field, type] of MODEL_REQUIRED_FIELDS) checkType(item[field], type, `${name}.${field}`);
        for (const [field, type] of MODEL_OPTIONAL_FIELDS) {
          if (item[field] !== undefined || !isImplicit) checkType(item[field], type, `${name}.${field}`);
        }
      }
      continue;
    }
    const fieldEntries = preparedCollectionFields[name];
    for (const item of items) {
      if (!item || typeof item !== 'object' || Array.isArray(item)) {
        throw new Error(`Invalid Guppie collection item ${name}`);
      }
      for (const field in item) {
        if (Object.hasOwn(item, field) && !Object.hasOwn(fields, field)) {
          throw new Error(`Invalid Guppie collection item ${name}`);
        }
      }
      for (let i = 0; i < fieldEntries.length; i++) {
        const [field, type, optional] = fieldEntries[i];
        if (optional && isImplicit && item[field] === undefined) continue;
        if (optional && isImplicit && item[field] === null) throw new Error(`Invalid Guppie state ${name}.${field}`);
        checkType(item[field], type, `${name}.${field}`);
      }
    }
  }
}

self.onmessage = ({ data }) => {
  try {
    if (data.type === 'boot') {
      schema = data.schema;
      validation = {
        implicitCollections: data.implicitCollections || [], implicitModelStates: data.implicitModelStates || [],
        implicitFlatRecords: data.implicitFlatRecords || [], openModelRecords: data.openModelRecords || [],
        omittedScalarFields: data.omittedScalarFields || [], omittedRecordFields: data.omittedRecordFields || [],
        hostRecords: data.hostRecords || [], nullableRecords: data.nullableRecords || {},
        omittedEmptyArrays: data.validation.omittedEmptyArrays, recordFields: data.validation.recordFields,
        fixedArrayLengths: data.validation.fixedArrayLengths, nestedStringArrays: data.validation.nestedStringArrays,
        nestedRecordArrays: data.validation.nestedRecordArrays, nestedRecordSources: data.validation.nestedRecordSources,
        recordModelArrays: data.validation.recordModelArrays, mapTypes: data.validation.mapTypes,
      };
      globalThis.__RuneSideMaps = data.sideMaps || {};
      implicitNumbers = data.implicitNumbers || [];
      collections = data.collections;
      collectionSchemas = data.collectionSchemas;
      preparedSchema = [];
      for (const [path, type] of Object.entries(schema)) {
        if (path.startsWith('@')) continue;
        if (collections.some(name => path === `@dynamic:${name}` || path === `${name}.length` || path.startsWith(`${name}[`))) continue;
        const root = path.split('.')[0];
        preparedSchema.push({
          path,
          type,
          root,
          parts: path.replace(/\[(\d+)\]/g, '.$1').split('.'),
          isImplicitNumber: implicitNumbers.includes(path),
          skipImplicitRoot: validation.implicitFlatRecords.includes(root) || validation.implicitModelStates.includes(root),
          allowMissing: validation.omittedScalarFields.includes(path)
            || validation.omittedRecordFields.includes(path)
            || validation.openModelRecords.includes(root)
            || validation.implicitModelStates.includes(root)
            || validation.hostRecords.includes(root),
        });
      }
      preparedCollectionFields = {};
      for (const [name, fields] of Object.entries(collectionSchemas)) {
        if (fields) {
          preparedCollectionFields[name] = Object.entries(fields).map(([field, type]) => [field, type, OPTIONAL_TYPES.has(type)]);
        }
      }
      baseControls = { keys: data.keys, commands: data.commands };
      addBrowserCommands(data.browserControls);
      __RuneWeb.guppieCollections(data.collections, data.genericCollections, data.sharedCollections, data.implicitCollections || []);
      __RuneWeb.guppieFixedArrays(data.fixedArrays);
      __RuneWeb.guppieSoundAssets(data.soundNames || []);
      __RuneWeb.guppieModelReferenceArrays(data.modelReferenceArrays || {});
      __RuneWeb.guppieImplicitNumbers(implicitNumbers, Object.keys(schema).filter(path => schema[path] === 'Number'));
      __RuneWeb.guppieImplicitScalars(data.implicitScalars || {});
      persistence = data.persistence || null;
      if (persistence) {
        persistenceDefaults = JSON.parse(__RuneWeb.snapshot()).state[persistence.state];
        if (!persistenceDefaults || typeof persistenceDefaults !== 'object' || Array.isArray(persistenceDefaults)) {
          throw new Error('Invalid Guppie persistence state');
        }
      }
      if (persistence && data.savedState !== null) {
        const value = restoreRecord(persistenceDefaults, data.savedState, persistence.state, persistence.maps);
        __RuneWeb.restoreGuppieState(persistence.state, value);
      }
      const invoke = (name, args = []) => __RuneWeb.invoke(name, args);
      game = GuppieLifecycle.create({
        tickRate: data.tickRate, keys: data.keys, commands: data.commands,
        initialize: () => invoke('initialize'),
        tick: input => { invoke(data.tickAction, [input]); syncControls(); },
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
      const moved = !!(data.lookDx || data.lookDy);
      if (moved) {
        try {
          __RuneWeb.invoke('mouse_look', [Number(data.lookDx) || 0, Number(data.lookDy) || 0]);
        } catch (e) {
          if (!String(e).includes('mouse_look')) throw e;
        }
      }
      // A display refresh can fall between simulation ticks. Release backpressure
      // without validating, serializing and copying an unchanged world.
      if (game.advance(data.now) === 0 && !moved) {
        self.postMessage({ type: 'frame', unchanged: true });
        return;
      }
    } else if (data.type === 'ui_click') {
      try {
        __RuneWeb.invoke('ui_click', [Number(data.x) || 0, Number(data.y) || 0]);
      } catch (e) {
        if (!String(e).includes('ui_click')) throw e;
      }
    } else if (data.type === 'mouse_look') {
      try {
        __RuneWeb.invoke('mouse_look', [Number(data.dx) || 0, Number(data.dy) || 0]);
      } catch (e) {
        if (!String(e).includes('mouse_look')) throw e;
      }
    } else if (data.type === 'down') {
      game.keyDown(data.code, data.repeat);
    } else if (data.type === 'up') {
      game.keyUp(data.code);
    } else if (data.type === 'input') {
      game.setExternalInputs(data.values);
      // The lifecycle latches input until the next tick. No action ran here.
      return;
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
    if (persistence) {
      const state = snapshot.state[persistence.state];
      restoreRecord(persistenceDefaults, state, persistence.state, persistence.maps);
    }
    const audio = JSON.parse(__RuneWeb.takeAudio());
    self.postMessage({ type: data.type, state: snapshot.state, audio });
  } catch (error) {
    self.postMessage({ type: 'error', message: String(error && (error.stack || error.message) || error) });
  }
};

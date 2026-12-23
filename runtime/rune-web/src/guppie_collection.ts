import { currentContext } from './context';

// Strict collection operations used only by the native Guppie interpreter.
export class GuppieCollectionError extends Error {}

function guppieRawObject(value: object): object {
  const record = value as Record<string, unknown>;
  const raw = record.__isProxy ? record.__raw : undefined;
  return raw !== null && typeof raw === 'object' ? raw : value;
}

export function trackGuppieModelArray(name: string, value: unknown): void {
  const context = currentContext();
  const fields = context?.guppieAction && context.guppieModelReferenceArrays?.[context.guppieAction]?.[name];
  if (!fields || !Array.isArray(value)) return;
  const raw = guppieRawObject(value);
  const existing = context?.guppieModelArrayFields?.get(raw);
  context?.guppieModelArrayFields?.set(raw, new Set([...(existing || []), ...fields]));
  for (const item of value) trackGuppieModelItem(value, item);
}

export function trackGuppieModelItem(array: unknown[], item: unknown): void {
  const context = currentContext();
  const fields = context?.guppieModelArrayFields?.get(guppieRawObject(array));
  if (!fields || item === null || typeof item !== 'object' || Array.isArray(item)) return;
  const raw = guppieRawObject(item);
  const existing = context?.guppieModelReferences?.get(raw);
  context?.guppieModelReferences?.set(raw, new Set([...(existing || []), ...fields]));
}

export function checkGuppieModelReference(target: unknown, key: unknown): void {
  if (typeof key !== 'string' || target === null || typeof target !== 'object'
      || !currentContext()?.guppieModelReferences?.get(guppieRawObject(target))?.has(key)) return;
  const record = target as Record<string, unknown>;
  if (record[key] == null) {
    throw new GuppieCollectionError(`missing nested model reference ${key}`);
  }
}

export function guardGuppieFixedArrays(state: Record<string, unknown>, names: string[]): void {
  for (const name of names) {
    const items = state[name];
    if (!Array.isArray(items)) throw new GuppieCollectionError(`invalid array ${name}`);
    const length = items.length;
    const check = (key: string | symbol): void => {
      if (typeof key === 'string' && key !== '' && (!Number.isNaN(Number(key)) || key === 'NaN')) {
        const index = Number(key);
        if (!Number.isFinite(index) || !Number.isInteger(index) || index < 0 || index >= length) {
          throw new GuppieCollectionError(`invalid index for ${name}`);
        }
      }
    };
    const wrap = (values: unknown[]): unknown[] => new Proxy(values, {
      get(target, key, receiver) {
        if (key === '__isProxy') return true;
        if (key === '__raw') return receiver;
        if (key === 'toJSON' && !(key in target)) {
          return () => target;
        }
        check(key);
        return Reflect.get(target, key, receiver);
      },
      set(target, key, value, receiver) {
        check(key);
        return Reflect.set(target, key, value, receiver);
      },
    });
    let proxy = wrap(items);
    Object.defineProperty(state, name, {
      enumerable: true,
      configurable: true,
      get: () => proxy,
      set: value => {
        if (value === proxy) return;
        if (!Array.isArray(value) || value.length !== length) {
          throw new GuppieCollectionError(`fixed array ${name} requires ${length} elements`);
        }
        proxy = wrap(value);
      },
    });
  }
}

export function guardGuppieCollections(state: Record<string, unknown>, names: string[], genericNames: string[] = [], sharedNames: string[] = [], implicitNames: string[] = []): void {
  const generic = new Set(genericNames);
  const shared = new Set(sharedNames);
  const implicit = new Set(implicitNames);
  for (const name of names) {
    let collection: unknown[] | undefined;
    const defaults = { z: 0, angle: 0, pitch: 0, scale: 1, visible: true, dissolve: 0 };
    const fillDefaults = (item: Record<string, unknown>) => {
      for (const [field, value] of Object.entries(defaults)) {
        if (!Object.prototype.hasOwnProperty.call(item, field)) item[field] = value;
      }
    };
    const wrap = (items: unknown[]): unknown[] => {
      if (!generic.has(name) && !implicit.has(name)) {
        for (const item of items) {
          if (item !== null && typeof item === 'object' && !Array.isArray(item)) {
            fillDefaults(item as Record<string, unknown>);
          }
        }
      }
      const proxy = new Proxy(items, {
        get(target, key, receiver) {
          if (key === '__isProxy') return true;
          if (key === '__raw') return proxy;
          if (key === 'toJSON' && !(key in target)) {
            return () => target;
          }
          if (key === 'push') return (item: Record<string, unknown>) => {
            if (target.length >= 1024) throw new GuppieCollectionError(`${name} exceeds capacity 1024`);
            if (generic.has(name) || implicit.has(name)) return target.push(item);
            if (!shared.has(name)) return target.push({ ...defaults, ...item });
            fillDefaults(item);
            return target.push(item);
          };
          if (key === 'splice') return (index: number, count: number) => {
            check(index, target.length);
            return target.splice(index, count);
          };
          if (typeof key === 'string' && key !== '' && (!Number.isNaN(Number(key)) || key === 'NaN')) {
            check(Number(key), target.length);
          }
          return Reflect.get(target, key, receiver);
        },
      });
      return proxy;
    };
    const check = (index: number, length: number) => {
      if (!Number.isFinite(index) || !Number.isInteger(index) || index < 0 || index >= length) {
        throw new GuppieCollectionError(`invalid index for ${name}`);
      }
    };
    if (implicit.has(name) && state[name] === undefined) {
      collection = undefined;
    } else {
      if (!Array.isArray(state[name])) throw new GuppieCollectionError(`invalid collection ${name}`);
      collection = wrap(state[name] as unknown[]);
    }
    Object.defineProperty(state, name, {
      enumerable: true,
      configurable: true,
      get: () => collection,
      set: (value: unknown) => {
        if (value === collection) return;
        if (!Array.isArray(value)) throw new GuppieCollectionError(`invalid collection ${name}`);
        collection = wrap(value);
      },
    });
  }
}

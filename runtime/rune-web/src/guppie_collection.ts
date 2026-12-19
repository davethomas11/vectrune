// Strict collection operations used only by the native Guppie interpreter.
export class GuppieCollectionError extends Error {}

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

export function guardGuppieCollections(state: Record<string, unknown>, names: string[], genericNames: string[] = [], sharedNames: string[] = []): void {
  const generic = new Set(genericNames);
  const shared = new Set(sharedNames);
  for (const name of names) {
    let collection: unknown[];
    const wrap = (items: unknown[]): unknown[] => {
      const proxy = new Proxy(items, {
        get(target, key, receiver) {
          if (key === '__isProxy') return true;
          if (key === '__raw') return proxy;
          if (key === 'push') return (item: Record<string, unknown>) => {
            if (target.length >= 1024) throw new GuppieCollectionError(`${name} exceeds capacity 1024`);
            if (generic.has(name)) return target.push(item);
            const defaults = { z: 0, angle: 0, pitch: 0, scale: 1, visible: true };
            if (!shared.has(name)) return target.push({ ...defaults, ...item });
            for (const [field, value] of Object.entries(defaults)) {
              if (!Object.prototype.hasOwnProperty.call(item, field)) item[field] = value;
            }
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
    collection = wrap(state[name] as unknown[]);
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

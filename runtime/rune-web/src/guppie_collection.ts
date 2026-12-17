// Strict collection operations used only by the native Guppie interpreter.
export class GuppieCollectionError extends Error {}

export function guardGuppieFixedArrays(state: Record<string, unknown>, names: string[]): void {
  for (const name of names) {
    const items = state[name];
    if (!Array.isArray(items)) throw new GuppieCollectionError(`invalid array ${name}`);
    const check = (key: string | symbol): void => {
      if (typeof key === 'string' && key !== '' && (!Number.isNaN(Number(key)) || key === 'NaN')) {
        const index = Number(key);
        if (!Number.isFinite(index) || !Number.isInteger(index) || index < 0 || index >= items.length) {
          throw new GuppieCollectionError(`invalid index for ${name}`);
        }
      }
    };
    const proxy = new Proxy(items, {
      get(target, key, receiver) {
        if (key === '__isProxy') return true;
        if (key === '__raw') return proxy;
        check(key);
        return Reflect.get(target, key, receiver);
      },
      set(target, key, value, receiver) {
        check(key);
        return Reflect.set(target, key, value, receiver);
      },
    });
    Object.defineProperty(state, name, {
      enumerable: true,
      configurable: true,
      get: () => proxy,
      set: value => {
        if (value !== proxy) throw new GuppieCollectionError(`fixed array ${name} cannot be replaced`);
      },
    });
  }
}

export function guardGuppieCollections(state: Record<string, unknown>, names: string[], genericNames: string[] = []): void {
  const generic = new Set(genericNames);
  for (const name of names) {
    let collection: unknown[];
    const wrap = (items: unknown[]): unknown[] => {
      const proxy = new Proxy(items, {
        get(target, key, receiver) {
          if (key === '__isProxy') return true;
          if (key === '__raw') return proxy;
          if (key === 'push') return (item: Record<string, unknown>) => {
            if (target.length >= 1024) throw new GuppieCollectionError(`${name} exceeds capacity 1024`);
            return target.push(generic.has(name) ? item : { z: 0, angle: 0, pitch: 0, scale: 1, visible: true, ...item });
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

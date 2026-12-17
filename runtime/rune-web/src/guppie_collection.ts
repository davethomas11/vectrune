// Strict collection operations used only by the native Guppie interpreter.
export class GuppieCollectionError extends Error {}

export function guardGuppieCollections(state: Record<string, unknown>, names: string[]): void {
  for (const name of names) {
    let collection: unknown[];
    const wrap = (items: unknown[]): unknown[] => {
      const proxy = new Proxy(items, {
        get(target, key, receiver) {
          if (key === '__isProxy') return true;
          if (key === '__raw') return proxy;
          if (key === 'push') return (item: Record<string, unknown>) => {
            if (target.length >= 1024) throw new GuppieCollectionError(`${name} exceeds capacity 1024`);
            return target.push({ z: 0, angle: 0, pitch: 0, scale: 1, visible: true, ...item });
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

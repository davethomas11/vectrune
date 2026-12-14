export function listMap(list: unknown, path: unknown): unknown[] {
  if (!Array.isArray(list)) throw new Error("list.map requires an array");
  if (typeof path !== "string" || path.split(".").some(part => !part || /\s/.test(part))) {
    throw new Error("list.map requires a dotted field path");
  }
  const segments = path.split(".");
  return Array.from(list, (item, index) => {
    let current: unknown = item;
    for (const segment of segments) {
      if (current === null || typeof current !== "object" || Array.isArray(current)
          || !Object.prototype.hasOwnProperty.call(current, segment)) {
        throw new Error(`list.map: missing field at index ${index}`);
      }
      current = (current as Record<string, unknown>)[segment];
      if (current === undefined) throw new Error(`list.map: missing field at index ${index}`);
    }
    return current;
  });
}

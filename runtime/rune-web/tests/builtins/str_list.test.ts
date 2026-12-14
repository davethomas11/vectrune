import { describe, expect, it } from "vitest";
import { createLocals, readPath, runBuiltin } from "./testUtils";

describe("str.*, list.*, and to-json Rune-Web builtins", () => {
  it("transforms strings with str.trim, str.lower, str.contains, str.split, str.join", () => {
    const locals = createLocals();
    locals.raw = "  Hello World  ";
    expect(runBuiltin("str.trim raw as trimmed", locals)).toBe("Hello World");
    expect(readPath(locals, "trimmed")).toBe("Hello World");

    expect(runBuiltin("str.lower trimmed as lowered", locals)).toBe("hello world");
    expect(runBuiltin('str.contains lowered "world" as hasWorld', locals)).toBe(true);
    expect(readPath(locals, "hasWorld")).toBe(true);

    expect(runBuiltin("str.split lowered as words", locals)).toEqual(["hello", "world"]);
    expect(runBuiltin('str.join words "-" as slug', locals)).toBe("hello-world");
    expect(readPath(locals, "slug")).toBe("hello-world");
  });

  it("sorts, slices, and serializes lists with list.sort-by, list.slice, and to-json", () => {
    const locals = createLocals();
    locals.items = [
      { name: "b", score: 10 },
      { name: "a", score: 50 },
      { name: "c", score: 30 },
    ];
    const sorted = runBuiltin('list.sort-by items "score" "desc" as ranked', locals) as any[];
    expect(sorted.map((x) => x.name)).toEqual(["a", "c", "b"]);

    const top2 = runBuiltin("list.slice ranked 0 2 as top", locals) as any[];
    expect(top2).toHaveLength(2);
    expect(readPath(locals, "top")[1].name).toBe("c");

    const encoded = runBuiltin("to-json top as jsonText", locals) as string;
    expect(JSON.parse(encoded)).toHaveLength(2);
    expect(readPath(locals, "jsonText")).toBe(encoded);
  });

  it("maps nested fields without changing the source and rejects invalid paths", () => {
    const locals = createLocals();
    locals.items = [{ Item: { ItemID: "a" } }, { Item: { ItemID: null } }];
    expect(runBuiltin('list.map items "Item.ItemID" as mapped', locals)).toEqual(["a", null]);
    expect(locals.items[0].Item.ItemID).toBe("a");
    locals.mapped = "unchanged";
    for (const command of [
      'list.map items "Item.missing" as mapped',
      'list.map items "Item..ItemID" as mapped',
      'list.map missing "Item.ItemID" as mapped',
      'list.map items as mapped',
      'list.map items "Item.ItemID" extra as mapped',
    ]) {
      expect(() => runBuiltin(command, locals)).toThrow("list.map");
      expect(locals.mapped).toBe("unchanged");
    }
    locals.items = [];
    expect(runBuiltin('list.map items "Item.ItemID" as mapped', locals)).toEqual([]);
  });
});

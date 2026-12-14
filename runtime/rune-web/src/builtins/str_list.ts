// Builtin commands: str.lower, str.trim, str.contains, str.split, str.join, list.sort-by, list.slice, to-json
import { evaluateExpression } from "../expression";
import { assignPath } from "../statement";
import { buildScope } from "../scope";
import type { BuiltinCommand, CommandResult } from "./command";
import { listMap } from "../../../shared/list_map";

function splitAs(rest: string): [string, string | undefined] {
  const match = rest.match(/^(.*?)\s+as\s+([A-Za-z_][\w.[\]]*)$/);
  if (match) return [match[1].trim(), match[2].trim()];
  return [rest.trim(), undefined];
}

function splitArgs(raw: string): string[] {
  const args: string[] = [];
  let current = "";
  let inStr = false;
  let quote = "";
  let escaped = false;
  let depth = 0;
  for (let i = 0; i < raw.length; i++) {
    const ch = raw[i];
    if (inStr) {
      current += ch;
      if (escaped) escaped = false;
      else if (ch === "\\") escaped = true;
      else if (ch === quote) inStr = false;
    } else if (ch === '"' || ch === "'") {
      inStr = true;
      quote = ch;
      current += ch;
    } else if (ch === "(" || ch === "[" || ch === "{") {
      depth++;
      current += ch;
    } else if (ch === ")" || ch === "]" || ch === "}") {
      if (depth > 0) depth--;
      current += ch;
    } else if ((ch === " " || ch === "\t") && depth === 0) {
      if (current) {
        args.push(current);
        current = "";
      }
    } else {
      current += ch;
    }
  }
  if (current) args.push(current);
  return args;
}

function toText(value: unknown): string {
  if (value === null || value === undefined) return "";
  if (typeof value === "object") return JSON.stringify(value);
  return String(value);
}

function finish(result: any, target: string | undefined, locals: any): CommandResult {
  if (target) assignPath(target, result, locals);
  return result;
}

export const strLowerCommand: BuiltinCommand = {
  prefix: ["str.lower"],
  signature: "str.lower <expr> [as <var>]",
  description: "Convert a value to a lowercase string",
  handler(statement: string, locals: any): CommandResult {
    if (!statement.startsWith("str.lower ")) return undefined;
    const [expr, target] = splitAs(statement.slice(10));
    if (!expr) return undefined;
    const result = toText(evaluateExpression(expr, buildScope(locals))).toLowerCase();
    return finish(result, target, locals);
  },
};

export const strTrimCommand: BuiltinCommand = {
  prefix: ["str.trim"],
  signature: "str.trim <expr> [as <var>]",
  description: "Remove leading and trailing whitespace from a string",
  handler(statement: string, locals: any): CommandResult {
    if (!statement.startsWith("str.trim ")) return undefined;
    const [expr, target] = splitAs(statement.slice(9));
    if (!expr) return undefined;
    const result = toText(evaluateExpression(expr, buildScope(locals))).trim();
    return finish(result, target, locals);
  },
};

export const strContainsCommand: BuiltinCommand = {
  prefix: ["str.contains"],
  signature: "str.contains <haystack> <needle> [as <var>]",
  description: "Check whether a string contains a substring",
  handler(statement: string, locals: any): CommandResult {
    if (!statement.startsWith("str.contains ")) return undefined;
    const [expr, target] = splitAs(statement.slice(13));
    const args = splitArgs(expr);
    if (args.length < 2) return undefined;
    const scope = buildScope(locals);
    const hay = toText(evaluateExpression(args[0], scope));
    const needle = toText(evaluateExpression(args.slice(1).join(" "), scope));
    return finish(hay.includes(needle), target, locals);
  },
};

export const strSplitCommand: BuiltinCommand = {
  prefix: ["str.split"],
  signature: "str.split <text> [separator] [as <var>]",
  description: "Split a string on whitespace or an explicit separator into an array",
  handler(statement: string, locals: any): CommandResult {
    if (!statement.startsWith("str.split ")) return undefined;
    const [expr, target] = splitAs(statement.slice(10));
    const args = splitArgs(expr);
    if (!args.length) return undefined;
    const scope = buildScope(locals);
    const text = toText(evaluateExpression(args[0], scope));
    const result = args.length >= 2
      ? text.split(toText(evaluateExpression(args.slice(1).join(" "), scope)))
      : (text.trim() ? text.trim().split(/\s+/) : []);
    return finish(result, target, locals);
  },
};

export const strJoinCommand: BuiltinCommand = {
  prefix: ["str.join"],
  signature: "str.join <array> [separator] [as <var>]",
  description: "Join array elements into a single string with an optional separator",
  handler(statement: string, locals: any): CommandResult {
    if (!statement.startsWith("str.join ")) return undefined;
    const [expr, target] = splitAs(statement.slice(9));
    const args = splitArgs(expr);
    if (!args.length) return undefined;
    const scope = buildScope(locals);
    const list = evaluateExpression(args[0], scope);
    const sep = args.length >= 2 ? toText(evaluateExpression(args.slice(1).join(" "), scope)) : "";
    const result = Array.isArray(list) ? list.map(toText).join(sep) : "";
    return finish(result, target, locals);
  },
};

export const listSortByCommand: BuiltinCommand = {
  prefix: ["list.sort-by"],
  signature: "list.sort-by <array> <field> [asc|desc] [as <var>]",
  description: "Return a new array sorted by a numeric or string object field",
  handler(statement: string, locals: any): CommandResult {
    if (!statement.startsWith("list.sort-by ")) return undefined;
    const [expr, target] = splitAs(statement.slice(13));
    const args = splitArgs(expr);
    if (args.length < 2) return undefined;
    const scope = buildScope(locals);
    const list = evaluateExpression(args[0], scope);
    const field = toText(evaluateExpression(args[1], scope));
    const dir = args[2] ? toText(evaluateExpression(args[2], scope)).toLowerCase() : "asc";
    const mult = dir === "desc" ? -1 : 1;
    const result = Array.isArray(list)
      ? [...list].sort((a: any, b: any) => {
          const av = a && typeof a === "object" ? a[field] : a;
          const bv = b && typeof b === "object" ? b[field] : b;
          if (typeof av === "number" && typeof bv === "number") return (av - bv) * mult;
          return toText(av).localeCompare(toText(bv)) * mult;
        })
      : [];
    return finish(result, target, locals);
  },
};

export const listSliceCommand: BuiltinCommand = {
  prefix: ["list.slice"],
  signature: "list.slice <array> <start> [end] [as <var>]",
  description: "Return a shallow subarray slice from start to optional end index",
  handler(statement: string, locals: any): CommandResult {
    if (!statement.startsWith("list.slice ")) return undefined;
    const [expr, target] = splitAs(statement.slice(11));
    const args = splitArgs(expr);
    if (args.length < 2) return undefined;
    const scope = buildScope(locals);
    const list = evaluateExpression(args[0], scope);
    const start = Number(evaluateExpression(args[1], scope)) || 0;
    const end = args[2] !== undefined ? Number(evaluateExpression(args[2], scope)) : undefined;
    const result = Array.isArray(list) ? list.slice(start, end) : [];
    return finish(result, target, locals);
  },
};

export const listMapCommand: BuiltinCommand = {
  prefix: ["list.map"],
  signature: "list.map <array> <field-path> [as <var>]",
  description: "Return an array of values selected by a dotted field path",
  handler(statement: string, locals: any): CommandResult {
    const [expr, target] = splitAs(statement.slice("list.map".length));
    const args = splitArgs(expr);
    if (args.length !== 2) throw new Error("list.map requires an array and a dotted field path");
    const scope = buildScope(locals);
    return finish(listMap(evaluateExpression(args[0], scope), evaluateExpression(args[1], scope)), target, locals);
  },
};

export const toJsonCommand: BuiltinCommand = {
  prefix: ["to-json"],
  signature: "to-json <expr> [as <var>]",
  description: "Serialize a value to a JSON string",
  handler(statement: string, locals: any): CommandResult {
    if (!statement.startsWith("to-json ")) return undefined;
    const [expr, target] = splitAs(statement.slice(8));
    if (!expr) return undefined;
    const value = evaluateExpression(expr, buildScope(locals));
    return finish(JSON.stringify(value ?? null), target, locals);
  },
};

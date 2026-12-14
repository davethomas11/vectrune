// ============================================================================
// Builtins — emulate server-side Vectrune built-in commands
// ============================================================================

import { summarize, SUMMARIZE_USAGE } from './summarize';
import type { RequestContext } from './context';
import { buildScopeFromContext } from './context';
import { evaluateExpression, resolvePath, splitPathSegments, tryParseLiteral, valueToString } from './evaluate';
import { listMap } from '../../../shared/list_map';

// Sentinel returned when a builtin calls respond (halts execution)
export const RESPONDED = Symbol('RESPONDED');

// ---------------------------------------------------------------------------
// Placeholder expansion (for log messages)
// ---------------------------------------------------------------------------

function expandPlaceholders(template: string, scope: Record<string, unknown>): string {
  return template.replace(/\{([^}]+)\}/g, (_match, expr) => {
    const val = evaluateExpression(expr.trim(), scope);
    return val !== undefined ? valueToString(val) : `{${expr}}`;
  });
}

function interpolateResponse(template: string, scope: Record<string, unknown>): string {
  return template.replace(/\\[{}]|\{([^{}]+)\}/g, (whole, expression: string | undefined) => {
    if (expression === undefined) return whole.slice(1);
    const expr = expression.trim();
    const pretty = /^pretty (.+)$/.exec(expr);
    const path = pretty ? pretty[1].trim() : expr;
    const value = path === 'null' ? null : tryParseLiteral(path) ?? resolvePath(path, scope);
    if (value === undefined) return whole;
    if (pretty) return JSON.stringify(value, null, 2);
    return value === null ? 'null' : valueToString(value);
  });
}

// ---------------------------------------------------------------------------
// Validate builtin
// ---------------------------------------------------------------------------

function validate(args: string[], ctx: RequestContext): void {
  // Forms:
  //   validate body #Schema
  //   validate body.field == "value" "Custom message"
  if (!args.length) return;

  const firstArg = args[0];
  const scope = buildScopeFromContext(ctx);

  // Schema validation: validate <expr> #SchemaName
  const schemaRef = args.find(a => a.startsWith('#'));
  if (schemaRef) {
    const schemaName = schemaRef.slice(1);
    const schema = ctx.schemas[schemaName];
    const dataExpr = args.filter(a => !a.startsWith('#')).join(' ');
    const data = evaluateExpression(dataExpr || firstArg, scope) as Record<string, unknown>;
    if (!schema || !data || typeof data !== 'object') {
      ctx.response = {
        status: 400,
        body: schema ? `Invalid data for schema ${schemaName}` : `Unknown schema: ${schemaName}`,
        logs: ctx.logs,
      };
      return;
    }
    for (const [field, fieldType] of Object.entries(schema.fields)) {
      if (!(field in data)) {
        ctx.response = {
          status: 400,
          body: `Missing required field: ${field}`,
          logs: ctx.logs,
        };
        return;
      }
      const val = data[field];
      if (fieldType === 'number' && typeof val !== 'number' && isNaN(Number(val))) {
        ctx.response = {
          status: 400,
          body: `Field ${field} must be a number`,
          logs: ctx.logs,
        };
        return;
      }
    }
    return;
  }

  // Conditional validation: validate <condition> "message"
  const msgArg = args.find(a => a.startsWith('"') || a.startsWith("'"));
  const conditionParts = args.filter(a => a !== msgArg);
  const condition = conditionParts.join(' ');
  const message = msgArg ? msgArg.slice(1, -1) : 'Validation failed';

  if (!Boolean(evaluateExpression(condition, scope))) {
    ctx.response = {
      status: 400,
      body: message,
      logs: ctx.logs,
    };
  }
}

// ---------------------------------------------------------------------------
// CSV helpers
// ---------------------------------------------------------------------------

function parseCsvKey(arg: string): string {
  return arg.replace(/^["']|["']$/g, '');
}

// ---------------------------------------------------------------------------
// Main builtin dispatcher
// ---------------------------------------------------------------------------

/**
 * Execute a builtin command.
 * Returns RESPONDED if respond was called (executor should stop),
 * or a value if the builtin was used as an expression on the RHS of an assignment.
 * Returns undefined for builtins that produce no expression value.
 */
export function executeBuiltin(
  name: string,
  args: string[],
  ctx: RequestContext,
  assignTarget?: string,
): typeof RESPONDED | unknown {
  const scope = buildScopeFromContext(ctx);

  // -------------------------------------------------------------------------
  // log
  // -------------------------------------------------------------------------
  if (name === 'log') {
    const raw = args.map(a => a.replace(/^["']|["']$/g, '')).join(' ');
    const expanded = expandPlaceholders(raw, scope);
    ctx.logs.push(expanded);
    return undefined;
  }

  // -------------------------------------------------------------------------
  // respond / return
  // -------------------------------------------------------------------------
  if (name === 'respond' || name === 'return') {
    let status = 200;
    let bodyExpr: string;

    if (args.length >= 2 && /^\d{3}$/.test(args[0])) {
      status = Number(args[0]);
      bodyExpr = args.slice(1).join(' ');
    } else {
      bodyExpr = args.join(' ');
    }

    const evaluated = evaluateExpression(bodyExpr, scope);
    const quoted = bodyExpr.startsWith('"') && bodyExpr.endsWith('"');
    const isMessage = quoted || resolvePath(bodyExpr, scope) === undefined;
    const body = name === 'respond' && isMessage && typeof evaluated === 'string'
      ? interpolateResponse(evaluated, scope)
      : evaluated;
    ctx.response = { status, body, logs: ctx.logs };
    return RESPONDED;
  }

  // -------------------------------------------------------------------------
  // parse-json
  // -------------------------------------------------------------------------
  if (name === 'parse-json') {
    const sourceExpr = args[0];
    let rawStr: string;

    if (sourceExpr) {
      const val = evaluateExpression(sourceExpr, scope);
      rawStr = typeof val === 'string' ? val : JSON.stringify(val);
    } else {
      rawStr = ctx.body ?? '';
    }

    let parsed: unknown;
    try { parsed = JSON.parse(rawStr); } catch (_) {
      try { parsed = JSON.parse(rawStr.replace(/\\"/g, '"')); } catch (_) { parsed = rawStr; }
    }

    if (assignTarget) {
      ctx.state[assignTarget] = parsed;
    } else {
      ctx.parsedBody = parsed;
      ctx.state['body'] = parsed;
    }
    return parsed;
  }

  // -------------------------------------------------------------------------
  // validate
  // -------------------------------------------------------------------------
  if (name === 'validate') {
    validate(args, ctx);
    if (ctx.response) return RESPONDED;
    return undefined;
  }

  // -------------------------------------------------------------------------
  // csv.read
  // -------------------------------------------------------------------------
  if (name === 'csv.read') {
    const filename = parseCsvKey(args[0] ?? '');
    const data = ctx.fileStore[filename] ?? [];
    if (assignTarget) ctx.state[assignTarget] = data;
    return data;
  }

  // -------------------------------------------------------------------------
  // csv.write
  // -------------------------------------------------------------------------
  if (name === 'csv.write') {
    const filename = parseCsvKey(args[0] ?? '');
    const dataExpr = args[1] ?? '';
    const data = evaluateExpression(dataExpr, scope);
    ctx.fileStore[filename] = Array.isArray(data) ? data as unknown[] : [];
    return undefined;
  }

  // -------------------------------------------------------------------------
  // csv.append
  // -------------------------------------------------------------------------
  if (name === 'csv.append') {
    const filename = parseCsvKey(args[0] ?? '');
    const dataExpr = args.slice(1).join(' ');
    const row = evaluateExpression(dataExpr, scope);
    if (!ctx.fileStore[filename]) ctx.fileStore[filename] = [];
    ctx.fileStore[filename].push(row);
    return undefined;
  }

  // -------------------------------------------------------------------------
  // json.read
  // -------------------------------------------------------------------------
  if (name === 'json.read') {
    const filename = parseCsvKey(args[0] ?? '');
    const data = ctx.fileStore[filename] ?? null;
    if (assignTarget) ctx.state[assignTarget] = data;
    return data;
  }

  // -------------------------------------------------------------------------
  // memory.set / set-memory
  // -------------------------------------------------------------------------
  if (name === 'memory.set' || name === 'set-memory') {
    if (args.length >= 2) {
      const key = parseCsvKey(args[0]);
      const val = evaluateExpression(args.slice(1).join(' '), scope);
      ctx.memoryStore[key] = val;
    } else if (args.length === 1) {
      // set-memory varName — stores ctx.state[varName] under key varName
      const key = args[0];
      const val = ctx.state[key];
      ctx.memoryStore[key] = val;
    }
    return undefined;
  }

  // -------------------------------------------------------------------------
  // memory.get / get-memory
  // -------------------------------------------------------------------------
  if (name === 'memory.get' || name === 'get-memory') {
    const key = parseCsvKey(args[0]);
    const val = ctx.memoryStore[key];
    if (assignTarget) ctx.state[assignTarget] = val;
    return val;
  }

  // -------------------------------------------------------------------------
  // memory.del / del-memory
  // -------------------------------------------------------------------------
  if (name === 'memory.del' || name === 'del-memory') {
    const key = parseCsvKey(args[0]);
    delete ctx.memoryStore[key];
    return undefined;
  }

  // -------------------------------------------------------------------------
  // memory.clear / clear-memory
  // -------------------------------------------------------------------------
  if (name === 'memory.clear' || name === 'clear-memory') {
    for (const k of Object.keys(ctx.memoryStore)) {
      delete ctx.memoryStore[k];
    }
    return undefined;
  }

  // -------------------------------------------------------------------------
  // append / memory.append
  // -------------------------------------------------------------------------
  if (name === 'memory.append') {
    const key = parseCsvKey(args[0]);
    const target = ctx.memoryStore[key] ?? (ctx.memoryStore[key] = []);
    if (!Array.isArray(target)) throw new Error(`Memory '${key}' is not a list`);
    target.push(evaluateExpression(args.slice(1).join(' '), scope));
    return undefined;
  }
  if (name === 'append') {
    const targetExpr = args[0];
    const val = evaluateExpression(args.slice(1).join(' '), scope);
    const target = resolvePath(targetExpr, { ...ctx.state, ...ctx.pathParams });
    if (Array.isArray(target)) {
      target.push(val);
    }
    return undefined;
  }

  // -------------------------------------------------------------------------
  // is-set
  // -------------------------------------------------------------------------
  if (name === 'is-set') {
    const pathExpr = args.join(' ').trim();
    const val = resolvePath(pathExpr, scope);
    const result = val !== undefined && val !== null;
    if (assignTarget) ctx.state[assignTarget] = result;
    return result;
  }

  // -------------------------------------------------------------------------
  // delete
  // -------------------------------------------------------------------------
  if (name === 'delete') {
    const segments = splitPathSegments(args.join(' '));
    if (segments.length === 1) {
      delete ctx.state[segments[0]];
    } else {
      // Traverse to parent and delete final key
      const parentExpr = segments.slice(0, -1).join('.');
      const parent = resolvePath(parentExpr, scope) as Record<string, unknown>;
      if (parent && typeof parent === 'object') {
        const finalKey = segments[segments.length - 1];
        if (Array.isArray(parent) && !isNaN(Number(finalKey))) {
          (parent as unknown[]).splice(Number(finalKey), 1);
        } else {
          delete (parent as Record<string, unknown>)[finalKey];
        }
      }
    }
    return undefined;
  }

  // -------------------------------------------------------------------------
  // stop
  // -------------------------------------------------------------------------
  if (name === 'stop') {
    ctx.response = { status: 200, body: null, logs: ctx.logs };
    return RESPONDED;
  }

  // -------------------------------------------------------------------------
  // load-rune (stub — returns empty in emulator)
  // -------------------------------------------------------------------------
  if (name === 'load-rune') {
    if (assignTarget) ctx.state[assignTarget] = null;
    return null;
  }

  if (name === "to-number") {
    const raw = args.join(" ").trim();
    const val = evaluateExpression(raw, scope);
    const num = Number(val);
    const result = isNaN(num) ? null : num;
    if (assignTarget) ctx.state[assignTarget] = result;
    return result;
  }
  if (name === "to-string") {
    const raw = args.join(" ").trim();
    const val = evaluateExpression(raw, scope);
    const result = val !== null && val !== undefined ? String(val) : "";
    if (assignTarget) ctx.state[assignTarget] = result;
    return result;
  }
  if (name === "to-bool") {
    const raw = args.join(" ").trim();
    const val = evaluateExpression(raw, scope);
    const result = typeof val === "string" ? (val.toLowerCase() === "true" || val === "1") : Boolean(val);
    if (assignTarget) ctx.state[assignTarget] = result;
    return result;
  }
  if (name === "to-json") {
    const raw = args.join(" ").trim();
    const val = evaluateExpression(raw, scope);
    const result = JSON.stringify(val ?? null);
    if (assignTarget) ctx.state[assignTarget] = result;
    return result;
  }
  if (name === "str.lower") {
    const val = evaluateExpression(args.join(" ").trim(), scope);
    const result = valueToString(val).toLowerCase();
    if (assignTarget) ctx.state[assignTarget] = result;
    return result;
  }
  if (name === "str.trim") {
    const val = evaluateExpression(args.join(" ").trim(), scope);
    const result = valueToString(val).trim();
    if (assignTarget) ctx.state[assignTarget] = result;
    return result;
  }
  if (name === "str.contains") {
    const hay = valueToString(evaluateExpression(args[0] ?? "", scope));
    const needle = valueToString(evaluateExpression(args.slice(1).join(" "), scope));
    const result = hay.includes(needle);
    if (assignTarget) ctx.state[assignTarget] = result;
    return result;
  }
  if (name === "str.split") {
    const text = valueToString(evaluateExpression(args[0] ?? "", scope));
    const result = args.length >= 2
      ? text.split(valueToString(evaluateExpression(args.slice(1).join(" "), scope)))
      : (text.trim() ? text.trim().split(/\s+/) : []);
    if (assignTarget) ctx.state[assignTarget] = result;
    return result;
  }
  if (name === "str.join") {
    const list = evaluateExpression(args[0] ?? "", scope);
    const sep = args.length >= 2 ? valueToString(evaluateExpression(args.slice(1).join(" "), scope)) : "";
    const result = Array.isArray(list) ? list.map(valueToString).join(sep) : "";
    if (assignTarget) ctx.state[assignTarget] = result;
    return result;
  }
  if (name === "list.sort-by") {
    const list = evaluateExpression(args[0] ?? "", scope);
    const field = valueToString(evaluateExpression(args[1] ?? "", scope));
    const dir = args[2] ? valueToString(evaluateExpression(args[2], scope)).toLowerCase() : "asc";
    const mult = dir === "desc" ? -1 : 1;
    const result = Array.isArray(list)
      ? [...list].sort((a, b) => {
          const av = (a && typeof a === "object") ? (a as Record<string, unknown>)[field] : a;
          const bv = (b && typeof b === "object") ? (b as Record<string, unknown>)[field] : b;
          if (typeof av === "number" && typeof bv === "number") return (av - bv) * mult;
          return valueToString(av).localeCompare(valueToString(bv)) * mult;
        })
      : [];
    if (assignTarget) ctx.state[assignTarget] = result;
    return result;
  }
  if (name === "list.slice") {
    const list = evaluateExpression(args[0] ?? "", scope);
    const start = Number(evaluateExpression(args[1] ?? "0", scope)) || 0;
    const end = args[2] !== undefined ? Number(evaluateExpression(args[2], scope)) : undefined;
    const result = Array.isArray(list) ? list.slice(start, end) : [];
    if (assignTarget) ctx.state[assignTarget] = result;
    return result;
  }
  if (name === "list.map") {
    if (args.length !== 2) throw new Error("list.map requires an array and a dotted field path");
    const result = listMap(evaluateExpression(args[0], scope), evaluateExpression(args[1], scope));
    if (assignTarget) ctx.state[assignTarget] = result;
    return result;
  }
  if (name === "uuid.v4" || name === "uuid") {
    const result = "xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx".replace(/[xy]/g, (c) => {
      const r = Math.random() * 16 | 0;
      const v = c === "x" ? r : (r & 0x3 | 0x8);
      return v.toString(16);
    });
    if (assignTarget) ctx.state[assignTarget] = result;
    return result;
  }
  if (name === "now") {
    const fmt = (args[0] ?? "").replace(/["']/g, "").toLowerCase();
    const now = new Date();
    const result = fmt === "millis" ? now.getTime() : fmt === "unix" || fmt === "seconds" ? Math.floor(now.getTime() / 1000) : now.toISOString();
    if (assignTarget) ctx.state[assignTarget] = result;
    return result;
  }

  if (name === 'summarize') {
    const tokens = args.map(arg => arg.startsWith('"') && arg.endsWith('"') ? arg.slice(1, -1) : arg);
    try {
      if (![3, 5].includes(tokens.length) || tokens[1] !== 'by') throw new Error(SUMMARIZE_USAGE);
      const records = resolvePath(tokens[0], scope);
      if (records === undefined) throw new Error(`summarize: source '${tokens[0]}' was not found`);
      const result = summarize(records, tokens[2], tokens[3], tokens[4]);
      if (assignTarget) ctx.state[assignTarget] = result;
      ctx.state.___last_exec_result___ = result;
      return result;
    } catch (error) {
      ctx.response = { status: 500, body: (error as Error).message, logs: ctx.logs };
      return RESPONDED;
    }
  }

  // Unknown builtin — log a warning and continue
  ctx.logs.push(`[emulator] Unknown builtin: ${name}`);
  return undefined;
}

// ---------------------------------------------------------------------------
// Check if a first-token string is a known builtin
// ---------------------------------------------------------------------------

const KNOWN_BUILTINS = new Set([
  'log', 'respond', 'return',
  'parse-json',
  'validate',
  'csv.read', 'csv.write', 'csv.append',
  'json.read', 'json.write',
  'memory.set', 'memory.get', 'memory.clear', 'memory.del',
  'set-memory', 'get-memory', 'clear-memory', 'del-memory',
  'append', 'memory.append',
  'load-rune',
  'is-set',
  'delete',
  'stop', 'to-number', 'to-string', 'to-bool', 'to-json', 'uuid.v4', 'uuid', 'now', 'summarize',
  'str.lower', 'str.trim', 'str.contains', 'str.split', 'str.join',
  'list.sort-by', 'list.slice', 'list.map',
]);

export function isBuiltin(name: string): boolean {
  return KNOWN_BUILTINS.has(name);
}

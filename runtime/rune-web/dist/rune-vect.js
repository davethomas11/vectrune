"use strict";
var __RuneVect = (() => {
  var __defProp = Object.defineProperty;
  var __getOwnPropDesc = Object.getOwnPropertyDescriptor;
  var __getOwnPropNames = Object.getOwnPropertyNames;
  var __hasOwnProp = Object.prototype.hasOwnProperty;
  var __export = (target, all) => {
    for (var name in all)
      __defProp(target, name, { get: all[name], enumerable: true });
  };
  var __copyProps = (to, from, except, desc) => {
    if (from && typeof from === "object" || typeof from === "function") {
      for (let key of __getOwnPropNames(from))
        if (!__hasOwnProp.call(to, key) && key !== except)
          __defProp(to, key, { get: () => from[key], enumerable: !(desc = __getOwnPropDesc(from, key)) || desc.enumerable });
    }
    return to;
  };
  var __toCommonJS = (mod) => __copyProps(__defProp({}, "__esModule", { value: true }), mod);

  // src/vect.ts
  var vect_exports = {};
  __export(vect_exports, {
    run: () => run
  });

  // src/equality.ts
  function strictEqual(a, b) {
    if (a === b) return true;
    if (a == null || b == null) return a == null && b == null;
    if (typeof a !== "object" || typeof b !== "object") return false;
    if (Array.isArray(a) || Array.isArray(b))
      return Array.isArray(a) && Array.isArray(b) && a.length === b.length && a.every((value, i) => strictEqual(value, b[i]));
    const left = a, right = b;
    const keys = Object.keys(left);
    return keys.length === Object.keys(right).length && keys.every((key) => Object.prototype.hasOwnProperty.call(right, key) && strictEqual(left[key], right[key]));
  }

  // src/pixel3d/entities.ts
  var active;
  var groups = /* @__PURE__ */ new WeakMap();
  var movementLog = Array(4096);
  function entitiesChanged(value) {
    if (value && typeof value === "object") {
      const group = groups.get(value);
      if (group) group.version++;
    }
    if (Array.isArray(value)) for (const index of active?.indices.get(value)?.values() ?? []) index.dirty = true;
  }

  // src/rune_fmt.ts
  var WORD_START_RE = /^[\p{L}\p{N}_$"'`]/u;
  var IDENT_CHAR_RE = /^[\p{L}\p{N}_$]$/u;
  var INDEX_PREV_END_RE = /[\p{L}\p{N}_\])]$/u;
  var TWO_CHAR_OPS = /* @__PURE__ */ new Set([
    "==",
    "!=",
    "<=",
    ">=",
    "&&",
    "||",
    "+=",
    "-=",
    "*=",
    "/=",
    "++",
    "--",
    "=>",
    "??",
    "?."
  ]);
  var ASSIGN_OPS = /* @__PURE__ */ new Set(["=", "+=", "-=", "*=", "/="]);
  var SPACED_OPS = /* @__PURE__ */ new Set([
    "=",
    "===",
    "!==",
    "==",
    "!=",
    "<=",
    ">=",
    "<",
    ">",
    "&&",
    "||",
    "?",
    "+",
    "-",
    "*",
    "/",
    "%"
  ]);
  var UNARY_PREV = /* @__PURE__ */ new Set(["", "(", "[", "{", ",", ":", "=", "?", "+", "-", "*", "/"]);
  function charLen(s) {
    let n = 0;
    for (const _ of s) n++;
    return n;
  }
  function splitRustLines(source) {
    if (source.length === 0) return [];
    const lines = source.split(/\r?\n/);
    if (source.endsWith("\n")) lines.pop();
    return lines;
  }
  function expressionTokens(source) {
    const tokens = [];
    let i = 0;
    const len = source.length;
    while (i < len) {
      const ch = source[i];
      if (/\s/.test(ch)) {
        i++;
        continue;
      }
      const start = i;
      let end = i + 1;
      if (ch === '"' || ch === "'" || ch === "`") {
        let escaped = false;
        i++;
        while (i < len) {
          const next = source[i];
          i++;
          end = i;
          if (escaped) {
            escaped = false;
          } else if (next === "\\") {
            escaped = true;
          } else if (next === ch) {
            break;
          }
        }
        tokens.push({ text: source.slice(start, end), start, end });
        continue;
      }
      if (ch >= "0" && ch <= "9" || ch === "." && i + 1 < len && source[i + 1] >= "0" && source[i + 1] <= "9") {
        if (ch === "0" && end < len && /[xXbBoO]/.test(source[end])) {
          end++;
          while (end < len && /[0-9a-fA-F_]/.test(source[end])) end++;
        } else {
          while (end < len && source[end] >= "0" && source[end] <= "9") end++;
          if (ch !== "." && end < len && source[end] === ".") {
            end++;
            while (end < len && source[end] >= "0" && source[end] <= "9") end++;
          }
          if (end < len && (source[end] === "e" || source[end] === "E")) {
            end++;
            if (end < len && (source[end] === "+" || source[end] === "-")) end++;
            while (end < len && source[end] >= "0" && source[end] <= "9") end++;
          }
        }
        i = end;
        tokens.push({ text: source.slice(start, end), start, end });
        continue;
      }
      if (IDENT_CHAR_RE.test(ch)) {
        while (end < len && IDENT_CHAR_RE.test(source[end])) end++;
        i = end;
        tokens.push({ text: source.slice(start, end), start, end });
        continue;
      }
      if (i + 1 < len && TWO_CHAR_OPS.has(source.slice(i, i + 2))) {
        end = i + 2;
        if (source[end] === "=" && /^[=!]=$/.test(source.slice(i, end))) end++;
      }
      i = end;
      tokens.push({ text: source.slice(start, end), start, end });
    }
    return tokens;
  }
  function expressionDepth(source) {
    let depth = 0;
    for (const tok of expressionTokens(source)) {
      if (tok.text === "{" || tok.text === "[" || tok.text === "(") depth++;
      else if (tok.text === "}" || tok.text === "]" || tok.text === ")") depth--;
    }
    return depth;
  }
  function topLevelTernaryTokens(tokens) {
    let depth = 0;
    let questions = 0;
    let colons = 0;
    for (const tok of tokens) {
      if (tok.text === "(" || tok.text === "[" || tok.text === "{") depth++;
      else if (tok.text === ")" || tok.text === "]" || tok.text === "}") depth--;
      else if (tok.text === "?" && depth === 0) questions++;
      else if (tok.text === ":" && depth === 0) colons++;
    }
    return [questions, colons];
  }
  function leadingWhitespaceCount(line) {
    let count = 0;
    for (const ch of line) {
      if (/\s/.test(ch)) count++;
      else break;
    }
    return count;
  }
  function collectLogicContinuation(line, lines, cursor) {
    const indent = leadingWhitespaceCount(line);
    const trimmed = line.trim();
    if (trimmed.startsWith("#")) return line;
    const isIf = trimmed.startsWith("if ");
    const initTokens = expressionTokens(trimmed);
    const isAssignment = initTokens.some((t) => ASSIGN_OPS.has(t.text));
    if (!isIf && !isAssignment) return line;
    let current = line;
    let continued = false;
    while (true) {
      const tokens = expressionTokens(current);
      const last = tokens.length > 0 ? tokens[tokens.length - 1].text : "";
      const [questions, colons] = topLevelTernaryTokens(tokens);
      const pendingTernary = questions > colons;
      const depth = expressionDepth(current);
      const headerComplete = isIf && last === ":" && depth === 0 && colons > questions;
      if (headerComplete) break;
      const required = ASSIGN_OPS.has(last) || last === "||" || last === "&&" || last === "?" || last === ":" && questions > 0 && colons <= questions || isIf && depth > 0 || continued && depth > 0;
      const next = cursor.idx < lines.length ? lines[cursor.idx] : void 0;
      const nextText = next !== void 0 ? next.trim() : "";
      const startsOperator = nextText.startsWith("||") || nextText.startsWith("&&") || nextText.startsWith("?") && !nextText.startsWith("??") || pendingTernary && nextText.startsWith(":");
      if (!required && !startsOperator) break;
      const valid = next !== void 0 && nextText.length > 0 && !nextText.startsWith("#") && leadingWhitespaceCount(next) > indent;
      if (!valid) break;
      current += " " + nextText;
      cursor.idx++;
      continued = true;
    }
    return current;
  }
  function assignmentIndex(line) {
    let quoted = false;
    let escaped = false;
    for (let i = 0; i < line.length; i++) {
      const ch = line[i];
      if (escaped) {
        escaped = false;
        continue;
      }
      if (quoted && ch === "\\") {
        escaped = true;
        continue;
      }
      if (ch === '"') quoted = !quoted;
      if (!quoted && ch === "=") return i;
    }
    return -1;
  }
  function compactExpression(source) {
    const tokens = expressionTokens(source);
    let result = "";
    let previousWord = false;
    let previous = "";
    for (const tok of tokens) {
      const text2 = tok.text;
      const word = WORD_START_RE.test(text2);
      if (word && previousWord && !result.endsWith(" ")) {
        result += " ";
      }
      const unary = (text2 === "+" || text2 === "-") && UNARY_PREV.has(previous);
      if (SPACED_OPS.has(text2) && !unary) {
        if (result.length > 0 && !result.endsWith(" ")) result += " ";
        result += text2 + " ";
      } else {
        result += text2;
        if (text2 === "," || text2 === ":") result += " ";
      }
      previousWord = word;
      previous = text2;
    }
    return result.trimEnd();
  }
  function formatControlExpression(line, width, newline) {
    const indent = leadingWhitespaceCount(line);
    const text2 = line.trim();
    if (text2.startsWith("#")) return null;
    const isIf = text2.startsWith("if ") && text2.endsWith(":");
    let compact = compactExpression(text2);
    if (isIf && !compact.startsWith("if ")) {
      compact = compact.slice(0, 2) + " " + compact.slice(2);
    }
    if (indent + charLen(compact) <= width) return null;
    const tokens = expressionTokens(compact);
    const assignIdx = tokens.findIndex((t) => ASSIGN_OPS.has(t.text));
    if (!isIf && assignIdx < 0) return null;
    let depth = 0;
    let pending = 0;
    const breaks = [];
    for (let i = 0; i < tokens.length; i++) {
      const tok = tokens[i];
      if (tok.text === "(" || tok.text === "[" || tok.text === "{") {
        depth++;
      } else if (tok.text === ")" || tok.text === "]" || tok.text === "}") {
        depth--;
      } else if (tok.text === "?" && depth === 0 && !isIf && assignIdx >= 0 && i > assignIdx) {
        pending++;
        breaks.push(tok);
      } else if (tok.text === ":" && depth === 0 && pending > 0) {
        pending--;
        breaks.push(tok);
      } else if ((tok.text === "||" || tok.text === "&&") && depth === 0 && isIf) {
        breaks.push(tok);
      }
    }
    if (breaks.length === 0) {
      if (assignIdx < 0 || isIf) return null;
      const op = tokens[assignIdx];
      const rhs = compact.slice(op.end).trim();
      if (!rhs || indent + 4 + charLen(rhs) > width) return null;
      return " ".repeat(indent) + compact.slice(0, op.end) + newline + " ".repeat(indent + 4) + rhs;
    }
    let result = " ".repeat(indent);
    let start = 0;
    for (const tok of breaks) {
      result += compact.slice(start, tok.start).trim();
      result += newline + " ".repeat(indent + 4);
      start = tok.start;
    }
    result += compact.slice(start).trim();
    return result;
  }
  function formatExpression(source, indent, prefix, width, newline) {
    const compact = compactExpression(source);
    if (prefix + charLen(compact) <= width) return compact;
    const tokens = expressionTokens(compact);
    const openIdx = tokens.findIndex((tok, i) => {
      if (tok.text === "{" || tok.text === "(") return true;
      if (tok.text === "[") {
        return i === 0 || !INDEX_PREV_END_RE.test(tokens[i - 1].text);
      }
      return false;
    });
    if (openIdx < 0) return compact;
    const start = tokens[openIdx].start;
    let depth = 0;
    const entries = [];
    let entryStart = start + 1;
    let closePos = -1;
    for (let i = openIdx; i < tokens.length; i++) {
      const tok = tokens[i];
      if (tok.text === "{" || tok.text === "[" || tok.text === "(") {
        depth++;
      } else if (tok.text === "}" || tok.text === "]" || tok.text === ")") {
        depth--;
        if (depth === 0) {
          entries.push(compact.slice(entryStart, tok.start).trim());
          closePos = tok.start;
          break;
        }
      } else if (tok.text === "," && depth === 1) {
        entries.push(compact.slice(entryStart, tok.start).trim());
        entryStart = tok.start + 1;
      }
    }
    if (closePos < 0 || entries.every((e) => e.length === 0)) return compact;
    if (entries.length === 1 && tokens[openIdx].text === "(" && !formatExpression(entries[0], indent + 4, indent + 4, width, newline).includes("\n")) {
      return compact;
    }
    let result = compact.slice(0, start + 1) + newline;
    for (let i = 0; i < entries.length; i++) {
      result += " ".repeat(indent + 4);
      result += formatExpression(entries[i], indent + 4, indent + 4, width, newline);
      if (i + 1 < entries.length) result += ",";
      result += newline;
    }
    result += " ".repeat(indent) + compact.slice(closePos);
    return result;
  }
  function parseJsonLiteral(source) {
    let pos = 0;
    const len = source.length;
    let sawEof = false;
    const skipWs = () => {
      while (pos < len && (source[pos] === " " || source[pos] === "	" || source[pos] === "\n" || source[pos] === "\r")) {
        pos++;
      }
    };
    const fail = (eof) => {
      if (eof) sawEof = true;
      return null;
    };
    const parseString = () => {
      if (pos >= len) return fail(true);
      if (source[pos] !== '"') return fail(false);
      const start = pos;
      pos++;
      while (pos < len) {
        const ch = source[pos];
        if (ch === "\\") {
          pos += 2;
          if (pos > len) return fail(true);
          continue;
        }
        if (ch === '"') {
          pos++;
          try {
            return JSON.parse(source.slice(start, pos));
          } catch {
            return fail(false);
          }
        }
        if (ch < " ") return fail(false);
        pos++;
      }
      return fail(true);
    };
    const parseValue = () => {
      skipWs();
      if (pos >= len) return fail(true);
      const ch = source[pos];
      if (ch === "{") {
        pos++;
        const fields = [];
        skipWs();
        if (pos >= len) return fail(true);
        if (source[pos] === "}") {
          pos++;
          return { kind: "object", fields };
        }
        while (true) {
          skipWs();
          if (pos >= len) return fail(true);
          const key = parseString();
          if (key === null) return null;
          skipWs();
          if (pos >= len) return fail(true);
          if (source[pos] !== ":") return fail(false);
          pos++;
          const val2 = parseValue();
          if (val2 === null) return null;
          fields.push([key, val2]);
          skipWs();
          if (pos >= len) return fail(true);
          if (source[pos] === ",") {
            pos++;
            continue;
          }
          if (source[pos] === "}") {
            pos++;
            return { kind: "object", fields };
          }
          return fail(false);
        }
      }
      if (ch === "[") {
        pos++;
        const items = [];
        skipWs();
        if (pos >= len) return fail(true);
        if (source[pos] === "]") {
          pos++;
          return { kind: "array", items };
        }
        while (true) {
          const val2 = parseValue();
          if (val2 === null) return null;
          items.push(val2);
          skipWs();
          if (pos >= len) return fail(true);
          if (source[pos] === ",") {
            pos++;
            continue;
          }
          if (source[pos] === "]") {
            pos++;
            return { kind: "array", items };
          }
          return fail(false);
        }
      }
      if (ch === '"') {
        const s = parseString();
        if (s === null) return null;
        return { kind: "scalar", value: s };
      }
      if (source.startsWith("true", pos)) {
        pos += 4;
        return { kind: "scalar", value: true };
      }
      if (source.startsWith("false", pos)) {
        pos += 5;
        return { kind: "scalar", value: false };
      }
      if (source.startsWith("null", pos)) {
        pos += 4;
        return { kind: "scalar", value: null };
      }
      if (ch === "-" || ch >= "0" && ch <= "9") {
        const match = /^-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][+-]?\d+)?/.exec(source.slice(pos));
        if (!match) return fail(false);
        pos += match[0].length;
        const num = Number(match[0]);
        if (!Number.isFinite(num)) return fail(false);
        return { kind: "scalar", value: num };
      }
      return fail(false);
    };
    const val = parseValue();
    if (val === null) return { ok: false, eof: sawEof };
    skipWs();
    if (pos !== len) return { ok: false, eof: false };
    return { ok: true, eof: false, value: val };
  }
  function isWrappableLiteral(lit) {
    if (lit.kind === "object") return true;
    if (lit.kind === "array") {
      return lit.items.some((item) => item.kind === "object" || item.kind === "array");
    }
    return false;
  }
  function compactLiteral(lit) {
    if (lit.kind === "object") {
      return "{" + lit.fields.map(([k, v]) => `${JSON.stringify(k)}:${compactLiteral(v)}`).join(",") + "}";
    }
    if (lit.kind === "array") {
      return "[" + lit.items.map(compactLiteral).join(",") + "]";
    }
    return JSON.stringify(lit.value);
  }
  function formatLiteral(lit, indent, prefixWidth, lineWidth, newline) {
    const compact = compactLiteral(lit);
    if (prefixWidth + charLen(compact) + 1 <= lineWidth) return compact;
    let open;
    let close;
    let entries;
    if (lit.kind === "object") {
      open = "{";
      close = "}";
      entries = lit.fields.map(([k, v]) => [`${JSON.stringify(k)}: `, v]);
    } else if (lit.kind === "array") {
      open = "[";
      close = "]";
      entries = lit.items.map((v) => ["", v]);
    } else {
      return compact;
    }
    if (entries.length === 0) return compact;
    let output = open + newline;
    for (let i = 0; i < entries.length; i++) {
      const [prefix, value] = entries[i];
      output += " ".repeat(indent + 4);
      output += prefix;
      output += formatLiteral(value, indent + 4, indent + 4 + charLen(prefix), lineWidth, newline);
      if (i + 1 < entries.length) output += ",";
      output += newline;
    }
    output += " ".repeat(indent) + close;
    return output;
  }
  function formatRuneSource(source, lineWidth = 100) {
    const width = Math.max(20, Math.round(Number.isFinite(lineWidth) ? lineWidth : 100));
    const nlIdx = source.indexOf("\n");
    const newline = nlIdx > 0 && source[nlIdx - 1] === "\r" ? "\r\n" : "\n";
    let output = "";
    let runBlock = false;
    const levels = [];
    let raw = false;
    let logic = false;
    const lines = splitRustLines(source);
    const cursor = { idx: 0 };
    while (cursor.idx < lines.length) {
      let line = lines[cursor.idx++];
      if (logic && line.length > 0 && /\s/.test(line[0]) && !raw) {
        line = collectLogicContinuation(line, lines, cursor);
      }
      const startsWs = line.length > 0 && /\s/.test(line[0]);
      const controlExpression = logic && startsWs ? formatControlExpression(line, width, newline) : null;
      if (line.startsWith("@")) {
        const firstPart = line.slice(1).split("/")[0];
        logic = firstPart !== void 0 && firstPart.trim() === "Logic";
        raw = false;
        runBlock = false;
        output += "@" + line.slice(1).split("/").map((p) => p.trim()).join("/");
      } else if (raw) {
        output += line;
        if (line.length === 0) raw = false;
      } else if (line.trim().length === 0) {
        output += line;
      } else if (!startsWs) {
        const trimmed = line.trimEnd();
        runBlock = trimmed === "run:" || trimmed === "setup:" || trimmed === "teardown:";
        levels.length = 0;
        raw = trimmed.endsWith(">");
        if (!trimmed.startsWith("#")) {
          const eqIdx = assignmentIndex(trimmed);
          if (eqIdx >= 0) {
            const lhs = trimmed.slice(0, eqIdx).trim();
            output += lhs + " = ";
            let value = trimmed.slice(eqIdx + 1).trim();
            if (value.startsWith("{") || value.startsWith("[")) {
              while (true) {
                const parsed = parseJsonLiteral(value);
                if (parsed.ok || !parsed.eof) break;
                if (cursor.idx >= lines.length || lines[cursor.idx].startsWith("@")) break;
                value += newline + lines[cursor.idx++].trimEnd();
              }
            }
            const prefixWidth = charLen(lhs) + 3;
            if (value.includes("\n") || prefixWidth + charLen(value) > width) {
              const parsed = parseJsonLiteral(value);
              if (parsed.ok && parsed.value && isWrappableLiteral(parsed.value)) {
                output += formatLiteral(parsed.value, 0, prefixWidth, width, newline);
              } else {
                output += value;
              }
            } else {
              output += value;
            }
          } else {
            output += trimmed;
          }
        } else {
          output += line;
        }
      } else if (controlExpression !== null) {
        output += controlExpression;
      } else if (logic && !line.trimStart().startsWith("#") && !line.trimStart().startsWith("call ") && !line.trimEnd().endsWith(":") && (line.includes("{") || (() => {
        const eq = assignmentIndex(line);
        return eq >= 0 && line.slice(eq + 1).trimStart().startsWith("[");
      })() || expressionDepth(line) > 0)) {
        const indent = line.length - line.trimStart().length;
        let expr = line.trim();
        while (expressionDepth(expr) > 0) {
          if (cursor.idx >= lines.length || lines[cursor.idx].startsWith("@")) break;
          expr += " " + lines[cursor.idx++].trim();
        }
        output += " ".repeat(indent);
        output += formatExpression(expr, indent, indent, width, newline);
      } else if (runBlock) {
        const indent = leadingWhitespaceCount(line);
        while (levels.length > 0 && levels[levels.length - 1] > indent) {
          levels.pop();
        }
        if (levels.length === 0 || levels[levels.length - 1] !== indent) {
          levels.push(indent);
        }
        output += "    ".repeat(levels.length) + line.trimStart();
      } else {
        output += line;
      }
      output += newline;
    }
    return output;
  }

  // src/rune_parse.ts
  function unquote(val) {
    const t = val.trim();
    if (t.length >= 2 && (t[0] === '"' && t[t.length - 1] === '"' || t[0] === "'" && t[t.length - 1] === "'")) {
      return t.slice(1, -1);
    }
    return t;
  }
  function parseScalarValue(raw) {
    const t = raw.trim();
    if (t === "") return "";
    if (t === "true") return true;
    if (t === "false") return false;
    if (t === "null") return null;
    if (/^-?(?:0|[1-9]\d*)(?:\.\d+)?$/.test(t)) return Number(t);
    if (t.startsWith("{") && t.endsWith("}") || t.startsWith("[") && t.endsWith("]")) {
      try {
        return JSON.parse(t);
      } catch {
        return t;
      }
    }
    return unquote(t);
  }
  function findUnquotedEq(line) {
    let quote = null;
    let escaped = false;
    for (let i = 0; i < line.length; i++) {
      const ch = line[i];
      if (escaped) {
        escaped = false;
        continue;
      }
      if (quote && ch === "\\") {
        escaped = true;
        continue;
      }
      if (ch === '"' || ch === "'") {
        quote = quote === ch ? null : quote ?? ch;
        continue;
      }
      if (!quote && ch === "=") {
        const prev = i > 0 ? line[i - 1] : "";
        const next = i + 1 < line.length ? line[i + 1] : "";
        if (prev !== "=" && prev !== "!" && prev !== "<" && prev !== ">" && next !== "=") {
          return i;
        }
      }
    }
    return -1;
  }
  function leadingIndent(line) {
    let n = 0;
    for (const ch of line) {
      if (ch === " " || ch === "	") n++;
      else break;
    }
    return n;
  }
  function resolveSeriesList(series, path) {
    if (path.length === 0) return null;
    let list = series[path[0]];
    if (!list) return null;
    for (let i = 1; i < path.length; i++) {
      const key = path[i];
      let found;
      for (let j = list.length - 1; j >= 0; j--) {
        const item = list[j];
        if (item && typeof item === "object" && !Array.isArray(item) && Object.prototype.hasOwnProperty.call(item, key)) {
          const sub = item[key];
          if (Array.isArray(sub)) {
            found = sub;
            break;
          }
        }
      }
      if (!found) return null;
      list = found;
    }
    return list;
  }
  function parseRuneSource(source) {
    const sections = [];
    const rawLines = String(source ?? "").replace(/\r\n/g, "\n").split("\n");
    let current = null;
    let seriesStack = [];
    let multilineKey = null;
    let multilineBuf = [];
    for (let i = 0; i < rawLines.length; i++) {
      const raw = rawLines[i];
      const trimmed = raw.trim();
      if (multilineKey !== null) {
        if (trimmed === "") {
          if (current) current.kv[multilineKey] = multilineBuf.join("\n");
          multilineKey = null;
          multilineBuf = [];
        } else {
          multilineBuf.push(raw.trimStart());
        }
        continue;
      }
      if (trimmed === "" || trimmed.startsWith("#")) {
        continue;
      }
      if (trimmed.startsWith("@")) {
        const path = trimmed.slice(1).split("/").map((s) => s.trim()).filter(Boolean);
        current = {
          kind: path[0] || "",
          name: path.length > 1 ? path.slice(1).join("/") : "",
          path,
          kv: {},
          series: {}
        };
        sections.push(current);
        seriesStack = [];
        continue;
      }
      if (!current) continue;
      const indent = leadingIndent(raw);
      const isIndented = indent > 0;
      const isInSeries = seriesStack.some((s) => indent > s.indent);
      if (!isInSeries && trimmed.endsWith(">") && !trimmed.includes("=") && !trimmed.startsWith("if ")) {
        multilineKey = trimmed.slice(0, -1).trim();
        multilineBuf = [];
        seriesStack = [];
        continue;
      }
      if (trimmed.endsWith(":")) {
        const key = trimmed.slice(0, -1).trim();
        while (seriesStack.length > 0 && indent <= seriesStack[seriesStack.length - 1].indent) {
          seriesStack.pop();
        }
        if (seriesStack.length === 0) {
          if (!current.series[key]) current.series[key] = [];
          seriesStack.push({ indent, path: [key] });
        } else {
          const parentPath = seriesStack[seriesStack.length - 1].path;
          const parentList = resolveSeriesList(current.series, parentPath);
          if (parentList) {
            const nested = { [key]: [] };
            parentList.push(nested);
            seriesStack.push({ indent, path: [...parentPath, key] });
          } else {
            if (!current.series[key]) current.series[key] = [];
            seriesStack.push({ indent, path: [key] });
          }
        }
        continue;
      }
      if (isIndented && seriesStack.length > 0) {
        while (seriesStack.length > 0 && indent <= seriesStack[seriesStack.length - 1].indent) {
          seriesStack.pop();
        }
        if (seriesStack.length > 0) {
          const list = resolveSeriesList(current.series, seriesStack[seriesStack.length - 1].path);
          if (list) {
            let itemText = trimmed;
            while (expressionDepth(itemText) > 0 && i + 1 < rawLines.length && !rawLines[i + 1].trim().startsWith("@")) {
              i++;
              itemText += "\n" + rawLines[i].trimEnd();
            }
            if (itemText.startsWith("- ") && !itemText.startsWith("--")) {
              itemText = itemText.slice(2).trim();
            }
            if (itemText.startsWith("{") && itemText.endsWith("}")) {
              try {
                list.push(JSON.parse(itemText));
                continue;
              } catch {
              }
            }
            list.push(itemText);
            continue;
          }
        }
      } else {
        seriesStack = [];
      }
      const eqIdx = findUnquotedEq(trimmed);
      if (eqIdx > 0) {
        const key = trimmed.slice(0, eqIdx).trim();
        let val = trimmed.slice(eqIdx + 1).trim();
        if ((val.startsWith("{") || val.startsWith("[")) && expressionDepth(val) > 0) {
          while (expressionDepth(val) > 0 && i + 1 < rawLines.length && !rawLines[i + 1].trim().startsWith("@")) {
            i++;
            val += "\n" + rawLines[i].trimEnd();
          }
        }
        current.kv[key] = parseScalarValue(val);
      }
    }
    if (multilineKey !== null && current) {
      current.kv[multilineKey] = multilineBuf.join("\n");
    }
    return { sections };
  }

  // src/context.ts
  var _ctx = null;
  function currentContext() {
    return _ctx;
  }

  // src/guppie_collection.ts
  var GuppieCollectionError = class extends Error {
  };
  function guppieRawObject(value) {
    const record = value;
    const raw = record.__isProxy ? record.__raw : void 0;
    return raw !== null && typeof raw === "object" ? raw : value;
  }
  function checkGuppieModelReference(target, key) {
    if (typeof key !== "string" || target === null || typeof target !== "object" || !currentContext()?.guppieModelReferences?.get(guppieRawObject(target))?.has(key)) return;
    const record = target;
    if (record[key] == null) {
      throw new GuppieCollectionError(`missing nested model reference ${key}`);
    }
  }

  // src/core_expression.ts
  var precedence = {
    "??": 1,
    or: 2,
    "||": 2,
    and: 3,
    "&&": 3,
    "==": 4,
    "!=": 4,
    "===": 4,
    "!==": 4,
    contains: 4,
    "<": 5,
    ">": 5,
    "<=": 5,
    ">=": 5,
    "+": 6,
    "-": 6,
    "*": 7,
    "/": 7,
    "%": 7
  };
  var coreFunctions = {
    abs: Math.abs,
    floor: Math.floor,
    ceil: Math.ceil,
    round: Math.round,
    min: Math.min,
    max: Math.max,
    sqrt: Math.sqrt,
    pow: Math.pow,
    ln: Math.log,
    sin: (x) => Math.sin(x * Math.PI / 180),
    cos: (x) => Math.cos(x * Math.PI / 180),
    atan2: (y, x) => Math.atan2(y, x) * 180 / Math.PI,
    clamp: (x, lo, hi) => Math.max(lo, Math.min(hi, x)),
    range: (start, end, step = 1) => {
      if (end === void 0) {
        end = start;
        start = 0;
      }
      if (!Number.isFinite(start) || !Number.isFinite(end) || !Number.isFinite(step) || step === 0)
        throw new Error("range requires finite bounds and a nonzero step");
      const n = Math.max(0, Math.ceil((end - start) / step));
      if (n > 1e6) throw new Error("range exceeds 1000000 items");
      return Array.from({ length: n }, (_, i) => start + i * step);
    },
    len: (x) => x.length,
    keys: Object.keys,
    values: Object.values,
    repeat: (value, n) => {
      if (!Number.isInteger(n) || n < 0 || n > 1e6) throw new Error("invalid repeat count");
      return Array.from({ length: n }, () => value);
    },
    hex: (n, width = 0) => Math.trunc(n).toString(16).padStart(width, "0"),
    now: () => Date.now(),
    to_number: (v, fallback = 0) => {
      const n = Number(v);
      return Number.isFinite(n) ? n : fallback;
    },
    round_to: (v, digits = 0) => {
      const f = 10 ** Number(digits || 0);
      const r = Math.round(Number(v) * f) / f;
      return Object.is(r, -0) ? 0 : r;
    },
    deep_clone: (v) => cloneData(v),
    entries: (obj) => obj && typeof obj === "object" && !Array.isArray(obj) ? Object.entries(obj).map(([key, value]) => ({ key, value })) : [],
    insert_at: (arr, idx, val) => {
      if (!Array.isArray(arr)) return [];
      const copy = arr.slice();
      const pos = Math.max(0, Math.min(copy.length, Math.trunc(Number(idx) || 0)));
      copy.splice(pos, 0, val);
      return copy;
    },
    remove_at: (arr, idx) => {
      if (!Array.isArray(arr)) return [];
      const copy = arr.slice();
      const pos = Math.trunc(Number(idx));
      if (pos >= 0 && pos < copy.length) copy.splice(pos, 1);
      return copy;
    },
    replace_all: (s, from, to) => String(s ?? "").split(String(from)).join(String(to)),
    regex_replace: (s, pattern, replacement) => String(s ?? "").replace(new RegExp(String(pattern), "g"), String(replacement)),
    regex_match: (s, pattern) => {
      const match = String(s ?? "").match(new RegExp(String(pattern)));
      return match ? Array.from(match) : null;
    },
    "json.stringify": JSON.stringify,
    "json.parse": JSON.parse,
    "json.try_parse": (s) => {
      try {
        return JSON.parse(String(s));
      } catch {
        return null;
      }
    },
    "rune.format": (s, width) => formatRuneSource(String(s ?? ""), width === void 0 ? 100 : Number(width)),
    "rune.parse": (s) => parseRuneSource(String(s ?? ""))
  };
  var forbidden = /* @__PURE__ */ new Set(["__proto__", "constructor", "prototype"]);
  function safeKey(key) {
    key = String(key);
    if (forbidden.has(key)) throw new Error(`Invalid member: ${key}`);
    return key;
  }
  function tokenize(source) {
    const out = [];
    let i = 0;
    while (i < source.length) {
      if (/\s/.test(source[i])) {
        i++;
        continue;
      }
      const tail = source.slice(i);
      const number = tail.match(/^(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?/);
      if (number) {
        out.push({ kind: "number", value: number[0] });
        i += number[0].length;
        continue;
      }
      if (source[i] === '"' || source[i] === "'") {
        const quote = source[i++];
        let value = "";
        let closed = false;
        while (i < source.length) {
          const c = source[i++];
          if (c === quote) {
            closed = true;
            break;
          }
          if (c === "\\") {
            const e = source[i++];
            const escapes = { n: "\n", r: "\r", t: "	", b: "\b", f: "\f", "/": "/", "\\": "\\", '"': '"', "'": "'" };
            if (e === "u") {
              const hex = source.slice(i, i + 4);
              if (!/^[\da-fA-F]{4}$/.test(hex)) throw new Error("Invalid Unicode escape");
              value += String.fromCharCode(parseInt(hex, 16));
              i += 4;
              continue;
            }
            if (!(e in escapes)) throw new Error("Invalid string escape");
            value += escapes[e];
          } else value += c;
        }
        if (!closed) throw new Error("Unclosed string");
        out.push({ kind: "string", value });
        continue;
      }
      const id = tail.match(/^[A-Za-z_$][\w$]*/);
      if (id) {
        out.push({ kind: "id", value: id[0] });
        i += id[0].length;
        continue;
      }
      const op = tail.match(/^(?:\.\.\.|\?\?|&&|\|\||===|!==|==|!=|<=|>=|=>|[+*/%<>()\[\]{},.:?!-])/);
      if (!op) throw new Error(`Unexpected token: ${tail.slice(0, 20)}`);
      out.push({ kind: "op", value: op[0] });
      i += op[0].length;
    }
    out.push({ kind: "eof", value: "" });
    return out;
  }
  function parseCoreExpression(source) {
    const tokens = tokenize(source);
    let pos = 0, depth = 0;
    const peek = () => tokens[pos].value;
    const take = () => tokens[pos++];
    const expect = (s) => {
      if (take().value !== s) throw new Error(`Expected ${s}`);
    };
    function expression(min = 0) {
      if (++depth > 128) throw new Error("Expression nesting exceeds 128");
      const t = take();
      let left;
      if (t.kind === "number") left = { kind: "literal", value: Number(t.value) };
      else if (t.kind === "string") left = { kind: "literal", value: t.value };
      else if (["true", "false", "null"].includes(t.value)) left = { kind: "literal", value: JSON.parse(t.value) };
      else if (["-", "+", "!", "not"].includes(t.value)) left = { kind: "unary", value: t.value, items: [expression(8)] };
      else if (t.value === "(") {
        left = expression();
        expect(")");
      } else if (t.value === "grid" && !["", ".", "["].includes(peek())) {
        const cols = expression(8);
        expect("x");
        const rows = expression(8);
        if (!["at", "from"].includes(take().value)) throw new Error("Expected at or from");
        expect("(");
        const x = expression();
        expect(",");
        const y = expression();
        expect(")");
        expect("step");
        expect("(");
        const dx = expression();
        expect(",");
        const dy = expression();
        expect(")");
        let overrides = { kind: "object", items: [] };
        if (peek() === "with") {
          take();
          overrides = expression(8);
        }
        left = { kind: "grid", items: [cols, rows, x, y, dx, dy, overrides] };
      } else if (t.value === "[") {
        const items = [];
        while (peek() !== "]") {
          if (peek() === "...") {
            take();
            items.push({ kind: "spread", items: [expression()] });
          } else items.push(expression());
          if (peek() !== ",") break;
          take();
        }
        expect("]");
        left = { kind: "array", items };
      } else if (t.value === "{") {
        const items = [];
        while (peek() !== "}") {
          if (peek() === "...") {
            take();
            items.push(["...", expression()]);
            if (peek() !== ",") break;
            take();
            continue;
          }
          const key = take();
          if (!["id", "string"].includes(key.kind)) throw new Error("Invalid object key");
          let value;
          if (peek() === ":") {
            take();
            value = expression();
          } else if (key.kind === "id" && [",", "}"].includes(peek())) value = { kind: "id", value: key.value };
          else throw new Error("Expected : after object key");
          items.push([safeKey(key.value), value]);
          if (peek() !== ",") break;
          take();
        }
        expect("}");
        left = { kind: "object", items };
      } else if (t.kind === "id") {
        if (peek() === "=>") {
          take();
          left = { kind: "lambda", value: t.value, items: [expression()] };
        } else left = { kind: "id", value: t.value };
      } else throw new Error(`Expected expression, got ${t.value || "end of input"}`);
      while (true) {
        if (peek() === ".") {
          take();
          const key = take();
          if (key.kind !== "id") throw new Error("Expected member name");
          left = { kind: "member", items: [left, { kind: "literal", value: safeKey(key.value) }] };
          continue;
        }
        if (peek() === "[") {
          take();
          if (peek() === "]") {
            take();
            const key = take();
            if (key.kind !== "id") throw new Error("Expected lookup property after []");
            left = { kind: "lookup", value: safeKey(key.value), items: [left] };
          } else {
            const key = expression();
            expect("]");
            left = { kind: "member", items: [left, key], computed: true };
          }
          continue;
        }
        if (peek() === "(") {
          take();
          const args = [];
          while (peek() !== ")") {
            args.push(expression());
            if (peek() !== ",") break;
            take();
          }
          expect(")");
          left = { kind: "call", items: [left, ...args] };
          continue;
        }
        if (min <= 0 && ["with", "all"].includes(peek())) {
          take();
          left = { kind: "overlay", items: [left, expression(8)] };
          continue;
        }
        if (peek() === "*" && min <= 7 && left.kind === "object") {
          take();
          const count = expression(8);
          const props = [];
          let step = { kind: "literal", value: 0 };
          if (peek() === "inc") {
            take();
            const parens = peek() === "(";
            if (parens) take();
            do {
              const key = take();
              if (!["id", "string"].includes(key.kind)) throw new Error("Expected increment property");
              props.push(safeKey(key.value));
              if (peek() !== ",") break;
              take();
            } while (true);
            if (parens) expect(")");
            expect("by");
            step = expression(8);
          }
          let overrides = { kind: "object", items: [] };
          if (peek() === "with") {
            take();
            overrides = expression(8);
          }
          left = { kind: "generate", props, items: [left, count, step, overrides] };
          continue;
        }
        const op = peek(), rank = precedence[op];
        if (rank === void 0 || rank < min) break;
        take();
        left = { kind: "binary", value: op, items: [left, expression(rank + 1)] };
      }
      if (min === 0 && peek() === "?") {
        take();
        const yes = expression();
        expect(":");
        left = { kind: "ternary", items: [left, yes, expression()] };
      }
      depth--;
      return left;
    }
    const ast = expression();
    if (tokens[pos].kind !== "eof") throw new Error(`Unexpected token: ${peek()}`);
    return ast;
  }
  function callName(e) {
    if (e.kind === "id") return e.value;
    if (e.kind === "member" && e.items[1].kind === "literal") {
      const parent = callName(e.items[0]);
      if (parent) return parent + "." + e.items[1].value;
    }
    return void 0;
  }
  function evaluateCoreExpression(e, scope, functions = coreFunctions, checkLiteralIndex, receiver = false) {
    const ev = (n) => evaluateCoreExpression(n, scope, functions, checkLiteralIndex);
    switch (e.kind) {
      case "literal":
        return e.value;
      case "id":
        return scope[e.value];
      case "array":
        return e.items.flatMap((item) => {
          if (item.kind === "spread") {
            const value2 = ev(item.items[0]);
            return Array.isArray(value2) ? value2 : [];
          }
          const value = ev(item);
          return expandsCollection(item) && Array.isArray(value) ? value : [value];
        });
      case "object": {
        const obj = {};
        for (const [k, v] of e.items) {
          if (k === "...") {
            const src = ev(v);
            if (src && typeof src === "object" && !Array.isArray(src)) {
              for (const [sk, sv] of Object.entries(src)) obj[safeKey(sk)] = sv;
            }
          } else {
            obj[k] = ev(v);
          }
        }
        return obj;
      }
      case "member": {
        const target = evaluateCoreExpression(e.items[0], scope, functions, checkLiteralIndex, true);
        if (target == null) return void 0;
        const key = ev(e.items[1]);
        if (e.computed && Array.isArray(target)) checkLiteralIndex?.(key, target, e.items[0].kind === "array");
        if (receiver) checkGuppieModelReference(target, key);
        return target[safeKey(key)];
      }
      case "lookup": {
        const source = ev(e.items[0]);
        if (scope[e.value] === void 0) return void 0;
        return Array.isArray(source) ? source.find((item) => String(item?.[e.value]) === String(scope[e.value])) : void 0;
      }
      case "overlay": {
        const [source, overrides] = e.items;
        const value = source.kind === "id" && !Object.prototype.hasOwnProperty.call(scope, source.value) ? scope[`${source.value}_batch`] : ev(source);
        return overlay(value, ev(overrides));
      }
      case "generate": {
        const count = collectionCount(ev(e.items[1]));
        const step = finiteNumber(ev(e.items[2]));
        return Array.from({ length: count }, (_, i) => {
          const local = { ...scope, i };
          const item = cloneData(evaluateCoreExpression(e.items[0], local, functions, checkLiteralIndex));
          for (const prop of e.props) if (typeof item[prop] === "number") item[prop] += i * step;
          return overlay(item, evaluateCoreExpression(e.items[3], local, functions, checkLiteralIndex));
        });
      }
      case "grid": {
        const [cols, rows] = e.items.slice(0, 2).map((item) => collectionCount(ev(item)));
        const count = collectionCount(cols * rows);
        const [x, y, dx, dy] = e.items.slice(2, 6).map((item) => finiteNumber(ev(item)));
        return Array.from({ length: count }, (_, i) => {
          const col = i % cols, row = Math.floor(i / cols);
          const item = { x: x + col * dx, y: y + row * dy, start_x: x + col * dx, start_y: y + row * dy, col, row };
          return overlay(item, evaluateCoreExpression(e.items[6], { ...scope, i, col, row, c: col, r: row }, functions, checkLiteralIndex));
        });
      }
      case "unary": {
        const v = ev(e.items[0]);
        return e.value === "-" ? -v : e.value === "+" ? +v : !v;
      }
      case "ternary":
        return ev(e.items[0]) ? ev(e.items[1]) : ev(e.items[2]);
      case "lambda":
        return (value) => evaluateCoreExpression(e.items[0], { ...scope, [e.value]: value }, functions, checkLiteralIndex);
      case "call": {
        const a = e.items[0];
        const name = callName(a);
        const args = e.items.slice(1).map(ev);
        if (name && Object.prototype.hasOwnProperty.call(functions, name)) return functions[name](...args);
        if (a.kind === "member") {
          const receiver2 = ev(a.items[0]), key = safeKey(ev(a.items[1]));
          const arrays = ["push", "pop", "join", "slice", "concat", "map", "filter", "find", "findIndex", "some", "every", "includes", "indexOf"];
          const strings = ["join", "slice", "includes", "indexOf", "split", "trim", "startsWith", "endsWith", "replace", "toLowerCase", "toUpperCase", "padStart"];
          if (Array.isArray(receiver2) && arrays.includes(key) || typeof receiver2 === "string" && strings.includes(key)) {
            const result = receiver2[key](...args);
            if (key === "push" || key === "pop") entitiesChanged(receiver2);
            return result;
          }
        }
        throw new Error(`Unknown function: ${name || "expression"}`);
      }
      case "binary": {
        const [a, b] = e.items;
        const x = ev(a);
        if (e.value === "??") return x === null || x === void 0 || x === "" ? ev(b) : x;
        if (["and", "&&"].includes(e.value)) return Boolean(x) && Boolean(ev(b));
        if (["or", "||"].includes(e.value)) return Boolean(x) || Boolean(ev(b));
        const y = ev(b);
        switch (e.value) {
          case "+":
            return x + y;
          case "-":
            return x - y;
          case "*":
            return x * y;
          case "/":
            return x / y;
          case "%":
            return x % y;
          case "==":
            return x == null && y == null || String(x) === String(y);
          case "!=":
            return !(x == null && y == null) && String(x) !== String(y);
          case "===":
            return strictEqual(x, y);
          case "!==":
            return !strictEqual(x, y);
          case "<":
            return x < y;
          case ">":
            return x > y;
          case "<=":
            return x <= y;
          case ">=":
            return x >= y;
          case "contains":
            return String(x).toLowerCase().includes(String(y).toLowerCase());
        }
      }
    }
    throw new Error("Unknown expression");
  }
  function expandsCollection(e) {
    return e.kind === "generate" || e.kind === "grid" || e.kind === "overlay";
  }
  function collectionCount(value) {
    if (!Number.isInteger(value) || value < 0 || value > 1e6) throw new Error("Invalid generator count (0..1000000)");
    return value;
  }
  function finiteNumber(value) {
    if (typeof value !== "number" || !Number.isFinite(value)) throw new Error("Generator coordinates and steps must be finite numbers");
    return value;
  }
  function cloneData(value) {
    if (Array.isArray(value)) return value.map(cloneData);
    if (value && typeof value === "object") return Object.fromEntries(Object.entries(value).map(([k, v]) => [safeKey(k), cloneData(v)]));
    return value;
  }
  function overlay(source, overrides) {
    if (!overrides || typeof overrides !== "object" || Array.isArray(overrides)) throw new Error("with/all requires an object");
    const copy = (item) => item && typeof item === "object" && !Array.isArray(item) ? { ...cloneData(item), ...cloneData(overrides) } : item;
    if (Array.isArray(source)) return source.map(copy);
    if (!source || typeof source !== "object") throw new Error("with/all requires an object or array");
    return copy(source);
  }
  function assignCoreTarget(target, value, scope, functions = coreFunctions) {
    if (target.kind === "id") {
      scope[safeKey(target.value)] = value;
      return;
    }
    if (target.kind === "lookup") {
      const source = evaluateCoreExpression(target.items[0], scope, functions);
      if (!Array.isArray(source)) throw new Error("Lookup requires an array");
      if (scope[target.value] === void 0) return;
      const index = source.findIndex((item) => String(item?.[target.value]) === String(scope[target.value]));
      if (index >= 0) {
        source[index] = value;
        entitiesChanged(source);
      }
      return;
    }
    if (target.kind !== "member") throw new Error("Invalid assignment target");
    const parent = evaluateCoreExpression(target.items[0], scope, functions);
    if (parent == null && containsLookup(target)) return;
    if (parent == null) throw new Error("Missing assignment receiver");
    parent[safeKey(evaluateCoreExpression(target.items[1], scope, functions))] = value;
  }
  function containsLookup(e) {
    return e.kind === "lookup" || e.kind === "member" && containsLookup(e.items[0]);
  }

  // src/vect.ts
  var text = (v) => v === null || v === void 0 ? "" : typeof v === "object" ? JSON.stringify(v) : String(v);
  function run(program, host, scriptDir = ".") {
    const globals = { script_dir: scriptDir };
    const actions = /* @__PURE__ */ Object.create(null);
    const cache = /* @__PURE__ */ new Map();
    const statements = /* @__PURE__ */ new Map();
    let depth = 0, budget = 1e8;
    const functions = { ...coreFunctions };
    const ast = (s) => {
      let ast2 = cache.get(s);
      if (!ast2) {
        ast2 = parseCoreExpression(s);
        cache.set(s, ast2);
      }
      return ast2;
    };
    const expr = (s, scope) => evaluateCoreExpression(ast(s), scope, functions);
    const interpolate = (s, scope) => s.replace(/\{([^{}]+)\}/g, (match, key) => {
      try {
        const value = expr(key, scope);
        return value === void 0 ? match : text(value);
      } catch {
        return match;
      }
    });
    const assign = (target, value, scope) => {
      assignCoreTarget(ast(target), value, scope, functions);
    };
    function block(stmts, scope) {
      for (const stmt of stmts) {
        if (--budget <= 0) throw new Error("Vect execution budget exceeded");
        const [kind, s] = Object.entries(stmt)[0];
        try {
          switch (kind) {
            case "Action":
              actions[s.name] = s;
              break;
            case "Print":
              host.print(interpolate(s.text, scope));
              break;
            case "ReadInput":
              assign(s.var_name, host.read(), scope);
              break;
            case "Set": {
              const value = interpolate(s.value, scope);
              let decoded = value;
              if (/^-?\d+(\.\d+)?$/.test(value)) decoded = Number(value);
              else if (["true", "false"].includes(value)) decoded = value === "true";
              assign(s.var_name, decoded, scope);
              break;
            }
            case "Expression": {
              let compiled = statements.get(s.source);
              if (!compiled) {
                const source = s.source.replace(/^(?:local|let)\s+/, "");
                const m = source.match(/^([\w$]+(?:\.[\w$]+|\[\][\w$]+|\[[^\n]+\])*)\s*([+*/%-]?=)(?!=)\s*([\s\S]+)$/);
                compiled = m ? { target: m[1], value: ast(m[2] === "=" ? m[3] : `${m[1]} ${m[2][0]} (${m[3]})`) } : { value: ast(s.source) };
                statements.set(s.source, compiled);
              }
              const value = evaluateCoreExpression(compiled.value, scope, functions);
              if (compiled.target) assign(compiled.target, value, scope);
              break;
            }
            case "IfChain": {
              const branch = s.branches.find((b) => expr(b.condition, scope));
              const flow2 = block(branch ? branch.body : s.else_body, scope);
              if (flow2) return flow2;
              break;
            }
            case "Match": {
              const target = expr(s.expression, scope);
              for (const c of s.cases || []) {
                const pat = String(c.pattern || "").trim();
                let matched = pat === "else" || pat === "_" || pat === "default" || pat === "*";
                if (!matched) {
                  for (const part of pat.split(",")) {
                    const tp = part.trim();
                    let cv;
                    try {
                      cv = expr(tp, scope);
                    } catch {
                      cv = tp;
                    }
                    if (cv === target || String(cv) === String(target) || tp === target) {
                      matched = true;
                      break;
                    }
                  }
                }
                if (matched) {
                  const flow2 = block(c.body || [], scope);
                  if (flow2) return flow2;
                  break;
                }
              }
              break;
            }
            case "For": {
              const collection = expr(s.collection, scope);
              if (!Array.isArray(collection) && typeof collection !== "string") throw new Error("for requires a collection");
              for (let i = 0; i < collection.length; i++) {
                scope[s.item_name] = collection[i];
                if (s.index_name) scope[s.index_name] = i;
                if (--budget <= 0) throw new Error("Vect execution budget exceeded");
                const flow2 = block(s.body, scope);
                if (flow2?.type === "break") break;
                if (flow2 && flow2.type !== "continue") return flow2;
              }
              break;
            }
            case "While": {
              while (expr(s.condition, scope)) {
                if (--budget <= 0) throw new Error("Vect execution budget exceeded");
                const flow2 = block(s.body, scope);
                if (flow2?.type === "break") break;
                if (flow2 && flow2.type !== "continue") return flow2;
              }
              break;
            }
            case "Return":
              return { type: "return", value: s.value ? expr(s.value, scope) : void 0 };
            case "Break":
              return { type: "break" };
            case "Continue":
              return { type: "continue" };
            case "Stop":
              if (s.message) host.print(interpolate(s.message, scope));
              return { type: "stop" };
            case "Builtin": {
              const args = s.args.map((arg) => Object.prototype.hasOwnProperty.call(scope, arg) ? scope[arg] : interpolate(arg, scope));
              let result;
              if (s.name === "log") {
                result = args.join(" ");
                host.print(result);
              } else if (s.name === "parse-json") result = JSON.parse(scope[s.args[0] || "body"]);
              else if (s.name === "is-set") result = Object.prototype.hasOwnProperty.call(scope, s.args[0]);
              else if (s.name === "delete") {
                delete scope[s.args[0]];
                break;
              } else if (s.name === "to-number") result = Number(args[0]);
              else if (s.name === "to-string") result = text(args[0]);
              else if (s.name === "to-bool") result = args[0] === true || args[0] === 1 || args[0] === "1" || String(args[0]).toLowerCase() === "true";
              else throw new Error(`Unsupported Vect builtin: ${s.name}`);
              if (s.assign_to) scope[s.assign_to] = result;
              else if (s.name === "parse-json") scope[s.args[0] || "body"] = result;
              else scope.___result___ = result;
              break;
            }
            default:
              throw new Error(`Unsupported Vect statement: ${kind}`);
          }
        } catch (e) {
          throw new Error(`Vect line ${s.line_no}: ${e.message}`);
        }
      }
    }
    for (const stmt of program.statements) if (stmt.Action) actions[stmt.Action.name] = stmt.Action;
    for (const name of Object.keys(actions)) functions[name] = (...args) => {
      if (++depth > 128) {
        depth--;
        throw new Error("Vect action recursion exceeds 128 calls");
      }
      const action = actions[name], locals = Object.create(globals);
      action.params.forEach((key, i) => {
        locals[key] = args[i];
      });
      try {
        const flow2 = block(action.body, locals);
        if (flow2 && flow2.type !== "return") throw new Error(`${flow2.type} cannot escape an action`);
        return flow2?.value;
      } finally {
        depth--;
      }
    };
    functions.fail = (message) => {
      throw new Error(text(message));
    };
    for (const op of ["file.read", "file.list", "file.mkdir", "file.publish", "yaml.parse", "markdown.render", "date.parse", "rune.css"]) {
      functions[op] = (...args) => {
        if (!host.native) throw new Error(op + " requires the native Vect host");
        return JSON.parse(host.native(op, JSON.stringify(args)));
      };
    }
    functions["file.write"] = (path, contents) => host.write(String(path), text(contents));
    functions["db.request"] = (config, source, packet) => {
      if (!host.request) throw new Error("This Vect host does not provide storage access");
      return JSON.parse(host.request(String(config), String(source), JSON.stringify(packet)));
    };
    const flow = block(program.statements, globals);
    if (flow && flow.type !== "stop") throw new Error(`${flow.type} outside action or loop`);
  }
  return __toCommonJS(vect_exports);
})();

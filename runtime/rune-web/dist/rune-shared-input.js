"use strict";
var __RuneSharedInput = (() => {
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

  // src/input/shared.ts
  var shared_exports = {};
  __export(shared_exports, {
    mountSharedInput: () => mountSharedInput
  });

  // src/input/controller.ts
  var InputController = class {
    constructor(profile) {
      this.profile = profile;
      this.sources = /* @__PURE__ */ new Map();
    }
    event(event) {
      const source = event.source || `${event.device}:${event.code}`;
      const previous = this.sources.get(source);
      if (event.cancel) {
        this.sources.delete(source);
        return;
      }
      let binding;
      if (event.device === "virtual") binding = event.input ? { input: event.input, mode: event.mode } : void 0;
      else if (event.device === "keyboard") binding = this.profile.keys[event.code];
      else binding = this.profile[event.device][event.code];
      const command = (event.device === "keyboard" ? this.profile.commands[event.code] : void 0) || (binding && typeof binding !== "string" ? binding.command : void 0);
      if (command) {
        const def2 = binding && typeof binding !== "string" ? binding : void 0;
        const pressed = typeof event.value === "boolean" ? event.value : Number(event.value) * (def2?.invert ? -1 : 1) > (def2?.threshold ?? 0.5);
        this.sources.set(source, { input: "", mode: "button", value: pressed, pending: false });
        if (pressed && !previous?.value) return command;
        return;
      }
      if (!binding) {
        this.sources.delete(source);
        return;
      }
      const def = typeof binding === "string" ? { input: binding } : binding;
      if (!def.input) return;
      const isMouseDelta = event.device === "mouse" && /^(Move|Wheel)[XY]$/.test(event.code);
      const digitalAxis = event.device === "gamepad" && /[+-]$/.test(event.code);
      const mode = def.mode || (isMouseDelta ? "delta" : typeof event.value === "boolean" || /^Button/.test(event.code) || digitalAxis ? "button" : "value");
      let value = Number(event.value);
      if (def.invert) value = -value;
      if (event.device === "gamepad" && !/^Button/.test(event.code)) {
        const deadzone = def.deadzone ?? 0.18;
        value = Math.abs(value) <= deadzone ? 0 : Math.sign(value) * (Math.abs(value) - deadzone) / (1 - deadzone);
      }
      value *= def.scale ?? 1;
      if (mode === "button") {
        const down = value > (def.threshold ?? 0.5);
        this.sources.set(source, { input: def.input, mode, value: down, pending: Boolean(previous?.pending || down && !previous?.value) });
      } else {
        this.sources.set(source, { input: def.input, mode, value: mode === "delta" ? Number(previous?.value || 0) + value : value, pending: false });
      }
    }
    /** Queued presses survive a down/up between ticks; deltas drain exactly once. */
    sample(dt) {
      const buttons = /* @__PURE__ */ Object.create(null);
      const axes = /* @__PURE__ */ Object.create(null);
      const deltas = /* @__PURE__ */ Object.create(null);
      for (const entry of this.sources.values()) {
        if (!entry.input) continue;
        if (entry.mode === "button") buttons[entry.input] = Boolean(buttons[entry.input] || entry.value || entry.pending);
        else if (entry.mode === "value") {
          if (Math.abs(Number(entry.value)) >= Math.abs(axes[entry.input] || 0)) axes[entry.input] = Number(entry.value);
        } else {
          const scale = entry.mode === "rate" ? Math.max(0, Math.min(0.25, dt)) : 1;
          deltas[entry.input] = (deltas[entry.input] || 0) + Number(entry.value) * scale;
        }
        entry.pending = false;
        if (entry.mode === "delta") entry.value = 0;
      }
      const result = { ...buttons, ...axes };
      for (const [input, value] of Object.entries(deltas)) result[input] = Number(result[input] || 0) + value;
      return result;
    }
    /** Browser Gamepad API or a native adapter can supply the same normalized pads. */
    gamepads(pads) {
      const live = /* @__PURE__ */ new Set();
      const commands = [];
      for (const pad of pads) {
        if (!pad) continue;
        for (const code of Object.keys(this.profile.gamepad)) {
          const match = code.match(/^(Button|Axis)(\d+)([+-])?$/);
          if (!match) continue;
          const source = `pad:${pad.index}:${code}`;
          live.add(source);
          let value = match[1] === "Button" ? pad.buttons[Number(match[2])]?.value || 0 : pad.axes[Number(match[2])] || 0;
          if (match[3]) value = Math.max(0, value * (match[3] === "-" ? -1 : 1));
          const command = this.event({ device: "gamepad", code, value, source });
          if (command) commands.push(command);
        }
      }
      for (const source of this.sources.keys()) if (source.startsWith("pad:") && !live.has(source)) this.sources.delete(source);
      return commands;
    }
    clear(keepCommands = false) {
      if (!keepCommands) this.sources.clear();
      else for (const [key, source] of this.sources) if (source.input) this.sources.delete(key);
    }
  };

  // src/input/bridge.ts
  var InputBridge = class {
    constructor(profile, dispatch) {
      this.dispatch = dispatch;
      this.controller = new InputController(profile);
    }
    event(event) {
      const command = this.controller.event(event);
      if (command) this.dispatch(command);
      return void 0;
    }
    command(command) {
      if (command === "host.fullscreen") return command;
      this.dispatch(command);
      return void 0;
    }
    gamepads(pads) {
      for (const command of this.controller.gamepads(pads)) this.dispatch(command);
    }
    sample(dt) {
      return this.controller.sample(dt);
    }
    clear(keepCommands = false) {
      this.controller.clear(keepCommands);
    }
  };

  // src/input/icons.ts
  var PATHS = {
    fist: '<path d="M7 11V7a1.5 1.5 0 0 1 3 0v3M10 10V6a1.5 1.5 0 0 1 3 0v4M13 10V7a1.5 1.5 0 0 1 3 0v4M16 11V8.5a1.5 1.5 0 0 1 3 0V14a6 6 0 0 1-6 6h-2a5 5 0 0 1-5-5v-2.5A1.5 1.5 0 0 1 7.5 11H9"/>',
    smash: '<path d="M12 3l2.2 4.8L19.5 6l-2.6 4.7L21 14l-5.2.8L14 20l-3.5-3.8L5 17.5l2.2-4.8L3 9.5l5.2-.8L12 3z"/>',
    sword: '<path d="M18.5 3.5L20.5 5.5 10 16l-2.5.5.5-2.5L18.5 3.5zM6.5 14.5l3 3M5 19l2-2"/>',
    fire: '<circle cx="12" cy="12" r="5"/><path d="M12 3v3M12 18v3M3 12h3M18 12h3"/>',
    shield: '<path d="M12 3l7 3v5c0 4.5-3 8.2-7 10-4-1.8-7-5.5-7-10V6l7-3z"/>',
    bolt: '<path d="M13 2L5 13h6l-1 9 9-12h-6l0-8z"/>',
    star: '<path d="M12 3l2.7 5.5 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.8 1-6.1-4.4-4.3 6.1-.9L12 3z"/>',
    jump: '<path d="M12 19V5M6 11l6-6 6 6"/>',
    dash: '<path d="M4 8h9M2 12h13M6 16h9M15 8l5 4-5 4"/>',
    use: '<circle cx="12" cy="12" r="7"/><circle cx="12" cy="12" r="2.2" fill="currentColor" stroke="none"/>',
    pause: '<path d="M9 6v12M15 6v12"/>',
    play: '<path d="M8 6l10 6-10 6V6z" fill="currentColor"/>',
    fullscreen: '<path d="M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5"/>',
    weapon: '<path d="M4 7h12l-3-3M20 17H8l3 3M20 7h-2M4 17h2"/>',
    left: '<path d="M15 6l-6 6 6 6"/>',
    right: '<path d="M9 6l6 6-6 6"/>',
    up: '<path d="M6 15l6-6 6 6"/>',
    down: '<path d="M6 9l6 6 6-6"/>',
    cam_left: '<path d="M19 12a7 7 0 0 0-12-4.9L4 10M4 5v5h5"/>',
    cam_right: '<path d="M5 12a7 7 0 0 1 12-4.9L20 10M20 5v5h-5"/>',
    paw: '<circle cx="8" cy="9" r="1.6" fill="currentColor" stroke="none"/><circle cx="12" cy="7" r="1.6" fill="currentColor" stroke="none"/><circle cx="16" cy="9" r="1.6" fill="currentColor" stroke="none"/><path d="M8.5 15.5c0-2 1.6-3.5 3.5-3.5s3.5 1.5 3.5 3.5c0 1.4-1.2 2.5-3.5 2.5s-3.5-1.1-3.5-2.5z"/>',
    skip: '<path d="M5 6l8 6-8 6V6zM17 6v12"/>'
  };
  function escapeAttr(value) {
    return value.replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  }
  function renderCustom(spec) {
    if (spec.src) {
      const trimmed = spec.src.trim();
      const lower = trimmed.toLowerCase();
      if (lower.startsWith("javascript:") || lower.startsWith("vbscript:")) return "";
      return `<img class="control-icon-img" src="${escapeAttr(trimmed)}" alt="" aria-hidden="true" draggable="false">`;
    }
    const paths = spec.paths ? spec.paths : spec.path ? [spec.path] : [];
    if (!paths.length) return "";
    const viewBox = escapeAttr(spec.view_box || "0 0 24 24");
    const fill = spec.fill ? "currentColor" : "none";
    const stroke = spec.fill ? "none" : "currentColor";
    const strokeWidth = spec.stroke_width ?? 2;
    const body = paths.map((d) => `<path d="${escapeAttr(d)}"/>`).join("");
    return `<svg class="control-icon" viewBox="${viewBox}" fill="${fill}" stroke="${stroke}" stroke-width="${strokeWidth}" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${body}</svg>`;
  }
  function renderTouchIcon(icon, customIcons) {
    if (typeof icon !== "string") return renderCustom(icon);
    const custom = customIcons?.[icon];
    if (custom !== void 0) {
      return typeof custom === "string" ? renderCustom({ path: custom }) : renderCustom(custom);
    }
    const body = PATHS[icon];
    if (!body) return "";
    return `<svg class="control-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${body}</svg>`;
  }

  // src/input/touch.ts
  function mountControlTouch(canvas, controls, profile, options) {
    const surface = canvas.parentElement || canvas;
    const padding = Math.max(0, Math.min(24, Number(canvas.dataset.pixelTouchPadding) || 0));
    const defaultCompact = profile.style === "compact";
    const defaultOpacity = profile.opacity ?? 0.55;
    const style = document.createElement("style");
    style.textContent = `.rune-control-touch{position:absolute;z-index:6;pointer-events:none;display:none;user-select:none;-webkit-user-select:none;-webkit-touch-callout:none;touch-action:none}@media(pointer:coarse),(hover:none){.rune-control-touch{display:block}}.rune-control-touch.is-touch{display:block}.rune-control-touch[hidden]{display:none}.rune-control-touch button{position:absolute;pointer-events:auto;touch-action:none;user-select:none;-webkit-user-select:none;-webkit-touch-callout:none;color:#fff;background:#172c42bb;border:2px solid #efca6a99;border-radius:50%;font:bold 11px ui-monospace,monospace;padding:4px;box-sizing:border-box;min-width:44px;min-height:44px}.rune-control-touch button:focus-visible{outline:3px solid white}.rune-control-touch .control-thumb{position:absolute;left:30%;top:30%;width:40%;height:40%;border-radius:50%;background:#efca6aaa;pointer-events:none}.rune-control-touch button.control-compact{background:transparent;border:0;padding:0;display:flex;align-items:center;justify-content:center}.rune-control-touch .control-badge,.rune-control-touch .control-stick-ring{position:relative;display:flex;align-items:center;justify-content:center;border-radius:50%;background:rgba(12,22,36,.44);border:1.5px solid rgba(255,255,255,.58);box-shadow:0 1px 6px rgba(0,0,0,.35);color:#fff;opacity:var(--control-opacity,.55);pointer-events:none;transition:opacity 90ms ease,transform 90ms ease,background-color 90ms ease}.rune-control-touch .control-badge-label{font:700 9px/1 ui-monospace,monospace;letter-spacing:.3px;pointer-events:none}.rune-control-touch .control-icon,.rune-control-touch .control-icon-img{width:58%;height:58%;display:block;pointer-events:none;object-fit:contain}.rune-control-touch .control-stick-ring .control-thumb{left:29%;top:29%;width:42%;height:42%;background:rgba(255,255,255,.78);box-shadow:0 1px 4px rgba(0,0,0,.35)}.rune-control-touch button.control-compact[data-active="true"] .control-badge,.rune-control-touch button.control-compact[data-active="true"] .control-stick-ring{opacity:min(1,calc(var(--control-opacity,.55) + .35));transform:scale(1.08);background:rgba(24,48,72,.72);border-color:rgba(255,255,255,.92)}`;
    document.head.append(style);
    const overlay = document.createElement("div");
    overlay.className = "rune-control-touch";
    surface.append(overlay);
    const position = getComputedStyle(surface).position;
    if (position === "static") surface.style.position = "relative";
    const oldTouchAction = canvas.style.touchAction;
    canvas.style.touchAction = "none";
    const hint = document.createElement("div");
    hint.className = "rune-control-rotate";
    hint.setAttribute("role", "status");
    hint.setAttribute("aria-live", "polite");
    const cramped = document.createElement("strong");
    cramped.textContent = "It's cramped in here";
    const rotate = document.createElement("span");
    rotate.textContent = "Please rotate your phone to landscape.";
    hint.append(cramped, rotate);
    surface.append(hint);
    style.textContent += ".rune-control-rotate{position:absolute;z-index:7;top:calc(max(12px,env(safe-area-inset-top)) + 68px);left:50%;transform:translateX(-50%);width:min(300px,calc(100% - 32px));padding:12px;box-sizing:border-box;border:1px solid #627b98;border-radius:8px;background:#142432ed;color:white;text-align:center;font:14px system-ui,sans-serif;pointer-events:none;user-select:none;-webkit-user-select:none}.rune-control-rotate strong,.rune-control-rotate span{display:block}.rune-control-rotate span{margin-top:6px;font-size:12px}.rune-control-rotate[hidden]{display:none!important}";
    const abort = new AbortController();
    function listen(target, name, fn) {
      target.addEventListener(name, fn, { signal: abort.signal, passive: false });
    }
    const pointers = /* @__PURE__ */ new Map();
    const occupied = /* @__PURE__ */ new Set();
    const visibility = /* @__PURE__ */ new Map();
    const starters = /* @__PURE__ */ new Map();
    function bind(target, start) {
      starters.set(target, start);
      listen(target, "pointerdown", start);
    }
    function visible(path) {
      if (path === void 0) return true;
      let value = options.state?.();
      for (const key of path.split(".")) {
        value = value && typeof value === "object" ? Reflect.get(value, key) : void 0;
      }
      if (typeof value !== "boolean") throw new Error(`Touch visible must reference boolean state: ${path}`);
      return value;
    }
    function activate(e) {
      e.preventDefault();
      e.stopPropagation();
      options.interact();
      overlay.classList.add("is-touch");
      canvas.focus({ preventScroll: true });
      if (!options.playing()) {
        if (options.tapToAdvance !== false) options.advance();
        return false;
      }
      if (options.paused()) {
        options.resume();
        return false;
      }
      return true;
    }
    function capture(target, e, pointer) {
      occupied.add(target);
      pointers.set(e.pointerId, pointer);
      if (target !== canvas && target !== surface) target.dataset.active = "true";
      try {
        target.setPointerCapture(e.pointerId);
      } catch {
      }
    }
    function emit(id, input, value, mode, cancel = false) {
      controls.event({ device: "virtual", code: id, source: `touch:${id}`, input, value, mode, cancel });
    }
    function button(label, id, anchor, offset, size) {
      const element = document.createElement("button");
      element.type = "button";
      element.textContent = label;
      element.dataset.controlTouch = id;
      element.setAttribute("aria-label", label);
      const [vertical, horizontal] = anchor.split("-");
      element.style[horizontal] = `max(${offset[0]}px,env(safe-area-inset-${horizontal}))`;
      element.style[vertical] = `max(${offset[1]}px,env(safe-area-inset-${vertical}))`;
      element.style.width = element.style.height = `${size}px`;
      overlay.append(element);
      return element;
    }
    if (profile.joystick) {
      let move2 = function(e, cancel = false) {
        const rect = stick.getBoundingClientRect(), radius = (compact ? ringSize : rect.width) * 0.36;
        let x = e ? (e.clientX - rect.left - rect.width / 2) / radius : 0;
        let y = e && !horizontalOnly ? -(e.clientY - rect.top - rect.height / 2) / radius : 0;
        const length = Math.hypot(x, y), deadzone = def.deadzone ?? 0.15;
        const strength = Math.min(1, Math.max(0, (length - deadzone) / (1 - deadzone)));
        x = length ? x / length * strength : 0;
        y = length ? y / length * strength : 0;
        thumb.style.transform = e ? `translate(${x * radius}px,${-y * radius}px)` : "";
        if (def.x) emit("stick:x", def.x, x, "value", cancel);
        if (def.y) emit("stick:y", def.y, y, "value", cancel);
        for (const [direction, amount] of [["left", -x], ["right", x], ["up", y], ["down", -y]]) {
          if (def[direction]) emit(`stick:${direction}`, def[direction], amount > 0.35, "button", cancel);
        }
      };
      var move = move2;
      const def = profile.joystick;
      const compact = defaultCompact || def.icon_size !== void 0 || def.hit_size !== void 0 || def.opacity !== void 0;
      const hitSize = def.hit_size ?? def.size ?? (compact ? 104 : 96);
      const ringSize = Math.min(hitSize, def.icon_size ?? Math.round(hitSize * 0.5));
      const stick = button(compact ? "" : "MOVE", "joystick", def.anchor || "bottom-left", def.offset || (compact ? [6, 6] : [12, 12]), hitSize);
      if (def.visible !== void 0) visibility.set(stick, def.visible);
      stick.dataset.gameplay = "true";
      stick.setAttribute("aria-label", "Move joystick");
      const thumb = document.createElement("span");
      thumb.className = "control-thumb";
      if (compact) {
        stick.classList.add("control-compact", "control-stick");
        stick.style.setProperty("--control-opacity", String(def.opacity ?? defaultOpacity));
        const ring = document.createElement("span");
        ring.className = "control-stick-ring";
        ring.style.width = ring.style.height = `${ringSize}px`;
        ring.append(thumb);
        stick.append(ring);
      } else {
        stick.append(thumb);
      }
      const horizontalOnly = !def.up && !def.down && !def.y;
      bind(stick, (e) => {
        if (occupied.has(stick) || !activate(e)) return;
        capture(stick, e, { target: stick, move: move2, end: (cancel) => move2(void 0, cancel) });
        move2(e);
      });
    }
    const compactBadges = /* @__PURE__ */ new Map();
    for (const [index, def] of (profile.buttons || []).entries()) {
      const compact = defaultCompact || def.icon !== void 0 || def.icon_size !== void 0 || def.hit_size !== void 0 || def.opacity !== void 0;
      const hitSize = def.hit_size ?? def.size ?? (compact ? 64 : 56);
      const label = def.label || def.aria_label || def.id;
      const target = button(compact ? "" : label, def.id, def.anchor || "bottom-right", def.offset || [12 + index * (hitSize + 8), 12], hitSize);
      if (def.visible !== void 0) visibility.set(target, def.visible);
      target.classList.add("touch-" + def.id);
      if (def.aria_label) target.setAttribute("aria-label", def.aria_label);
      if (def.input) target.dataset.gameplay = "true";
      if (compact) {
        const iconSize = Math.min(hitSize, def.icon_size ?? Math.round(hitSize * 0.52));
        target.classList.add("control-compact");
        target.style.setProperty("--control-opacity", String(def.opacity ?? defaultOpacity));
        const badge = document.createElement("span");
        badge.className = "control-badge";
        badge.style.width = badge.style.height = `${iconSize}px`;
        if (def.icon) {
          badge.innerHTML = renderTouchIcon(def.icon, profile.icons);
        } else {
          const text = document.createElement("span");
          text.className = "control-badge-label";
          text.textContent = label;
          badge.append(text);
        }
        target.append(badge);
        compactBadges.set(target, badge);
      }
      bind(target, (e) => {
        if (def.command) {
          e.preventDefault();
          e.stopPropagation();
          options.interact();
          canvas.focus({ preventScroll: true });
          if (controls.command(def.command) === "host.fullscreen") options.fullscreen();
          return;
        }
        if (occupied.has(target) || !activate(e)) return;
        let lastX = e.clientX;
        emit(def.id, def.input, true, "button");
        capture(target, e, { target, move: (e2) => {
          if (def.drag_x) emit(`${def.id}:look`, def.drag_x, (e2.clientX - lastX) * 1200 / Math.max(1, canvas.getBoundingClientRect().width) * (profile.look?.sensitivity ?? 1), "delta");
          lastX = e2.clientX;
        }, end: (cancel) => emit(def.id, def.input, false, "button", cancel) });
      });
      target.addEventListener("click", (e) => {
        e.preventDefault();
        e.stopPropagation();
      }, { signal: abort.signal });
    }
    if (padding > 0) {
      let available2 = function(button2) {
        const css = getComputedStyle(button2);
        return !button2.disabled && button2.getClientRects().length > 0 && css.visibility !== "hidden" && css.pointerEvents !== "none";
      }, distance2 = function(button2, x, y) {
        const r = button2.getBoundingClientRect();
        return Math.hypot(Math.max(r.left - x, 0, x - r.right), Math.max(r.top - y, 0, y - r.bottom));
      };
      var available = available2, distance = distance2;
      let assistedClickUntil = 0;
      const guardedTouches = /* @__PURE__ */ new Set();
      document.addEventListener("pointerdown", (e) => {
        assistedClickUntil = 0;
        guardedTouches.delete(e.pointerId);
      }, { signal: abort.signal, capture: true });
      document.addEventListener("pointerup", (e) => {
        assistedClickUntil = guardedTouches.delete(e.pointerId) ? Date.now() + 700 : 0;
      }, { signal: abort.signal, capture: true });
      document.addEventListener("pointercancel", (e) => {
        guardedTouches.delete(e.pointerId);
      }, { signal: abort.signal, capture: true });
      document.addEventListener("click", (e) => {
        if (e.isTrusted && e.detail !== 0 && Date.now() < assistedClickUntil) {
          assistedClickUntil = 0;
          e.preventDefault();
          e.stopImmediatePropagation();
        }
      }, { signal: abort.signal, capture: true });
      surface.addEventListener("pointerdown", (e) => {
        if (!["touch", "pen"].includes(e.pointerType)) return;
        overlay.classList.add("is-touch");
        const direct = e.target instanceof Element ? e.target.closest("button") : null;
        if (direct) {
          if (starters.has(direct)) {
            guardedTouches.add(e.pointerId);
            e.preventDefault();
          }
          return;
        }
        guardedTouches.add(e.pointerId);
        e.preventDefault();
        e.stopImmediatePropagation();
        let nearest, best = Infinity, center = Infinity;
        for (const button3 of Array.from(surface.querySelectorAll("button"))) {
          if (!available2(button3)) continue;
          const d = distance2(button3, e.clientX, e.clientY), r = button3.getBoundingClientRect();
          const c = Math.hypot(e.clientX - r.left - r.width / 2, e.clientY - r.top - r.height / 2);
          if (d <= padding && (d < best || d === best && c < center)) {
            nearest = button3;
            best = d;
            center = c;
          }
        }
        if (!nearest) return;
        const start = starters.get(nearest);
        if (start) {
          start(e);
          return;
        }
        if (occupied.has(surface)) return;
        const button2 = nearest;
        let inside = true;
        capture(surface, e, {
          target: surface,
          needsOverlay: false,
          move: (p) => {
            inside = distance2(button2, p.clientX, p.clientY) <= padding;
          },
          end: (cancel) => {
            if (!cancel && inside && button2.isConnected && available2(button2)) {
              button2.click();
            }
          }
        });
      }, { signal: abort.signal, capture: true, passive: false });
      const suppress = (e) => {
        e.preventDefault();
      };
      for (const name of ["contextmenu", "selectstart", "dragstart", "dblclick", "gesturestart", "gesturechange", "gestureend"]) {
        surface.addEventListener(name, suppress, { signal: abort.signal, passive: false });
      }
      surface.addEventListener("touchmove", suppress, { signal: abort.signal, passive: false });
      surface.addEventListener("click", (e) => {
        if (!(e.target instanceof Element && e.target.closest("button"))) {
          e.preventDefault();
          e.stopImmediatePropagation();
        }
      }, { signal: abort.signal, capture: true });
    }
    listen(canvas, "pointerdown", (e) => {
      if (!["touch", "pen"].includes(e.pointerType) || occupied.has(canvas)) return;
      if (!activate(e)) return;
      if (profile.tap && !profile.look) {
        if (profile.tap.command) {
          if (controls.command(profile.tap.command) === "host.fullscreen") options.fullscreen();
          return;
        }
        if (profile.tap.input) {
          emit("tap", profile.tap.input, true, "button");
          capture(canvas, e, {
            target: canvas,
            end: (cancel) => emit("tap", profile.tap.input, false, "button", cancel)
          });
        }
        return;
      }
      if (!profile.look) return;
      let lastX = e.clientX, lastY = e.clientY;
      capture(canvas, e, { target: canvas, move: (e2) => {
        emit("aim", profile.look.x, (e2.clientX - lastX) * 1200 / Math.max(1, canvas.getBoundingClientRect().width) * (profile.look.sensitivity ?? 1), "delta");
        lastX = e2.clientX;
        if (profile.look.y) emit("aim:y", profile.look.y, (e2.clientY - lastY) * 1200 / Math.max(1, canvas.getBoundingClientRect().height) * (profile.look.sensitivity ?? 1), "delta");
        lastY = e2.clientY;
      }, end: (cancel) => {
        if (cancel) {
          emit("aim", profile.look.x, 0, "delta", true);
          if (profile.look.y) emit("aim:y", profile.look.y, 0, "delta", true);
        }
      } });
    });
    listen(document, "pointermove", (e) => {
      const pointer = pointers.get(e.pointerId);
      if (pointer) {
        e.preventDefault();
        pointer.move?.(e);
      }
    });
    function end(e) {
      const pointer = pointers.get(e.pointerId);
      if (!pointer) return;
      pointers.delete(e.pointerId);
      occupied.delete(pointer.target);
      delete pointer.target.dataset.active;
      pointer.end(e.type !== "pointerup");
    }
    for (const name of ["pointerup", "pointercancel", "lostpointercapture"]) listen(document, name, end);
    function reset(keepMenu = false) {
      const active = [...pointers];
      for (const [id, pointer] of active) {
        if (keepMenu && pointer.needsOverlay === false) continue;
        pointers.delete(id);
        occupied.delete(pointer.target);
        delete pointer.target.dataset.active;
        pointer.end(true);
        try {
          pointer.target.releasePointerCapture(id);
        } catch {
        }
      }
    }
    function update() {
      const rect = canvas.getBoundingClientRect(), parent = surface.getBoundingClientRect();
      Object.assign(overlay.style, { left: `${rect.left - parent.left - surface.clientLeft}px`, top: `${rect.top - parent.top - surface.clientTop}px`, width: `${rect.width}px`, height: `${rect.height}px` });
      overlay.hidden = !visible(profile.visible);
      for (const element of Array.from(overlay.querySelectorAll("button"))) {
        element.hidden = element.dataset.gameplay === "true" && !options.playing() || !visible(visibility.get(element));
      }
      for (const [id, pointer] of [...pointers]) {
        if (overlay.hidden && pointer.needsOverlay !== false || pointer.target.hidden) {
          pointers.delete(id);
          occupied.delete(pointer.target);
          delete pointer.target.dataset.active;
          pointer.end(true);
          try {
            pointer.target.releasePointerCapture(id);
          } catch {
          }
        }
      }
      const expanded = options.expanded?.() || false;
      hint.hidden = !expanded || innerWidth >= innerHeight;
      for (const def of profile.buttons || []) {
        const target = Array.from(overlay.querySelectorAll("button")).find((b) => b.dataset.controlTouch === def.id);
        const badge = compactBadges.get(target);
        const label = def.label || def.aria_label || def.id;
        if (def.command === "host.pause") {
          const isPaused = options.paused();
          target.setAttribute("aria-label", isPaused ? "Resume game" : def.aria_label || label);
          if (badge && def.icon) {
            const desiredKey = isPaused ? "__play" : "__pause";
            if (badge.dataset.icon !== desiredKey) {
              badge.dataset.icon = desiredKey;
              badge.innerHTML = renderTouchIcon(isPaused ? "play" : def.icon, profile.icons);
            }
          } else if (!badge) {
            target.textContent = isPaused ? "RESUME" : label;
          }
        }
        if (def.command === "host.fullscreen" && !badge) target.textContent = expanded ? "EXIT" : label;
      }
    }
    const resize = new ResizeObserver(update);
    resize.observe(canvas);
    resize.observe(surface);
    update();
    return { reset, update, dispose() {
      reset();
      abort.abort();
      resize.disconnect();
      overlay.remove();
      hint.remove();
      style.remove();
      canvas.style.touchAction = oldTouchAction;
      if (position === "static") surface.style.position = "";
    } };
  }

  // src/input/shared.ts
  function mountSharedInput(canvas, profile, options) {
    let bridge = new InputBridge(profile, options.command);
    let lastPads = [];
    const blocked = /* @__PURE__ */ new Set();
    let gamepadErrorReported = false;
    const mountTouch = (next) => next.touch && next.touch.enabled !== false ? mountControlTouch(canvas, bridge, next.touch, {
      state: options.state,
      playing: options.playing,
      paused: options.paused,
      resume: options.resume,
      advance: options.advance,
      interact: options.interact,
      fullscreen: options.fullscreen,
      expanded: options.expanded,
      tapToAdvance: options.tapToAdvance
    }) : void 0;
    let touch = mountTouch(profile);
    function clear() {
      for (const pad of lastPads) {
        if (!pad) continue;
        pad.axes.forEach((value, index) => {
          if (Math.abs(value) > 0.1) blocked.add(`${pad.index}:a:${index}`);
        });
        pad.buttons.forEach((button, index) => {
          if (button.value > 0.1) blocked.add(`${pad.index}:b:${index}`);
        });
      }
      touch?.reset();
      bridge.clear();
    }
    return {
      setProfile(next) {
        clear();
        touch?.dispose();
        bridge = new InputBridge(next, options.command);
        touch = mountTouch(next);
      },
      sample(dt) {
        touch?.update();
        if (!options.active()) {
          clear();
          return {};
        }
        let pads = [];
        try {
          pads = navigator.getGamepads ? Array.from(navigator.getGamepads()) : [];
          gamepadErrorReported = false;
        } catch (error) {
          if (!gamepadErrorReported) console.warn("Unable to access gamepads:", error);
          gamepadErrorReported = true;
        }
        lastPads = pads;
        const live = new Set(pads.filter((pad) => pad !== null).map((pad) => pad.index));
        for (const key of blocked) if (!live.has(Number(key.split(":")[0]))) blocked.delete(key);
        bridge.gamepads(pads.map((pad) => {
          if (!pad) return null;
          const filter = (kind, index, value) => {
            const key = `${pad.index}:${kind}:${index}`;
            if (!blocked.has(key)) return value;
            if (Math.abs(value) <= 0.1) blocked.delete(key);
            return 0;
          };
          return {
            index: pad.index,
            axes: pad.axes.map((value, index) => filter("a", index, value)),
            buttons: pad.buttons.map((button, index) => ({ value: filter("b", index, button.value) }))
          };
        }));
        return bridge.sample(dt);
      },
      clear,
      dispose() {
        clear();
        touch?.dispose();
      }
    };
  }
  return __toCommonJS(shared_exports);
})();

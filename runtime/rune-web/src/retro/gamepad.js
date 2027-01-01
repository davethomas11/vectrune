// Gamepad input shared by both retro web players: the retro-web cabinet (preview.js) and the
// retro-web-emu page (runtime/retro/web_emu/controls.js).
// A binding is a code: "Button0", "Axis0-" / "Axis0+" (stick 0 pushed left / right), or "DpadUp",
// "DpadDown", "DpadLeft", "DpadRight".
//
// `binds()` returns { action id: [codes] }, `onAction(id, down)` gets each press and release,
// `active()` says whether the game should hear the pad, and `onChange()` runs when a pad is
// plugged in or removed.
function createRetroGamepad({ binds, onAction, active, onChange }) {
  const DPAD = ["DpadUp", "DpadDown", "DpadLeft", "DpadRight"];
  const PRESS = 0.5;
  const RELEASE = 0.35; // lower than PRESS, so a stick resting on the edge does not flicker
  let codes = new Set(); // everything held on any pad
  let stale = new Set(); // held since before the game could hear it: ignored until let go
  let actions = new Set(); // actions the pad is holding down
  let listening = null;
  let wasActive = false;

  function pads() {
    try { return Array.from(navigator.getGamepads ? navigator.getGamepads() : []).filter(p => p && p.connected); }
    catch (_) { return []; } // blocked by the embedding page
  }
  function readCodes() {
    const next = new Set();
    for (const pad of pads()) {
      const standard = pad.mapping === "standard";
      pad.buttons.forEach((b, i) => {
        if (b.pressed || b.value > PRESS) next.add(standard && i >= 12 && i <= 15 ? DPAD[i - 12] : "Button" + i);
      });
      pad.axes.forEach((v, i) => {
        if (!standard && i === 9) {
          // Pads the browser has no layout for report the D-pad as one "hat" axis: eight
          // directions clockwise from up, -1 to 1 in steps of 2/7, and out of range at rest.
          const step = (v + 1) * 3.5, dir = Math.round(step);
          if (dir < 0 || dir > 7 || Math.abs(step - dir) > 0.1) return;
          if (dir === 7 || dir <= 1) next.add("DpadUp");
          if (dir >= 1 && dir <= 3) next.add("DpadRight");
          if (dir >= 3 && dir <= 5) next.add("DpadDown");
          if (dir >= 5) next.add("DpadLeft");
          return;
        }
        const code = "Axis" + i + (v < 0 ? "-" : "+");
        if (Math.abs(v) > (codes.has(code) ? RELEASE : PRESS)) next.add(code);
      });
    }
    return next;
  }
  function setActions(next) {
    const before = actions;
    actions = next;
    for (const id of before) if (!next.has(id)) onAction(id, false);
    for (const id of next) if (!before.has(id)) onAction(id, true);
  }
  function poll() {
    codes = readCodes();
    for (const code of stale) if (!codes.has(code)) stale.delete(code);
    if (listening) {
      const code = [...codes].find(c => !stale.has(c));
      if (code) {
        const done = listening;
        listening = null;
        stale = new Set(codes);
        done(code);
      }
    }
    const isActive = !listening && active();
    if (isActive && !wasActive) stale = new Set(codes);
    wasActive = isActive;
    const next = new Set();
    if (isActive) {
      for (const [id, bound] of Object.entries(binds())) {
        if (bound.some(c => codes.has(c) && !stale.has(c))) next.add(id);
      }
    }
    setActions(next);
  }
  function release() {
    wasActive = false;
    setActions(new Set());
  }
  function frame() {
    poll();
    requestAnimationFrame(frame);
  }
  requestAnimationFrame(frame);
  // Animation frames stop in a hidden tab, so let go here.
  window.addEventListener("blur", release);
  document.addEventListener("visibilitychange", () => { if (document.hidden) release(); });
  for (const type of ["gamepadconnected", "gamepaddisconnected"]) window.addEventListener(type, () => onChange());

  const XBOX = ["A", "B", "X", "Y", "LB", "RB", "LT", "RT", "VIEW", "MENU", "L-STICK", "R-STICK"];
  const PLAYSTATION = ["✕", "○", "□", "△", "L1", "R1", "L2", "R2", "SHARE", "OPTIONS", "L3", "R3"];
  const NINTENDO = ["B", "A", "Y", "X", "L", "R", "ZL", "ZR", "−", "+", "L-STICK", "R-STICK"];
  function codeName(code) {
    if (!code) return "—";
    const dpad = DPAD.indexOf(code);
    if (dpad >= 0) return "D-PAD " + "↑↓←→"[dpad];
    const [, kind, number, sign] = code.match(/^(Button|Axis)(\d+)([+-]?)$/) || [];
    const pad = pads()[0];
    const standard = !pad || pad.mapping === "standard";
    if (kind === "Axis") {
      return standard && number < 4
        ? (number < 2 ? "STICK " : "R-STICK ") + (number % 2 ? (sign === "-" ? "↑" : "↓") : (sign === "-" ? "←" : "→"))
        : "AXIS " + number + sign;
    }
    const id = pad ? pad.id : "";
    const names = /054c|playstation|dualshock|dualsense/i.test(id) ? PLAYSTATION
      : /057e|nintendo|joy-con|switch/i.test(id) ? NINTENDO : XBOX;
    return (standard && names[number]) || "BUTTON " + number;
  }

  return {
    codeName,
    // The next new press goes to `done(code)` and not to the game.
    listen(done) { stale = new Set(codes); listening = done; },
    cancelListen() { listening = null; },
    status() {
      const found = pads();
      return found.length ? "🎮 " + found.map(p => p.id.replace(/\s*\(.*$/, "") || "Gamepad").join(", ")
        : "No gamepad found. Connect one and press any of its buttons.";
    },
    // Saved bindings over the defaults. An action may be saved with none: its button went elsewhere.
    loadBinds(defaults, saved) {
      return Object.fromEntries(Object.entries(defaults).map(([id, bound]) => [id,
        saved && Array.isArray(saved[id]) ? saved[id].filter(c => typeof c === "string").slice(0, 2) : bound.slice()]));
    },
    // `code` becomes the first binding of `id`, which keeps one spare, and leaves every other action.
    rebind(all, id, code) {
      const spare = all[id].find(c => c !== code);
      const out = {};
      for (const k of Object.keys(all)) out[k] = all[k].filter(c => c !== code);
      out[id] = spare ? [code, spare] : [code];
      return out;
    },
  };
}

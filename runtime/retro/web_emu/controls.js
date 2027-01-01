// Key and gamepad bindings for the retro-web-emu page, modeled on the retro-web cabinet settings.
// Expects `EMU_CONTROLS = { chipset, actions: [{ id, label, pad: [libretro ids], keys: [codes],
// buttons: [gamepad codes] }] }` and `createRetroGamepad` from rune-web's retro/gamepad.js.
(() => {
  const { chipset, actions } = EMU_CONTROLS;
  const STORE_KEY = "vectrune_retro_emu_binds:" + chipset;
  // EmulatorJS's own keyboard defaults (pad id -> keyCode). They are cleared on boot so a key
  // that is rebound here stops doing its old job. Keys set in EmulatorJS's own menu still work.
  const STOCK_KEYS = { 0: 88, 1: 83, 2: 86, 3: 13, 4: 38, 5: 40, 6: 37, 7: 39, 8: 90, 9: 65 };
  // The same for its gamepad defaults (pad id -> label), which would press a button twice.
  const STOCK_PADS = { 0: "BUTTON_2", 1: "BUTTON_4", 2: "SELECT", 3: "START", 4: "DPAD_UP", 5: "DPAD_DOWN", 6: "DPAD_LEFT", 7: "DPAD_RIGHT", 8: "BUTTON_1", 9: "BUTTON_3", 10: "LEFT_TOP_SHOULDER", 11: "RIGHT_TOP_SHOULDER" };
  const PADS_KEY = "vectrune_retro_emu_pads:" + chipset;
  const $ = id => document.getElementById(id);
  const defaults = () => Object.fromEntries(actions.map(a => [a.id, a.keys.slice()]));

  function load() {
    const binds = defaults();
    try {
      const saved = JSON.parse(localStorage.getItem(STORE_KEY)) || {};
      for (const a of actions) {
        if (Array.isArray(saved[a.id])) binds[a.id] = saved[a.id].filter(c => typeof c === "string").slice(0, 2);
      }
    } catch (_) {}
    return binds;
  }
  let binds = load();
  let listening = null;
  const gamepad = createRetroGamepad({
    binds: () => padBinds,
    onAction: (id, down) => { padHeld[id] = down; update(actions.find(a => a.id === id)); },
    active: () => !isOpen() && document.hasFocus() && !busy(),
    onChange: () => render(),
  });
  const padDefaults = () => Object.fromEntries(actions.map(a => [a.id, a.buttons.slice()]));
  let savedPads = null;
  try { savedPads = JSON.parse(localStorage.getItem(PADS_KEY)); } catch (_) {}
  let padBinds = gamepad.loadBinds(padDefaults(), savedPads);
  let listeningPad = null;
  const padHeld = {}; // action id -> held on a gamepad
  const held = new Map(); // key code -> action it is holding down

  function save() {
    try { localStorage.setItem(STORE_KEY, JSON.stringify(binds)); } catch (_) {}
    try { localStorage.setItem(PADS_KEY, JSON.stringify(padBinds)); } catch (_) {}
  }
  function keyName(code) {
    const names = { ArrowUp: "↑", ArrowDown: "↓", ArrowLeft: "←", ArrowRight: "→", Escape: "ESC", Backspace: "BKSP", ShiftLeft: "L-SHIFT", ShiftRight: "R-SHIFT" };
    return names[code] || code.replace(/^(Key|Digit)/, "").toUpperCase();
  }

  const emulator = () => (window.EJS_emulator && window.EJS_emulator.started ? window.EJS_emulator : null);
  // EmulatorJS's own menus and its keyboard mode take the input for themselves.
  const busy = () => { const emu = emulator(); return !!emu && (emu.isPopupOpen() || emu.getSettingValue("keyboardInput") === "enabled"); };
  function update(action) {
    const emu = emulator();
    const down = padHeld[action.id] || [...held.values()].includes(action);
    if (emu) for (const id of action.pad) emu.gameManager.simulateInput(0, id, down ? 1 : 0);
  }
  function release(code) {
    const action = held.get(code);
    if (!action) return false;
    held.delete(code);
    update(action);
    return true;
  }
  function releaseAll() {
    for (const code of [...held.keys()]) release(code);
  }
  const boot = setInterval(() => {
    const emu = emulator();
    if (!emu) return;
    clearInterval(boot);
    for (const [id, keyCode] of Object.entries(STOCK_KEYS)) {
      const control = emu.controls[0][id];
      if (control && control.value === keyCode) control.value = 0;
    }
    // Every connected gamepad plays as player 1 here, so clear the other players' defaults too.
    for (const player of Object.values(emu.controls)) {
      for (const [id, label] of Object.entries(STOCK_PADS)) {
        if (player[id] && player[id].value2 === label) delete player[id].value2;
      }
    }
  }, 50);

  const el = (tag, className, text) => {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text) node.textContent = text;
    return node;
  };
  function stopListening() {
    listening = null;
    listeningPad = null;
    gamepad.cancelListen();
  }
  function render() {
    $("pad-status").textContent = gamepad.status();
    $("kb-list").replaceChildren(...actions.map(a => {
      const row = el("span", "kb-item", a.label + " ");
      const codes = binds[a.id];
      row.append(...(codes.length ? codes.map(c => el("kbd", "", keyName(c))) : [el("kbd", "", "—")]));
      return row;
    }));
    $("settings-rows").replaceChildren(...actions.map(a => {
      const row = el("div", "settings-row");
      const on = listening === a.id;
      const btn = el("button", "kb-btn" + (on ? " listening" : ""), on ? "PRESS ANY KEY..." : binds[a.id].map(keyName).join(" / ") || "—");
      btn.type = "button";
      btn.dataset.rebind = a.id;
      btn.onclick = () => { stopListening(); listening = on ? null : a.id; render(); };
      const padOn = listeningPad === a.id;
      const padBtn = el("button", "kb-btn" + (padOn ? " listening" : ""), padOn ? "PRESS A BUTTON..." : padBinds[a.id].map(gamepad.codeName).join(" / ") || "—");
      padBtn.type = "button";
      padBtn.dataset.rebindPad = a.id;
      padBtn.onclick = () => {
        stopListening();
        if (!padOn) {
          listeningPad = a.id;
          gamepad.listen(code => {
            padBinds = gamepad.rebind(padBinds, a.id, code);
            listeningPad = null;
            save();
            render();
          });
        }
        render();
      };
      row.append(el("span", "", a.label), btn, padBtn);
      return row;
    }));
  }

  const modal = $("settings-modal");
  const isOpen = () => modal.classList.contains("open");
  function setOpen(open) {
    stopListening();
    releaseAll();
    modal.classList.toggle("open", open);
    modal.setAttribute("aria-hidden", String(!open));
    if (!open && document.activeElement) document.activeElement.blur(); // or Space would reopen it
    render();
  }
  $("btn-settings").onclick = () => setOpen(true);
  $("btn-settings-close").onclick = () => setOpen(false);
  $("btn-reset-binds").onclick = () => { binds = defaults(); padBinds = gamepad.loadBinds(padDefaults()); stopListening(); save(); render(); };
  modal.addEventListener("pointerdown", e => { if (e.target === modal) setOpen(false); });

  function rebind(id, code) {
    const spare = binds[id].find(c => c !== code);
    for (const k of Object.keys(binds)) binds[k] = binds[k].filter(c => c !== code);
    binds[id] = spare ? [code, spare] : [code];
    listening = null;
    save();
    render();
  }
  // Captured on window, so keys work without clicking the game first.
  window.addEventListener("keydown", e => {
    if (isOpen()) {
      e.stopPropagation();
      if (listening) {
        e.preventDefault();
        if (e.code === "Escape") { listening = null; render(); }
        else if (e.code) rebind(listening, e.code);
      } else if (e.code === "Escape") {
        if (listeningPad) { stopListening(); render(); }
        else setOpen(false);
      }
      return;
    }
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    if (e.target.closest && e.target.closest("input, textarea, select")) return;
    if (busy()) return;
    const action = actions.find(a => binds[a.id].includes(e.code));
    if (!action) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.repeat || held.has(e.code)) return;
    held.set(e.code, action);
    update(action);
  }, true);
  window.addEventListener("keyup", e => {
    if (release(e.code)) { e.preventDefault(); e.stopPropagation(); }
  }, true);
  window.addEventListener("blur", releaseAll);
  render();
})();

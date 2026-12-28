const canvas = document.querySelector('[data-guppie-canvas]');
const fallbackCanvas = document.querySelector('[data-guppie-fallback-canvas]');
const asciiCanvas = document.querySelector('[data-guppie-ascii-canvas]');
const switchButton = document.querySelector('[data-guppie-switch]');
const alternateButtons = [...document.querySelectorAll('[data-guppie-alternate]')];
const overlay = document.querySelector('[data-guppie-ui]');
const errorBox = document.querySelector('[data-guppie-error]');
const status = document.querySelector('[data-guppie-status]');
const controlHint = document.querySelector('[data-guppie-control-hint]');
const fps = document.querySelector('[data-guppie-fps]');
let worker;
let dispose;
let stopped = false;
let latest = null;
let dirty = false;
let framePending = false;
const profiling = new URLSearchParams(location.search).get('profile') === '1';
if (profiling) Object.assign(fps.style, {
  top: 'auto', bottom: '0.75rem', background: '#03101dea', padding: '6px 10px', borderRadius: '4px',
});
let frameSent = 0;
let workerMs = 0;
let responses = 0;
let musicPlaying = false;
let renderer = 'gpu';
let webgpuAvailable = !!navigator.gpu;
let generation = 0;
let fallbackFrame = 0;
let asciiWorker;
let asciiDeadline = 0;
let currentControls = null;
let currentControlCase = null;
let sharedInput;
let inputProfile;
let gpuMount = Promise.resolve();
let sceneDrawCount = 0;
let previousSave = null;
const MAX_SAVE_BYTES = 65536;

function loadSave() {
  if (!GAME.persistence) return null;
  const raw = localStorage.getItem('rune-pixel-' + GAME.persistence.key);
  if (raw === null) return null;
  if (new TextEncoder().encode(raw).length > MAX_SAVE_BYTES) throw new Error('Guppie save is too large');
  let saved;
  try {
    saved = JSON.parse(raw);
  } catch (error) {
    throw new Error(`Invalid Guppie save JSON: ${error.message}`);
  }
  if (!saved || saved.version !== 1 || !saved.data || typeof saved.data !== 'object' || Array.isArray(saved.data)) {
    throw new Error('Invalid Guppie save format');
  }
  return saved.data;
}

function saveState(state) {
  if (!GAME.persistence) return;
  const value = state[GAME.persistence.state];
  if (!value || typeof value !== 'object' || Array.isArray(value)) throw new Error('Invalid Guppie persistence state');
  const json = JSON.stringify({ version: 1, data: value });
  if (new TextEncoder().encode(json).length > MAX_SAVE_BYTES) throw new Error('Guppie save is too large');
  if (json !== previousSave) {
    localStorage.setItem('rune-pixel-' + GAME.persistence.key, json);
    previousSave = json;
  }
}

function updateControlHint() {
  const name = currentControls && latest ? stateValue(latest, currentControls.state) : null;
  const selected = name !== null && Object.hasOwn(currentControls.cases, name) ? name : null;
  if (selected !== currentControlCase) {
    currentControlCase = selected;
    sharedInput?.clear();
  }
  const profile = selected === null ? GAME.worker.browserControls : currentControls.cases[selected].browserControls;
  if (sharedInput && profile && profile !== inputProfile) {
    sharedInput.setProfile(profile);
    inputProfile = profile;
  }
  const hint = selected !== null ? currentControls.cases[selected].hint : null;
  controlHint.textContent = hint || '';
  controlHint.hidden = !hint;
}

function setRendererControls(controls) {
  sharedInput?.clear();
  currentControls = controls;
  currentControlCase = null;
  worker.postMessage({ type: 'controls', controls });
  updateControlHint();
}

function stopAscii() {
  clearTimeout(asciiDeadline);
  if (asciiWorker) asciiWorker.terminate();
  asciiWorker = null;
}

function setButtonLabel(button, label, slot) {
  button.textContent = label;
  if (slot >= 1 && slot <= 9) {
    const hint = document.createElement('small');
    hint.textContent = `Shift+${slot}`;
    button.appendChild(hint);
  }
}

function updateButtons() {
  if (switchButton) {
    const slot = GAME.alternates.length + 1;
    if (renderer === 'fallback') {
      switchButton.hidden = !webgpuAvailable;
      setButtonLabel(switchButton, 'Use WebGPU', slot);
    } else {
      switchButton.hidden = false;
      setButtonLabel(switchButton, 'Use Canvas 2D', slot);
    }
  }
  alternateButtons.forEach((button, index) => {
    const isGpuAlt = GAME.alternates[index][1].kind === 'guppie-render';
    if (!webgpuAvailable && isGpuAlt) {
      button.hidden = true;
      return;
    }
    if (renderer === `ascii-${index}`) {
      button.hidden = !webgpuAvailable;
      setButtonLabel(button, 'Use WebGPU', index + 1);
    } else {
      button.hidden = false;
      setButtonLabel(button, `Use ${GAME.alternates[index][0]}`, index + 1);
    }
  });
}

const active = () => !document.hidden && document.hasFocus();

function revealGame() {
  document.documentElement.dataset.runeGameState = 'ready';
  if (window.parent !== window) window.parent.postMessage({ type: 'rune-game-ready' }, '*');
}

function fail(error) {
  if (stopped) return;
  stopped = true;
  generation++;
  cancelAnimationFrame(fallbackFrame);
  stopAscii();
  if (worker) worker.terminate();
  sharedInput?.dispose();
  if (dispose) dispose();
  if (globalThis.__RuneGuppieAudio) __RuneGuppieAudio.stopMusic();
  canvas.hidden = true;
  fallbackCanvas.hidden = true;
  asciiCanvas.hidden = true;
  fps.hidden = true;
  controlHint.hidden = true;
  overlay.hidden = true;
  if (switchButton) switchButton.hidden = true;
  alternateButtons.forEach(button => { button.hidden = true; });
  errorBox.hidden = false;
  status.textContent = String(error && (error.message || error) || 'Unknown error');
  revealGame();
}

function decodeBase64(value) {
  const raw = atob(value);
  return Uint8Array.from(raw, char => char.charCodeAt(0));
}

function stateValue(state, path) {
  let value = state;
  for (const part of path.replace(/\[(\d+)\]/g, '.$1').split('.')) {
    if (value == null || !(part in Object(value))) throw new Error(`Missing Guppie state ${path}`);
    value = value[part];
  }
  return value;
}

function uiValue(state, binding) {
  const meter = /^meter\((.*),\s*(\d+)\)$/.exec(binding);
  if (meter) {
    const items = stateValue(state, meter[1].trim());
    if (!Array.isArray(items)) throw new Error(`Invalid Guppie meter array ${meter[1].trim()}`);
    const item = items[Number(meter[2])];
    if (item === undefined) return '';
    if (typeof item.label !== 'string') throw new Error('Invalid Guppie meter label');
    if (typeof item.value !== 'number' || !Number.isFinite(item.value) ||
        typeof item.max !== 'number' || !Number.isFinite(item.max) || item.max <= 0) {
      return `${item.label} [INVALID METER]`;
    }
    const filled = Math.round(Math.max(0, Math.min(1, item.value / item.max)) * 16);
    return `${item.label} [${'#'.repeat(filled)}${'-'.repeat(16 - filled)}] ${item.value}/${item.max}`;
  }
  const optional = /^optional\((.*)\)$/.exec(binding);
  const paragraphs = /^paragraphs\((.*)\)$/.exec(binding);
  const selected = /^selected\((.*),\s*(\d+)\)$/.exec(binding);
  if (!optional && !paragraphs && !selected) return String(stateValue(state, binding));
  const path = (optional ? optional[1] : paragraphs ? paragraphs[1] : selected[1]).trim();
  let value = state;
  for (const part of path.replace(/\[(\d+)\]/g, '.$1').split('.')) {
    if (value == null || !(part in Object(value))) return '';
    value = value[part];
  }
  if (selected) return value === Number(selected[2]) ? '>' : '';
  const text = value == null ? '' : String(value);
  return paragraphs ? text.replaceAll('|', '\n') : text;
}

function encodeWrites(state, bindings = GAME.bindings) {
  const writes = [];
  for (const binding of bindings) {
    if (binding.collection) {
      const spec = binding.collection;
      const items = stateValue(state, spec.root);
      if (!Array.isArray(items) || items.length > spec.capacity ||
          (!spec.dynamic && items.length !== spec.fixed_len)) {
        throw new Error(`Invalid Guppie GPU collection ${spec.root}`);
      }
      for (let index = 0; index < spec.capacity; index++) {
        const values = spec.fields.map(field => index < items.length ? items[index][field] : 0);
        writes.push([binding.buffer, binding.offset + index * spec.stride, values]);
      }
    } else {
      writes.push([binding.buffer, binding.offset, binding.state.map(path => stateValue(state, path))]);
    }
  }
  for (const [name, offset, values] of writes) {
    if (!values.every(value => typeof value === 'number' && Number.isFinite(Math.fround(value)))) {
      throw new Error(`Invalid Guppie GPU data for ${name} at ${offset}`);
    }
  }
  return writes;
}

// Match gpu_ui::apply_effects. Keep line nodes stable while the camera moves.
function updateCrawl(node, value, progress) {
  if (node.crawlSource !== value) {
    node.crawlSource = value;
    node.replaceChildren();
    for (const line of value.split('\n')) {
      const row = document.createElement('div');
      row.textContent = line;
      Object.assign(row.style, {position: 'absolute', transformOrigin: '50% 0'});
      node.append(row);
    }
  }
  const span = GAME.height - parseFloat(node.style.top);
  const distance = progress * (node.children.length + 12);
  let i = 0;
  for (const row of node.children) {
    const t = (distance - i++) / 13;
    row.hidden = t <= 0 || t >= 1;
    if (row.hidden) continue;
    const factor = 1 / (1 + 1.45 * t);
    const y = span * (1 - 2.45 * t * factor);
    row.style.transform = `translate(-50%, ${y}px) scale(${factor})`;
    row.style.opacity = Math.min(t * 40, 1, (1 - t) * 4);
  }
}

function updateUI(state, width, height) {
  const scale = Math.min(width / GAME.width, height / GAME.height);
  overlay.style.width = `${GAME.width}px`;
  overlay.style.height = `${GAME.height}px`;
  overlay.style.left = `${(width - GAME.width * scale) / 2}px`;
  overlay.style.top = `${(height - GAME.height * scale) / 2}px`;
  overlay.style.transform = `scale(${scale})`;
  const display = Object.fromEntries(GAME.ui.map(([name, path]) => [name, uiValue(state, path)]));
  const [story, travel, fade] = GAME.effects || [];
  const control = name => {
    const value = Number(display[name]);
    if (!Number.isFinite(value) || display[name] === '') throw new Error('UI effect requires a finite number');
    return Math.max(0, Math.min(1, value));
  };
  if (fade) overlay.lastElementChild.style.opacity = control(fade);
  for (const element of overlay.children) {
    if (!element.dataset.binding) continue;
    const value = display[element.dataset.binding];
    if (element.hidden !== (value === '')) element.hidden = value === '';
    if (element.dataset.text === 'true') {
      if (!/^[\x20-\x7e\n]*$/.test(value)) throw new Error('Guppie UI supports printable ASCII and newlines only');
      if (element.dataset.binding === story) {
        updateCrawl(element, value, control(travel));
        continue;
      }
      if (element.textContent !== value) element.textContent = value;
    }
  }
}

function color(values) {
  const srgb = value => value <= 0.0031308 ? value * 12.92 : 1.055 * Math.pow(value, 1 / 2.4) - 0.055;
  return `rgba(${values.slice(0, 3).map(value => Math.round(srgb(value) * 255)).join(',')},${values[3]})`;
}

function buildUI() {
  for (const [name, rect, tint] of GAME.panels) {
    const node = document.createElement('div');
    node.dataset.binding = name;
    Object.assign(node.style, {
      position: 'absolute', left: `${rect[0]}px`, top: `${rect[1]}px`,
      width: `${rect[2]}px`, height: `${rect[3]}px`, background: color(tint),
    });
    overlay.append(node);
  }
  const [story, travel, fade] = GAME.effects || [];
  for (const [name, values] of GAME.styles) {
    if (name === travel || name === fade) continue;
    const node = document.createElement('div');
    node.dataset.binding = name;
    node.dataset.text = 'true';
    Object.assign(node.style, {
      position: 'absolute', left: `${values[0]}px`, top: `${values[1]}px`,
      font: `${values[2] * 8}px/1.25 monospace`, letterSpacing: `${values[2] * 3.2}px`,
      whiteSpace: 'pre', color: color(values.slice(3)),
    });
    if (name === story) {
      // Keep an eight-unit advance but fill more of each cell at the horizon.
      node.style.font = `bold ${values[2] * 11.5}px/1 monospace`;
      node.style.letterSpacing = `${values[2] * 1.08}px`;
      node.style.textShadow = '0 1px 3px black';
    }
    overlay.append(node);
  }
  if (fade) {
    const veil = document.createElement('div');
    Object.assign(veil.style, {position: 'absolute', inset: '-100vmax', background: 'black', pointerEvents: 'none', opacity: 0});
    overlay.append(veil);
  }
}

function audioEvents(events) {
  for (const { operation, args } of events) {
    switch (operation) {
      case 'sound.play': __RuneGuppieAudio.playSound(args[0]); break;
      case 'music.play':
        musicPlaying = true;
        __RuneGuppieAudio.playMusic(args[0], args[1], args[2]);
        if (!active()) __RuneGuppieAudio.pauseMusic();
        break;
      case 'music.stop': musicPlaying = false; __RuneGuppieAudio.stopMusic(); break;
      case 'music.tempo': __RuneGuppieAudio.setMusicTempo(args[0]); break;
      case 'music.pause': musicPlaying = false; __RuneGuppieAudio.pauseMusic(); break;
      case 'music.resume':
        musicPlaying = true;
        if (active()) __RuneGuppieAudio.resumeMusic();
        break;
      default: throw new Error(`Unsupported Guppie audio event ${operation}`);
    }
  }
}

async function start() {
  const savedState = loadSave();
  buildUI();
  __RuneGuppieAudio.install(GAME.audio, true);
  const prefix = GAME.workerRuntime
    ? `importScripts(${JSON.stringify(new URL(GAME.workerRuntime, location.href).href)});\n`
    : '';
  const url = URL.createObjectURL(new Blob([prefix, decodeBase64(WORKER)], { type: 'text/javascript' }));
  worker = new Worker(url);
  URL.revokeObjectURL(url);
  worker.onerror = event => fail(new Error(event.message));
  worker.onmessageerror = () => fail(new Error('Invalid Guppie worker message'));
  worker.onmessage = ({ data }) => {
    try {
      if (data.type === 'error') throw new Error(data.message);
      if (data.type === 'frame') {
        framePending = false;
        if (data.unchanged) return;
        if (profiling) {
          workerMs += performance.now() - frameSent;
          responses++;
        }
      }
      saveState(data.state);
      latest = data.state;
      dirty = true;
      audioEvents(data.audio);
      updateControlHint();
      if (data.type === 'boot') {
        if (GAME.worker.browserControls) {
          sharedInput = __RuneSharedInput.mountSharedInput(
            document.querySelector('[data-guppie-input]'), GAME.worker.browserControls, {
              active, state: () => latest,
              interact: unlockAudio,
              command: name => worker.postMessage({ type: 'command', name }),
              playing: () => true, paused: () => false,
              resume: () => { throw new Error('Guppie does not use host resume'); },
              advance: () => { throw new Error('Guppie does not use host advance'); },
              fullscreen: () => { throw new Error('Guppie does not support host fullscreen'); },
              tapToAdvance: false,
            },
          );
          inputProfile = GAME.worker.browserControls;
          updateControlHint();
        }
        revealGame();
      }
    } catch (error) { fail(error); }
  };
  worker.postMessage({ type: 'boot', ...GAME.worker, persistence: GAME.persistence, savedState });
  const keys = new Set([...Object.keys(GAME.worker.keys), ...Object.keys(GAME.worker.commands)]);
  for (const [, alternate] of GAME.alternates) {
    for (const profile of Object.values(alternate.controls?.cases || {})) {
      for (const key of [...Object.keys(profile.keys), ...Object.keys(profile.commands)]) keys.add(key);
    }
  }
  const unlockAudio = () => {
    __RuneGuppieAudio.unlockAudio();
    if (!musicPlaying || !active()) __RuneGuppieAudio.pauseMusic();
  };
  const toggleFallback = () => {
    if (stopped || !switchButton) return;
    if (renderer === 'fallback' && !webgpuAvailable) return;
    worker.postMessage({ type: 'suspend' });
    try {
      if (renderer !== 'fallback') mountFallback();
      else { dirty = true; mountGpu(); }
    } catch (error) { fail(error); }
  };
  const toggleAlternate = index => {
    if (stopped || index < 0 || index >= GAME.alternates.length) return;
    const isGpuAlt = GAME.alternates[index][1].kind === 'guppie-render';
    if (!webgpuAvailable && isGpuAlt) return;
    if (renderer === `ascii-${index}` && !webgpuAvailable) return;
    worker.postMessage({ type: 'suspend' });
    try {
      if (renderer === `ascii-${index}`) { dirty = true; mountGpu(); }
      else if (isGpuAlt) mountGpu(index);
      else mountAscii(index);
    } catch (error) { fail(error); }
  };
  window.addEventListener('keydown', event => {
    if (stopped) return;
    if (event.shiftKey && !event.ctrlKey && !event.altKey && !event.metaKey && !event.repeat) {
      if (event.code === 'Digit0' && renderer !== 'gpu' && webgpuAvailable) {
        event.preventDefault();
        worker.postMessage({ type: 'suspend' });
        try { dirty = true; mountGpu(); } catch (error) { fail(error); }
        return;
      }
      const match = /^Digit([1-9])$/.exec(event.code);
      if (match) {
        const index = Number(match[1]) - 1;
        if (index < GAME.alternates.length) {
          event.preventDefault();
          toggleAlternate(index);
          return;
        }
        if (index === GAME.alternates.length && switchButton) {
          event.preventDefault();
          toggleFallback();
          return;
        }
      }
    }
    if (event.target instanceof Element && event.target.closest('[data-guppie-controls]')) return;
    if (keys.has(event.code)) {
      event.preventDefault();
      unlockAudio();
      worker.postMessage({ type: 'down', code: event.code, repeat: event.repeat });
    }
  });
  window.addEventListener('keyup', event => {
    if (keys.has(event.code) && !stopped) worker.postMessage({ type: 'up', code: event.code });
  });
  window.addEventListener('pointerdown', () => { if (!stopped) unlockAudio(); });
  const stage = document.querySelector('main') || canvas;
  const activeCanvas = () => (!asciiCanvas.hidden ? asciiCanvas : (!fallbackCanvas.hidden ? fallbackCanvas : canvas));
  const isPointerLocked = () => document.pointerLockElement === stage || document.pointerLockElement === activeCanvas();
  const is2dFallback = () => renderer === 'fallback' && !GAME.fallback?.camera;
  stage.addEventListener('click', event => {
    if (stopped || !GAME.scene3d) return;
    if (event.target instanceof Element && event.target.closest('[data-guppie-controls]')) return;
    unlockAudio();
    if (is2dFallback() || !isPointerLocked()) {
      const target = activeCanvas();
      const rect = target.getBoundingClientRect();
      if (rect.width > 0 && rect.height > 0) {
        const ux = ((event.clientX - rect.left) / rect.width) * (GAME.size?.[0] || 960);
        const uy = ((event.clientY - rect.top) / rect.height) * (GAME.size?.[1] || 540);
        worker.postMessage({ type: 'ui_click', x: ux, y: uy });
      }
      if (!is2dFallback()) {
        Promise.resolve(stage.requestPointerLock?.()).catch(() => {});
      }
    }
  });
  stage.addEventListener('mousedown', event => {
    if (stopped || event.button !== 0) return;
    if (!is2dFallback() && !isPointerLocked()) return;
    if (event.target instanceof Element && event.target.closest('[data-guppie-controls]')) return;
    if (keys.has('MouseLeft')) {
      unlockAudio();
      worker.postMessage({ type: 'down', code: 'MouseLeft', repeat: false });
    }
  });
  let pendingLookDx = 0, pendingLookDy = 0;
  window.addEventListener('mousemove', event => {
    if (stopped || !GAME.scene3d || is2dFallback()) return;
    if (isPointerLocked() || (event.buttons & 1)) {
      if (event.movementX || event.movementY) {
        pendingLookDx += event.movementX;
        pendingLookDy += event.movementY;
      }
    }
  });
  window.addEventListener('mouseup', event => {
    if (stopped || event.button !== 0) return;
    if (keys.has('MouseLeft')) worker.postMessage({ type: 'up', code: 'MouseLeft' });
  });
  let releaseTouchInputs = () => {};
  if (GAME.scene3d) {
    const hasMove = keys.has('KeyW') || keys.has('KeyS') || keys.has('KeyA') || keys.has('KeyD');
    const shootCode = keys.has('MouseLeft') ? 'MouseLeft' : (keys.has('KeyF') ? 'KeyF' : null);
    const hasJump = keys.has('Space');
    if (hasMove || shootCode || hasJump) {
      const style = document.createElement('style');
      style.textContent = `
        main{touch-action:none}
        .guppie-touch{position:fixed;inset:0;pointer-events:none;display:none;z-index:20;user-select:none;-webkit-user-select:none;touch-action:none}
        @media (pointer:coarse),(hover:none){.guppie-touch{display:block}}
        .guppie-touch.is-touch{display:block}
        .guppie-touch button{pointer-events:auto;touch-action:none;box-sizing:border-box;color:#fff4d6;background:#121e28aa;border:2px solid #f4c85499;font:700 11px ui-monospace,monospace;letter-spacing:.04em;box-shadow:0 2px 12px #0009;user-select:none;-webkit-user-select:none}
        .guppie-touch .gt-stick{position:fixed;left:max(14px,env(safe-area-inset-left));bottom:max(54px,env(safe-area-inset-bottom));width:clamp(84px,24vmin,116px);height:clamp(84px,24vmin,116px);border-radius:50%;padding:0;background:radial-gradient(circle,#26404d88,#0c151f88)}
        .guppie-touch .gt-stick:before{content:'MOVE';position:absolute;left:0;right:0;top:7px;font-size:9px;letter-spacing:1px;color:#d6e4ecaa}
        .guppie-touch .gt-thumb{position:absolute;left:30%;top:30%;width:40%;height:40%;border-radius:50%;background:#f4c854aa;border:2px solid #fff3c4;pointer-events:none;will-change:transform}
        .guppie-touch .gt-shoot{position:fixed;right:max(16px,env(safe-area-inset-right));bottom:max(56px,env(safe-area-inset-bottom));width:68px;height:68px;border-radius:50%;background:#8f3224cc;border-color:#ffb482;font-size:11px}
        .guppie-touch .gt-shoot.active{background:#c4452fee;transform:scale(0.95)}
        .guppie-touch .gt-jump{position:fixed;right:max(96px,env(safe-area-inset-right));bottom:max(60px,env(safe-area-inset-bottom));width:52px;height:52px;border-radius:50%;background:#2b5438cc;border-color:#8de89a;font-size:10px}
        .guppie-touch .gt-top{position:fixed;right:max(10px,env(safe-area-inset-right));top:max(10px,env(safe-area-inset-top));display:flex;gap:6px;pointer-events:none}
        .guppie-touch .gt-top button{border-radius:6px;min-height:34px;padding:4px 9px;font-size:10px}
      `;
      document.head.appendChild(style);
      const touchUi = document.createElement('div');
      touchUi.className = 'guppie-touch';
      touchUi.setAttribute('data-guppie-controls', 'touch');
      const parts = [];
      if (hasMove) parts.push('<button type="button" class="gt-stick" aria-label="Move joystick"><span class="gt-thumb"></span></button>');
      if (hasJump) parts.push('<button type="button" class="gt-jump" aria-label="Jump">JUMP</button>');
      if (shootCode) parts.push('<button type="button" class="gt-shoot" aria-label="Hold to draw and aim, release to shoot">DRAW</button>');
      const topBtns = [];
      if (keys.has('KeyM')) topBtns.push('<button type="button" data-gt-cmd="KeyM" aria-label="Mute">MUTE</button>');
      if (keys.has('KeyP')) topBtns.push('<button type="button" data-gt-cmd="KeyP" aria-label="Pause">PAUSE</button>');
      if (keys.has('KeyR')) topBtns.push('<button type="button" data-gt-cmd="KeyR" aria-label="Reset">RESET</button>');
      topBtns.push('<button type="button" data-gt-full="1" aria-label="Fullscreen">FULL</button>');
      parts.push(`<div class="gt-top">${topBtns.join('')}</div>`);
      touchUi.innerHTML = parts.join('');
      document.body.appendChild(touchUi);
      const held = new Set();
      const setKey = (code, down) => {
        if (!keys.has(code)) return;
        if (down && !held.has(code)) {
          held.add(code);
          worker.postMessage({ type: 'down', code, repeat: false });
        } else if (!down && held.has(code)) {
          held.delete(code);
          worker.postMessage({ type: 'up', code });
        }
      };
      const stick = touchUi.querySelector('.gt-stick');
      const thumb = touchUi.querySelector('.gt-thumb');
      let stickId = null;
      const resetStick = () => {
        stickId = null;
        if (thumb) thumb.style.transform = '';
        setKey('KeyW', false); setKey('KeyS', false); setKey('KeyA', false); setKey('KeyD', false);
      };
      if (stick) {
        const updateStick = touch => {
          const rect = stick.getBoundingClientRect();
          const cx = rect.left + rect.width * 0.5;
          const cy = rect.top + rect.height * 0.5;
          const maxR = Math.max(18, rect.width * 0.38);
          let dx = touch.clientX - cx;
          let dy = touch.clientY - cy;
          const dist = Math.hypot(dx, dy);
          if (dist > maxR) { dx = (dx / dist) * maxR; dy = (dy / dist) * maxR; }
          if (thumb) thumb.style.transform = `translate(${dx}px, ${dy}px)`;
          const nx = dx / maxR, ny = dy / maxR;
          setKey('KeyW', ny < -0.24);
          setKey('KeyS', ny > 0.24);
          setKey('KeyA', nx < -0.24);
          setKey('KeyD', nx > 0.24);
        };
        stick.addEventListener('touchstart', event => {
          if (stopped) return;
          event.preventDefault();
          touchUi.classList.add('is-touch');
          unlockAudio();
          if (stickId === null && event.changedTouches.length) {
            stickId = event.changedTouches[0].identifier;
            updateStick(event.changedTouches[0]);
          }
        }, { passive: false });
        stick.addEventListener('touchmove', event => {
          if (stopped || stickId === null) return;
          for (const t of event.changedTouches) {
            if (t.identifier === stickId) { event.preventDefault(); updateStick(t); break; }
          }
        }, { passive: false });
        const endStick = event => {
          for (const t of event.changedTouches) {
            if (t.identifier === stickId) { event.preventDefault(); resetStick(); break; }
          }
        };
        stick.addEventListener('touchend', endStick, { passive: false });
        stick.addEventListener('touchcancel', endStick, { passive: false });
      }
      const shootBtn = touchUi.querySelector('.gt-shoot');
      let shootId = null, shootLastX = 0, shootLastY = 0;
      const resetShoot = () => {
        shootId = null;
        if (shootBtn) shootBtn.classList.remove('active');
        if (shootCode) setKey(shootCode, false);
      };
      if (shootBtn && shootCode) {
        shootBtn.addEventListener('touchstart', event => {
          if (stopped) return;
          event.preventDefault();
          touchUi.classList.add('is-touch');
          unlockAudio();
          if (shootId === null && event.changedTouches.length) {
            const t = event.changedTouches[0];
            shootId = t.identifier;
            shootLastX = t.clientX;
            shootLastY = t.clientY;
            shootBtn.classList.add('active');
            setKey(shootCode, true);
          }
        }, { passive: false });
        shootBtn.addEventListener('touchmove', event => {
          if (stopped || shootId === null) return;
          for (const t of event.changedTouches) {
            if (t.identifier === shootId) {
              event.preventDefault();
              const dx = (t.clientX - shootLastX) * 1.45;
              const dy = (t.clientY - shootLastY) * 1.45;
              shootLastX = t.clientX; shootLastY = t.clientY;
              if (dx || dy) { pendingLookDx += dx; pendingLookDy += dy; }
              break;
            }
          }
        }, { passive: false });
        const endShoot = event => {
          for (const t of event.changedTouches) {
            if (t.identifier === shootId) { event.preventDefault(); resetShoot(); break; }
          }
        };
        shootBtn.addEventListener('touchend', endShoot, { passive: false });
        shootBtn.addEventListener('touchcancel', endShoot, { passive: false });
      }
      const jumpBtn = touchUi.querySelector('.gt-jump');
      let jumpId = null;
      if (jumpBtn) {
        jumpBtn.addEventListener('touchstart', event => {
          if (stopped) return;
          event.preventDefault();
          touchUi.classList.add('is-touch');
          unlockAudio();
          if (jumpId === null && event.changedTouches.length) {
            jumpId = event.changedTouches[0].identifier;
            setKey('Space', true);
          }
        }, { passive: false });
        const endJump = event => {
          for (const t of event.changedTouches) {
            if (t.identifier === jumpId) { event.preventDefault(); jumpId = null; setKey('Space', false); break; }
          }
        };
        jumpBtn.addEventListener('touchend', endJump, { passive: false });
        jumpBtn.addEventListener('touchcancel', endJump, { passive: false });
      }
      for (const btn of touchUi.querySelectorAll('[data-gt-cmd]')) {
        const code = btn.getAttribute('data-gt-cmd');
        btn.addEventListener('click', event => {
          event.stopPropagation();
          if (stopped || !code) return;
          unlockAudio();
          worker.postMessage({ type: 'down', code, repeat: false });
          worker.postMessage({ type: 'up', code });
        });
      }
      const fullBtn = touchUi.querySelector('[data-gt-full]');
      if (fullBtn) {
        fullBtn.addEventListener('click', event => {
          event.stopPropagation();
          if (document.fullscreenElement) document.exitFullscreen?.().catch(() => {});
          else document.documentElement.requestFullscreen?.().catch(() => {});
        });
      }
      let lookId = null, lookStartX = 0, lookStartY = 0, lookLastX = 0, lookLastY = 0, lookStartTime = 0, lookMoved = false;
      stage.addEventListener('touchstart', event => {
        if (stopped) return;
        touchUi.classList.add('is-touch');
        if (event.target instanceof Element && event.target.closest('[data-guppie-controls]')) return;
        unlockAudio();
        if (lookId === null && event.changedTouches.length) {
          const t = event.changedTouches[0];
          lookId = t.identifier;
          lookStartX = lookLastX = t.clientX;
          lookStartY = lookLastY = t.clientY;
          lookStartTime = performance.now();
          lookMoved = false;
        }
      }, { passive: true });
      stage.addEventListener('touchmove', event => {
        if (stopped || lookId === null) return;
        for (const t of event.changedTouches) {
          if (t.identifier === lookId) {
            event.preventDefault();
            const dx = t.clientX - lookLastX;
            const dy = t.clientY - lookLastY;
            lookLastX = t.clientX; lookLastY = t.clientY;
            if (Math.hypot(t.clientX - lookStartX, t.clientY - lookStartY) > 8) lookMoved = true;
            if (!is2dFallback() && (dx || dy)) {
              pendingLookDx += dx * 1.45;
              pendingLookDy += dy * 1.45;
            }
            break;
          }
        }
      }, { passive: false });
      const endLook = event => {
        for (const t of event.changedTouches) {
          if (t.identifier === lookId) {
            if (!lookMoved && performance.now() - lookStartTime < 320) {
              const target = activeCanvas();
              const rect = target.getBoundingClientRect();
              if (rect.width > 0 && rect.height > 0) {
                const ux = ((t.clientX - rect.left) / rect.width) * (GAME.size?.[0] || 960);
                const uy = ((t.clientY - rect.top) / rect.height) * (GAME.size?.[1] || 540);
                worker.postMessage({ type: 'ui_click', x: ux, y: uy });
              }
            }
            lookId = null;
            break;
          }
        }
      };
      stage.addEventListener('touchend', endLook, { passive: true });
      stage.addEventListener('touchcancel', () => { lookId = null; }, { passive: true });
      releaseTouchInputs = () => {
        resetStick();
        resetShoot();
        jumpId = null;
        lookId = null;
        for (const code of Array.from(held)) setKey(code, false);
      };
    }
  }
  const suspend = () => {
    if (!stopped) {
      pendingLookDx = 0;
      pendingLookDy = 0;
      releaseTouchInputs();
      sharedInput?.clear();
      worker.postMessage({ type: 'suspend' });
      __RuneGuppieAudio.pauseMusic();
    }
  };
  window.addEventListener('blur', suspend);
  window.addEventListener('focus', () => { if (!stopped && active() && musicPlaying) __RuneGuppieAudio.resumeMusic(); });
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) suspend();
    else if (!stopped && active() && musicPlaying) __RuneGuppieAudio.resumeMusic();
  });
  function advance(now) {
      if (active() && !framePending) {
        framePending = true;
        if (profiling) frameSent = performance.now();
        if (sharedInput) worker.postMessage({ type: 'input', values: sharedInput.sample(1 / GAME.worker.tickRate) });
        const lookDx = pendingLookDx, lookDy = pendingLookDy;
        pendingLookDx = 0;
        pendingLookDy = 0;
        worker.postMessage({ type: 'frame', now, lookDx, lookDy });
      }
  }
  function gpuError(error, id) {
    if (stopped || id !== generation) return;
    if (dispose) { dispose(); dispose = null; }
    canvas.hidden = true;
    fps.hidden = true;
    overlay.hidden = true;
    errorBox.hidden = false;
    status.textContent = String(error && (error.message || error) || 'Unknown GPU error');
    updateButtons();
  }
  async function mountGpu(index = null) {
    const config = index === null ? null : GAME.alternates[index][1];
    renderer = index === null ? 'gpu' : `ascii-${index}`;
    setRendererControls(config?.controls || null);
    const id = ++generation;
    cancelAnimationFrame(fallbackFrame);
    stopAscii();
    if (dispose) { dispose(); dispose = null; }
    fallbackCanvas.hidden = true;
    asciiCanvas.hidden = true;
    canvas.hidden = false;
    fps.hidden = !config && !profiling;
    fps.textContent = 'FPS ---';
    delete canvas.dataset.renderer;
    overlay.hidden = false;
    errorBox.hidden = true;
    updateButtons();
    const previousMount = gpuMount;
    let releaseMount;
    gpuMount = new Promise(resolve => { releaseMount = resolve; });
    try {
      await previousMount;
      if (id !== generation || stopped) return;
      if (!navigator.gpu) throw new Error('Guppie requires WebGPU and a secure context');
      const module = await import(new URL(config ? config.module : MODULE, location.href).href);
      if (id !== generation || stopped) return;
      let written = false;
      // Owned by this GPU mount. A device or renderer switch invalidates all writes.
      let terrain = null;
      let gameMeshesUploaded = false;
      let sceneMeshVertCount = 0;
      let intervalStart = performance.now(), frames = 0, bytes = 0;
      let uiState = null, uiWidth = 0, uiHeight = 0;
      const unmount = await module.mount(canvas, {
        continuous: true,
        linearColor: !config && !!GAME.scene3d,
        onError: error => gpuError(error, id),
        isActive: active,
        beforeFrame({ device, storage, now, delta, growStorage, setDrawCount }) {
          if (stopped || id !== generation) return;
          advance(now);
          if (!latest) return;
          if (dirty || !written) {
            if (!config && GAME.scene3d) {
              const encoded = encodeScene3d(latest, GAME.scene3d);
              if (GAME.scene3d.game_model_vertices_b64 && !gameMeshesUploaded) {
                const gmIndex = GAME.buffers.indexOf('game_meshes');
                if (gmIndex >= 0) {
                  const bin = atob(GAME.scene3d.game_model_vertices_b64);
                  const raw = new Uint8Array(bin.length);
                  for (let i = 0; i < bin.length; i++) raw[i] = bin.charCodeAt(i);
                  device.queue.writeBuffer(storage[gmIndex], 1025 * 16, raw);
                  gameMeshesUploaded = true;
                }
              }
              for (const [name, values] of encoded.writes) {
                const index = GAME.buffers.indexOf(name);
                if (index < 0) throw new Error(`Unknown Guppie buffer ${name}`);
                if (name === 'objects') growStorage(name, encoded.count);
                if (name === 'terrain_data') {
                  if (terrain && terrain.length === values.length &&
                      values.every((word, i) => terrain[i] === word)) continue;
                  growStorage(name, values.length / 4);
                  terrain = values;
                }
                if (profiling) bytes += values.byteLength;
                if (values.length) device.queue.writeBuffer(storage[index], 0, values);
              }
              sceneDrawCount = encoded.count;
              sceneMeshVertCount = encoded.meshTotalVerts || 0;
            } else {
              const writes = encodeWrites(latest, config?.bindings || GAME.bindings);
              for (const [name, offset, values] of writes) {
                const bufferIndex = (config?.buffers || GAME.buffers).indexOf(name);
                if (bufferIndex < 0) throw new Error(`Unknown Guppie buffer ${name}`);
                if (profiling) bytes += values.length * 4;
                device.queue.writeBuffer(storage[bufferIndex], offset, new Float32Array(values));
              }
            }
            dirty = false;
            written = true;
          }
          if (!config && GAME.scene3d) {
            setDrawCount('Models', sceneDrawCount * 36, 1);
            if (GAME.scene3d.game_model_ranges) setDrawCount('GameModels', Math.max(3, sceneMeshVertCount), 1);
            if (GAME.scene3d.enhanced_lighting) setDrawCount('Emission', sceneDrawCount * 36, 1);
          }
          const bounds = canvas.getBoundingClientRect();
          if (latest !== uiState || bounds.width !== uiWidth || bounds.height !== uiHeight) {
            updateUI(latest, bounds.width, bounds.height);
            uiState = latest;
            uiWidth = bounds.width;
            uiHeight = bounds.height;
          }
          if (profiling) {
            frames++;
            const elapsed = performance.now() - intervalStart;
            if (elapsed >= 500) {
              const rate = (frames * 1000 / elapsed).toFixed(1);
              const wait = responses ? (workerMs / responses).toFixed(1) : '—';
              const objects = !config && GAME.scene3d ? ' · ' + sceneDrawCount + ' instances' : '';
              fps.textContent = rate + ' FPS · worker ' + wait + ' ms · ' +
                Math.round(bytes / 1024 / frames) + ' KiB/frame' + objects;
              intervalStart += elapsed;
              frames = bytes = responses = workerMs = 0;
            }
          } else if (config) fps.textContent = `FPS ${!delta ? '---' : delta >= 0.1 ? '<=10' : Math.min(999, Math.round(1 / delta))}`;
          canvas.dataset.renderer = index === null ? 'gpu' : GAME.alternates[index][0];
        },
      });
      if (stopped || id !== generation) unmount(); else dispose = unmount;
    } catch (error) {
      gpuError(error, id);
    } finally {
      releaseMount();
    }
  }
  function mountFallback() {
    generation++;
    renderer = 'fallback';
    if (!GAME.fallback?.camera && document.pointerLockElement) document.exitPointerLock?.();
    setRendererControls(null);
    stopAscii();
    cancelAnimationFrame(fallbackFrame);
    if (dispose) { dispose(); dispose = null; }
    canvas.hidden = true;
    fps.hidden = true;
    asciiCanvas.hidden = true;
    fallbackCanvas.hidden = false;
    overlay.hidden = false;
    errorBox.hidden = true;
    updateButtons();
    const context = fallbackCanvas.getContext('2d');
    if (!context) throw new Error('Canvas 2D is unavailable');
    let last = 0;
    const draw = now => {
      if (stopped || renderer !== 'fallback') return;
      fallbackFrame = requestAnimationFrame(draw);
      if (!active()) { last = 0; return; }
      try {
        advance(now);
        if (latest) {
          const delta = last ? Math.min((now - last) / 1000, 0.1) : 0;
          last = now;
          renderCanvas2D(context, fallbackCanvas, GAME.fallback, latest, now / 1000, delta);
          const bounds = fallbackCanvas.getBoundingClientRect();
          updateUI(latest, bounds.width, bounds.height);
        }
      } catch (error) {
        fail(error);
      }
    };
    fallbackFrame = requestAnimationFrame(draw);
  }
  function mountAscii(index) {
    generation++;
    renderer = `ascii-${index}`;
    setRendererControls(GAME.alternates[index][1].controls || null);
    stopAscii();
    cancelAnimationFrame(fallbackFrame);
    if (dispose) { dispose(); dispose = null; }
    canvas.hidden = true;
    fps.hidden = true;
    fallbackCanvas.hidden = true;
    asciiCanvas.hidden = false;
    overlay.hidden = false;
    errorBox.hidden = true;
    updateButtons();
    const config = GAME.alternates[index][1];
    delete asciiCanvas.dataset.tick;
    let draw;
    let source;
    if (config.kind === 'ascii') {
      asciiCanvas.style.imageRendering = '';
      draw = __RuneAsciiBrowser.renderer(config, asciiCanvas);
      source = `${config.program}
self.onmessage = ({ data }) => {
  try {
    __RuneWeb.invoke('paint', [data.state]);
    const result = JSON.parse(__RuneWeb.snapshot());
    self.postMessage({ drawings: result.state[${JSON.stringify(config.canvas)}], ticks: data.ticks });
  } catch (error) {
    self.postMessage({ error: String(error && (error.stack || error.message) || error) });
  }
};`;
    } else if (config.kind === 'sprite2d') {
      const dpr = Math.min(2, window.devicePixelRatio || 1);
      asciiCanvas.width = Math.round(config.width * dpr);
      asciiCanvas.height = Math.round(config.height * dpr);
      asciiCanvas.style.imageRendering = '';
      const context = asciiCanvas.getContext('2d', { alpha: false });
      if (!context) throw new Error('Alternate renderer requires Canvas 2D');
      let cache = null;
      draw = data => {
        if (!cache && data.spriteConfig) {
          cache = new __RuneSprite2DHost.SpriteCache(data.spriteConfig, dpr);
        }
        if (cache && data.drawList) {
          __RuneSprite2DHost.renderFrame(context, data.drawList, cache, dpr);
        }
        asciiCanvas.dataset.tick = String(data.ticks);
      };
      source = `${config.program}
let sentConfig = false;
self.onmessage = ({ data }) => {
  try {
    const game = __RuneSprite2D;
    game.invoke('paint', [data.state]);
    game.ticks = data.ticks;
    const drawList = game.frame();
    const msg = { drawList, ticks: data.ticks };
    if (!sentConfig) {
      msg.spriteConfig = game.config;
      sentConfig = true;
    }
    self.postMessage(msg);
  } catch (error) {
    self.postMessage({ error: String(error && (error.stack || error.message) || error) });
  }
};`;
    } else {
      asciiCanvas.width = config.width;
      asciiCanvas.height = config.height;
      asciiCanvas.style.imageRendering = 'pixelated';
      const context = asciiCanvas.getContext('2d', { alpha: false });
      if (!context) throw new Error('Alternate renderer requires Canvas 2D');
      draw = data => {
        context.putImageData(new ImageData(new Uint8ClampedArray(data.pixels), config.width, config.height), 0, 0);
        asciiCanvas.dataset.tick = String(data.ticks);
      };
      source = `${config.program}
self.onmessage = ({ data }) => {
  try {
    const game = ${config.kind === 'pixel' ? '__RunePixel' : '__RunePixel3D'};
    game.invoke('paint', [data.state]);
    game.ticks = data.ticks;
    const pixels = game.frame().buffer.slice(0);
    self.postMessage({ pixels, ticks: data.ticks }, [pixels]);
  } catch (error) {
    self.postMessage({ error: String(error && (error.stack || error.message) || error) });
  }
};`;
    }
    if (config.runtime) {
      source = `importScripts(${JSON.stringify(new URL(config.runtime, location.href).href)});\n${source}`;
    }
    const url = URL.createObjectURL(new Blob([source], { type: 'text/javascript' }));
    try { asciiWorker = new Worker(url); } finally { URL.revokeObjectURL(url); }
    const current = asciiWorker;
    let pending = false;
    let last = 0;
    let ticks = 0;
    current.onerror = event => { if (asciiWorker === current) fail(new Error(event.message)); };
    current.onmessageerror = () => { if (asciiWorker === current) fail(new Error('Invalid alternate renderer message')); };
    current.onmessage = ({ data }) => {
      if (asciiWorker !== current) return;
      clearTimeout(asciiDeadline);
      pending = false;
      try {
        if (data.error) throw new Error(data.error);
        draw(data);
      } catch (error) { fail(error); }
    };
    const frame = now => {
      if (stopped || asciiWorker !== current) return;
      fallbackFrame = requestAnimationFrame(frame);
      if (!active()) { last = 0; return; }
      try {
        advance(now);
        if (!latest) return;
        if (!pending && (!last || now - last >= 1000 / config.fps)) {
          last = now;
          pending = true;
          current.postMessage({ state: latest, ticks: ticks++ });
          asciiDeadline = setTimeout(() => {
            if (asciiWorker === current) fail(new Error('Alternate renderer timed out'));
          }, 2000);
        }
        const bounds = asciiCanvas.getBoundingClientRect();
        updateUI(latest, bounds.width, bounds.height);
      } catch (error) { fail(error); }
    };
    fallbackFrame = requestAnimationFrame(frame);
  }
  if (switchButton) switchButton.addEventListener('click', () => {
    toggleFallback();
    switchButton.blur();
  });
  alternateButtons.forEach((button, index) => button.addEventListener('click', () => {
    toggleAlternate(index);
    button.blur();
  }));
  await mountGpu();
}

start().catch(fail);

import { mountControls } from '../input/browser';
import { beginGameLoading, markGameReady } from '../game_ready';
import { PixelEngine, type PixelConfig, type Input } from './engine';
import { unlockAudio } from '../audio';
import type { RuneWebConfig } from '../types';
let settings: PixelConfig;
export function configure(config: PixelConfig): void { settings = config; }
export function boot(options: RuneWebConfig): PixelEngine {
  beginGameLoading();
  const game = new PixelEngine(settings, options);
  Object.assign(globalThis, { __RunePixel: game });
  if (typeof document !== 'undefined') {
    let active: HTMLCanvasElement | null = null;
    let dispose: (() => void) | undefined;
    const attach = () => {
      const canvas = document.querySelector<HTMLCanvasElement>('canvas[data-rune-pixel]');
      if (canvas === active) return;
      dispose?.(); active = canvas;
      dispose = canvas ? mount(game, canvas) : undefined;
    };
    attach();
    // Rune-Web may replace a page after navigation or a shell state change.
    const observer = new MutationObserver(attach);
    observer.observe(document.documentElement, { childList: true, subtree: true });
    window.addEventListener('pagehide', () => { observer.disconnect(); dispose?.(); }, { once: true });
  }
  return game;
}

export function mount(game: PixelEngine, canvas: HTMLCanvasElement): () => void {
  const { width, height, tickRate } = game.config;
  const keys = game.config.keys || { ArrowLeft:'left',ArrowRight:'right',KeyA:'left',KeyD:'right',Space:'smash' };
  canvas.width = width; canvas.height = height;
  const context = canvas.getContext('2d', { alpha: false });
  if (!context) throw new Error('This game needs Canvas 2D support');
  context.imageSmoothingEnabled = false;
  const image = new ImageData(new Uint8ClampedArray(game.buffer.buffer as ArrayBuffer), width, height);
  let input: Input = {}, previous = 0, accumulator = 0, stopped = false, frameId = 0;
  let ready = false;
  const abort = new AbortController();
  const listen = (element: EventTarget, name: string, callback: EventListener) => element.addEventListener(name, callback, { signal: abort.signal });
  const pending = new Set<string>();
  let mapped: ReturnType<typeof mountControls> | undefined;
  const clear = () => { input = {}; pending.clear(); mapped?.clear(); };
  const pause = () => { if(game.app.state.status !== 'playing') return; unlockAudio(); game.paused = !game.paused; clear(); previous = 0; accumulator = 0; };
  const start = () => { if (game.menuLockTicks > 0) return; unlockAudio(); clear(); game.activate('start'); previous = 0; accumulator = 0; canvas.focus(); };
  const mute = () => { canvas.focus(); game.muted = !game.muted; unlockAudio(); };
  const surfaceElement = () => canvas.closest<HTMLElement>('.game-surface') || canvas;
  const docFs = document as Document & {
    webkitFullscreenElement?: Element;
    webkitExitFullscreen?: () => Promise<void> | void;
  };
  const notifyParent = (value: boolean) => {
    if (window.parent !== window) window.parent.postMessage({ type: 'toggle_fullscreen', is_fullscreen: value }, '*');
  };
  const setExpanded = (surface: HTMLElement, value: boolean) => {
    const had = !!surface.classList?.contains('rune-pixel-expanded');
    surface.classList?.toggle('rune-pixel-expanded', value);
    document.documentElement?.classList?.toggle('rune-pixel-expanded-page', value);
    if (had !== value) notifyParent(value);
    resize();
    if (value) requestAnimationFrame(resize);
  };
  const isExpanded = () => !!(docFs.fullscreenElement || docFs.webkitFullscreenElement) || !!surfaceElement().classList?.contains('rune-pixel-expanded');
  const fullscreen = () => {
    unlockAudio();
    const surface = surfaceElement() as HTMLElement & { webkitRequestFullscreen?: () => Promise<void> | void };
    if (docFs.fullscreenElement) {
      docFs.exitFullscreen?.().catch(() => {});
      return;
    }
    if (docFs.webkitFullscreenElement) {
      Promise.resolve(docFs.webkitExitFullscreen?.()).catch(() => {});
      return;
    }
    if (surface.classList?.contains('rune-pixel-expanded')) {
      setExpanded(surface, false);
      return;
    }
    if (surface.requestFullscreen) {
      surface.requestFullscreen().catch(() => {
        setExpanded(surface, true);
      });
    } else if (surface.webkitRequestFullscreen) {
      Promise.resolve(surface.webkitRequestFullscreen()).catch(() => {
        setExpanded(surface, true);
      });
    } else {
      setExpanded(surface, true);
    }
  };
  listen(document, 'keydown', ((event: KeyboardEvent) => {
    if (event.code !== 'Escape' || event.repeat) return;
    const surface = surfaceElement();
    if (!surface.classList.contains('rune-pixel-expanded')) return;
    event.preventDefault();
    event.stopPropagation();
    setExpanded(surface, false);
  }) as EventListener);
  mapped = game.controls ? mountControls(canvas, game.controls, {
    state: () => game.app.state,
    playing: () => game.app.state.status === 'playing', paused: () => game.paused,
    resume: () => { clear(); game.paused = false; }, advance: start,
    fullscreen, expanded: isExpanded, interact: unlockAudio, menuKey: code => game.key(code),
  }) : undefined;
  listen(canvas, 'keydown', ((event: KeyboardEvent) => {
    if (mapped) return;
    unlockAudio();
    if (!event.repeat && game.key(event.code)) { event.preventDefault(); clear(); return; }
    if (keys[event.code] || ['Enter','KeyP','KeyF','KeyM'].includes(event.code)) event.preventDefault();
    if (keys[event.code]) { input[keys[event.code]] = true; pending.add(keys[event.code]); }
    if (!event.repeat && event.code === 'Enter' && game.app.state.status !== 'playing') start();
    if (!event.repeat && event.code === 'KeyP') pause();
    if (!event.repeat && event.code === 'KeyF') fullscreen();
    if (!event.repeat && event.code === 'KeyM') mute();
  }) as EventListener);
  listen(canvas,'pointerdown',((event:PointerEvent) => {
    unlockAudio(); canvas.focus();
    const rect=canvas.getBoundingClientRect();
    game.click((event.clientX-rect.left)*width/rect.width,(event.clientY-rect.top)*height/rect.height);
    if (!mapped || game.app.state.status !== 'playing') clear();
  }) as EventListener);
  for (const button of Array.from(document.querySelectorAll<HTMLElement>('[data-pixel-action]'))) {
    listen(button,'click',() => { unlockAudio(); game.activate(button.dataset.pixelAction!); clear(); canvas.focus(); });
  }
  listen(canvas, 'keyup', ((event: KeyboardEvent) => {
    if (mapped) return;
    if (keys[event.code]) input[keys[event.code]] = false;
  }) as EventListener);
  listen(canvas, 'blur', ((event: FocusEvent) => {
    clear();
    const next = event.relatedTarget;
    if (!(next instanceof Element)) return;
    if (next.closest('[data-pixel-pause],[data-pixel-start],[data-pixel-fullscreen],[data-pixel-input],[data-pixel-mute],[data-pixel-action],[data-pixel-menu],[data-control-touch],.rune-control-touch')) return;
    if (game.app.state.status === 'playing') game.paused = true;
  }) as EventListener);
  listen(window, 'blur', () => { game.flushSave(); clear(); game.paused = true; });
  listen(window, 'focus', () => { if(game.app.state.status !== 'playing') game.paused = false; });
  listen(document, 'visibilitychange', () => { if (document.hidden) { game.flushSave(); clear(); game.paused = true; } previous = 0; accumulator = 0; });
  let inputButtonId = 0;
  for (const button of Array.from(document.querySelectorAll<HTMLButtonElement>('[data-pixel-input]'))) {
    const key = button.dataset.pixelInput!;
    const source = `dom:${inputButtonId++}`;
    listen(button, 'pointerdown', ((event: PointerEvent) => { event.preventDefault(); canvas.focus(); game.paused = false; button.setPointerCapture(event.pointerId); if (game.controls) game.controls.event({ device: 'virtual', code: key, source, input: key, value: true }); else { input[key] = true; pending.add(key); } }) as EventListener);
    for (const event of ['pointerup','lostpointercapture']) listen(button,event,() => { if (game.controls) game.controls.event({ device: 'virtual', code: key, source, input: key, value: false }); else input[key] = false; });
    listen(button,'pointercancel',() => { if (game.controls) game.controls.event({ device: 'virtual', code: key, source, input: key, value: false, cancel: true }); else { input[key] = false; pending.delete(key); } });
  }
  for (const button of Array.from(document.querySelectorAll('[data-pixel-start]'))) listen(button,'click',start);
  for (const button of Array.from(document.querySelectorAll('[data-pixel-pause]'))) listen(button,'click',() => { canvas.focus(); pause(); });
  for (const button of Array.from(document.querySelectorAll('[data-pixel-mute]'))) listen(button,'click',mute);
  for (const button of Array.from(document.querySelectorAll('[data-pixel-fullscreen]'))) listen(button,'click',fullscreen);
  const resize = () => {
    const surface = canvas.parentElement;
    if (!surface) return;
    const style = getComputedStyle(surface);
    const available = surface.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
    const full = isExpanded();
    const displayWidth = full
      ? Math.min(available, innerHeight * width / height)
      : Math.min(available, width * Math.max(1, Math.floor(available / width)));
    canvas.style.width = displayWidth + 'px';
    canvas.style.height = displayWidth * height / width + 'px';
  };
  const observer = new ResizeObserver(resize);
  if (canvas.parentElement) observer.observe(canvas.parentElement);
  listen(document, 'fullscreenchange', resize);
  resize();
  const announce = document.querySelector<HTMLElement>('[data-pixel-status]');
  const initialStatus = announce?.textContent?.trim() || '';
  let lastStatus = '', lastMenu = '';
  const menuHost = document.querySelector<HTMLElement>('[data-pixel-menu]');
  const frame = (now: number) => {
    if (stopped) return;
    if (previous) accumulator += Math.min(now - previous, 1000 / tickRate * 5);
    previous = now;
    while (accumulator >= 1000 / tickRate) {
      const controls = { ...input, ...mapped?.sample(1 / tickRate) };
      for (const key of pending) controls[key] = true;
      pending.clear();
      game.step(controls); accumulator -= 1000 / tickRate;
    }
    mapped?.update();
    game.frame(); context.putImageData(image, 0, 0);
    if (!ready) { ready = true; markGameReady(); }
    const state = game.app.state;
    const menu = game.config.menu ? state[game.config.menu] as any : null;
    const menuJson = JSON.stringify(menu);
    if(menuHost && menuJson !== lastMenu) {
      const focusKey = menuHost.contains(document.activeElement) ? (document.activeElement as HTMLElement)?.dataset.menuKey : undefined;
      menuHost.replaceChildren(); menuHost.hidden = !menu;
      if(menu) {
        const label=document.createElement('span'); label.textContent=menu.subtitle; menuHost.append(label);
        for(const item of [...(menu.cards || []),...(menu.buttons || [])]) {
          const button=document.createElement('button');
          button.dataset.menuKey=JSON.stringify([item.action,item.args || []]);
          button.textContent=item.label || item.name + ': ' + item.detail + (item.caption ? ' — '+item.caption : '');
          button.onclick = () => { if (game.menuLockTicks > 0) return; unlockAudio(); game.activate(item.action,item.args || []); clear(); if(!game.config.menu || !game.app.state[game.config.menu]) canvas.focus(); };
          menuHost.append(button);
        }
        if(menu.note) { const note=document.createElement('span'); note.textContent=menu.note; menuHost.append(note); }
        if(focusKey) { const buttons=Array.from(menuHost.querySelectorAll('button')); (buttons.find(b=>b.dataset.menuKey===focusKey) || buttons[buttons.length-1])?.focus(); }
      }
      lastMenu=menuJson;
    }
    const hudTitle = game.config.hud?.title || 'Game';
    const hudMessageField = game.config.hud?.message;
    const hudMessage = hudMessageField && state[hudMessageField] ? String(state[hudMessageField]) : '';
    const status = game.paused
      ? 'Paused — press P to resume'
      : state.status === 'won'
        ? (game.config.overlays?.won ? `${game.config.overlays.won} — coins earned! Continue or visit the shop.` : 'Stage cleared! Coins earned — continue or visit the shop.')
        : state.status === 'gameover'
          ? (game.config.overlays?.gameover ? `${game.config.overlays.gameover} — try another run!` : 'Run over — try again!')
          : state.status === 'store'
            ? `${hudTitle} shop — arrows to browse, Enter to buy or equip. Coins ${(state.profile as any)?.coins ?? 0}`
            : state.status === 'ready'
              ? (initialStatus || game.config.overlays?.ready || 'Ready to play.')
              : (hudMessage || `${hudTitle} — in play.`);
    if (announce && status !== lastStatus) { announce.textContent = status; lastStatus = status; }
    for (const button of Array.from(document.querySelectorAll('[data-pixel-pause]'))) { const label = game.paused ? 'Resume' : 'Pause'; if (button.textContent !== label) button.textContent = label; button.setAttribute('aria-pressed',String(game.paused)); }
    for (const button of Array.from(document.querySelectorAll('[data-pixel-mute]'))) {
      const label = game.muted ? 'Sound off' : 'Sound on';
      if (button.textContent !== label) button.textContent = label;
      button.setAttribute('aria-pressed',String(game.muted));
    }
    for (const button of Array.from(document.querySelectorAll<HTMLButtonElement>('[data-pixel-pause]'))) button.disabled = state.status !== 'playing';
    const combat=state as Record<string,any>;
    for(const button of Array.from(document.querySelectorAll<HTMLButtonElement>('[data-pixel-input="special"]'))) {
      button.disabled=state.status !== 'playing' || !!combat.defending || combat.energy < combat.special_cost || combat.special_cooldown > 0;
      button.title=String(combat.special_name || 'Special')+' — '+String(combat.special_cost || 0)+' energy (X)';
    }
    for(const button of Array.from(document.querySelectorAll<HTMLButtonElement>('[data-pixel-input="defend"]'))) button.setAttribute('aria-pressed',String(!!combat.defending));
    const energyMeter=document.querySelector<HTMLElement>('[data-pixel-energy]');
    if(energyMeter) energyMeter.textContent=combat.special_name ? String(combat.special_name)+' · '+Math.floor(combat.energy || 0)+'/100 energy · costs '+String(combat.special_cost || 0) : '';
    const saveNotice=document.querySelector<HTMLElement>('[data-pixel-save]');
    if(saveNotice) saveNotice.textContent = game.saveStatus === 'saved' ? 'Progress saved on this device' : game.saveStatus === 'recovered' ? 'Save could not be read. A fresh profile was created.' : 'Progress lasts for this session only - storage unavailable';
    frameId = requestAnimationFrame(frame);
  };
  frame(performance.now());
  const dispose = () => {
    const surface = surfaceElement();
    if (surface.classList?.contains('rune-pixel-expanded')) setExpanded(surface, false);
    game.flushSave(); stopped = true; game.paused = true; cancelAnimationFrame(frameId); mapped?.dispose(); abort.abort(); observer.disconnect(); clear();
  };
  listen(window,'pagehide',dispose);
  return dispose;
}

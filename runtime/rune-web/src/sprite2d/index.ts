import { mountControls } from '../input/browser';
import { beginGameLoading, markGameReady } from '../game_ready';
import { unlockAudio } from '../audio';
import type { RuneWebConfig } from '../types';
import { Sprite2DEngine } from './engine';
import { SpriteCache, renderFrame } from './canvas';
import type { Input, Sprite2DConfig } from './types';

Object.assign(globalThis, { __RuneSprite2DHost: { renderFrame, SpriteCache } });

let settings: Sprite2DConfig;
export function configure(config: Sprite2DConfig): void {
  settings = config;
}

export function boot(options: RuneWebConfig): Sprite2DEngine {
  beginGameLoading();
  const game = new Sprite2DEngine(settings, options);
  Object.assign(globalThis, { __RuneSprite2D: game });
  if (typeof document !== 'undefined') {
    let active: HTMLCanvasElement | null = null;
    let dispose: (() => void) | undefined;
    const attach = () => {
      const canvas = document.querySelector<HTMLCanvasElement>('canvas[data-rune-sprite2d]');
      if (canvas === active) return;
      dispose?.();
      active = canvas;
      dispose = canvas ? mount(game, canvas) : undefined;
    };
    attach();
    const observer = new MutationObserver(attach);
    observer.observe(document.documentElement, { childList: true, subtree: true });
    window.addEventListener(
      'pagehide',
      () => {
        observer.disconnect();
        dispose?.();
      },
      { once: true },
    );
  }
  return game;
}

export function mount(game: Sprite2DEngine, canvas: HTMLCanvasElement): () => void {
  const { width, height, tickRate } = game.config;
  const keys = game.config.keys || {
    ArrowLeft: 'left',
    ArrowRight: 'right',
    ArrowUp: 'up',
    ArrowDown: 'down',
    KeyA: 'left',
    KeyD: 'right',
    KeyW: 'up',
    KeyS: 'down',
    Space: 'fire',
  };

  const dpr = Math.min(2, window.devicePixelRatio || 1);
  canvas.width = Math.round(width * dpr);
  canvas.height = Math.round(height * dpr);
  const ctx = canvas.getContext('2d', { alpha: false });
  if (!ctx) throw new Error('This game needs Canvas 2D support');

  const cache = new SpriteCache(game.config, dpr);
  const detachCache = game.attachSpriteCache(cache);
  let input: Input = {};
  let previous = 0;
  let accumulator = 0;
  let stopped = false;
  let frameId = 0;
  let ready = false;
  const abort = new AbortController();
  const listen = (target: EventTarget, name: string, cb: EventListener) =>
    target.addEventListener(name, cb, { signal: abort.signal });
  const pending = new Set<string>();
  let mapped: ReturnType<typeof mountControls> | undefined;

  const clear = () => {
    input = {};
    pending.clear();
    mapped?.clear();
  };
  const pause = () => {
    if (game.app.state.status !== 'playing') return;
    unlockAudio();
    game.paused = !game.paused;
    clear();
    previous = 0;
    accumulator = 0;
  };
  const start = (force = false) => {
    unlockAudio();
    clear();
    game.start(force);
    previous = 0;
    accumulator = 0;
    canvas.focus();
  };
  const mute = () => {
    canvas.focus();
    game.muted = !game.muted;
    unlockAudio();
  };
  const surfaceElement = () => canvas.closest<HTMLElement>('.stage') || canvas;
  const docFs = document as Document & {
    webkitFullscreenElement?: Element;
    webkitExitFullscreen?: () => Promise<void> | void;
  };
  const notifyParent = (value: boolean) => {
    if (window.parent !== window) window.parent.postMessage({ type: 'toggle_fullscreen', is_fullscreen: value }, '*');
  };
  const setExpanded = (surface: HTMLElement, value: boolean) => {
    const had = !!surface.classList?.contains('rune-sprite2d-expanded');
    surface.classList?.toggle('rune-sprite2d-expanded', value);
    document.documentElement?.classList?.toggle('rune-sprite2d-expanded-page', value);
    if (had !== value) notifyParent(value);
    resize();
    if (value) requestAnimationFrame(resize);
  };
  const isExpanded = () => !!(docFs.fullscreenElement || docFs.webkitFullscreenElement) || !!surfaceElement().classList?.contains('rune-sprite2d-expanded');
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
    if (surface.classList.contains('rune-sprite2d-expanded')) {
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
    if (!surface.classList.contains('rune-sprite2d-expanded')) return;
    event.preventDefault();
    event.stopPropagation();
    setExpanded(surface, false);
  }) as EventListener);

  mapped = game.controls
    ? mountControls(canvas, game.controls, {
        state: () => game.app.state,
        playing: () => game.app.state.status === 'playing' && !game.inCutscene,
        paused: () => game.paused,
        resume: () => {
          clear();
          game.paused = false;
        },
        advance: () => {
          if (game.inCutscene) {
            unlockAudio();
            game.advanceCutscene();
          } else {
            start();
          }
        },
        fullscreen,
        expanded: isExpanded,
        interact: unlockAudio,
        menuKey: (code) => game.key(code),
      })
    : undefined;

  listen(canvas, 'keydown', ((event: KeyboardEvent) => {
    // When @Controls is mounted, mountControls owns all keyboard routing to avoid double-firing.
    if (mapped) return;
    unlockAudio();
    if (game.inCutscene) {
      if (!event.repeat && game.key(event.code)) {
        event.preventDefault();
        clear();
      }
      return;
    }
    if (!event.repeat && game.key(event.code)) {
      event.preventDefault();
      clear();
      return;
    }
    if (keys[event.code] || ['Enter', 'KeyP', 'KeyF', 'KeyM'].includes(event.code)) {
      event.preventDefault();
    }
    if (keys[event.code]) {
      input[keys[event.code]] = true;
      pending.add(keys[event.code]);
    }
    if (!event.repeat && event.code === 'Enter') start();
    if (!event.repeat && event.code === 'KeyP') pause();
    if (!event.repeat && event.code === 'KeyF') fullscreen();
    if (!event.repeat && event.code === 'KeyM') mute();
  }) as EventListener);

  listen(canvas, 'keyup', ((event: KeyboardEvent) => {
    if (mapped) return;
    if (keys[event.code]) input[keys[event.code]] = false;
  }) as EventListener);

  listen(canvas, 'pointerdown', ((event: PointerEvent) => {
    unlockAudio();
    canvas.focus();
    const rect = canvas.getBoundingClientRect();
    const lx = ((event.clientX - rect.left) * width) / Math.max(1, rect.width);
    const ly = ((event.clientY - rect.top) * height) / Math.max(1, rect.height);
    if (game.click(lx, ly)) {
      clear();
      previous = 0;
      accumulator = 0;
    }
  }) as EventListener);

  let touchButtonId = 0;
  const menuKeys: Record<string, string> = {
    left: 'ArrowLeft', right: 'ArrowRight', up: 'ArrowUp', down: 'ArrowDown',
    fire: 'Enter', roll: 'KeyE', power: 'KeyE',
  };
  for (const button of Array.from(document.querySelectorAll<HTMLButtonElement>('[data-sprite2d-input]'))) {
    const action = button.dataset.sprite2dInput!;
    const source = `dom:${touchButtonId++}`;
    listen(button, 'pointerdown', ((event: PointerEvent) => {
      event.preventDefault();
      unlockAudio();
      canvas.focus();
      if (game.inCutscene) {
        game.advanceCutscene();
        return;
      }
      if (game.app.state.status === 'map' && menuKeys[action] && game.key(menuKeys[action])) {
        clear();
        previous = 0;
        accumulator = 0;
        return;
      }
      if (game.app.state.status !== 'playing') {
        start();
        return;
      }
      game.paused = false;
      button.setPointerCapture(event.pointerId);
      button.setAttribute('aria-pressed', 'true');
      if (game.controls) {
        game.controls.event({ device: 'virtual', code: action, source, input: action, value: true });
      } else {
        input[action] = true;
        pending.add(action);
      }
    }) as EventListener);
    const release = () => {
      button.setAttribute('aria-pressed', 'false');
      if (game.controls) {
        game.controls.event({ device: 'virtual', code: action, source, input: action, value: false });
      } else {
        input[action] = false;
      }
    };
    listen(button, 'pointerup', release);
    listen(button, 'lostpointercapture', release);
    listen(button, 'pointercancel', () => {
      button.setAttribute('aria-pressed', 'false');
      if (game.controls) {
        game.controls.event({ device: 'virtual', code: action, source, input: action, value: false, cancel: true });
      } else {
        input[action] = false;
        pending.delete(action);
      }
    });
  }

  listen(window, 'blur', () => {
    game.flushSave();
    clear();
    if (game.app.state.status === 'playing') game.paused = true;
  });
  listen(document, 'visibilitychange', () => {
    if (document.hidden && game.app.state.status === 'playing') {
      game.flushSave();
      clear();
      game.paused = true;
    }
    previous = 0;
    accumulator = 0;
  });

  for (const btn of Array.from(document.querySelectorAll('[data-sprite2d-start]'))) {
    listen(btn, 'click', () => start(true));
  }
  for (const btn of Array.from(document.querySelectorAll<HTMLElement>('[data-sprite2d-action]'))) {
    listen(btn, 'click', () => {
      unlockAudio();
      game.activate(btn.dataset.sprite2dAction!);
      clear();
      previous = 0;
      accumulator = 0;
      canvas.focus();
    });
  }
  for (const btn of Array.from(document.querySelectorAll('[data-sprite2d-pause]'))) {
    listen(btn, 'click', () => {
      canvas.focus();
      pause();
    });
  }
  for (const btn of Array.from(document.querySelectorAll('[data-sprite2d-mute]'))) {
    listen(btn, 'click', mute);
  }
  for (const btn of Array.from(document.querySelectorAll('[data-sprite2d-fullscreen]'))) {
    listen(btn, 'click', fullscreen);
  }

  const resize = () => {
    const surface = canvas.parentElement;
    if (!surface) return;
    const style = getComputedStyle(surface);
    const availW = surface.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
    const full = isExpanded();
    const availH = full ? window.innerHeight : Math.min(window.innerHeight * 0.78, availW * (height / width));
    const scale = Math.min(availW / width, availH / height);
    canvas.style.width = `${Math.max(1, Math.floor(width * scale))}px`;
    canvas.style.height = `${Math.max(1, Math.floor(height * scale))}px`;
  };
  const observer = new ResizeObserver(resize);
  if (canvas.parentElement) observer.observe(canvas.parentElement);
  listen(document, 'fullscreenchange', resize);
  resize();

  const statusEl = document.querySelector<HTMLElement>('[data-sprite2d-status]');
  let lastStatus = '';

  const loop = (now: number) => {
    if (stopped) return;
    const stepMs = 1000 / tickRate;
    if (previous) accumulator += Math.min(now - previous, stepMs * 2);
    previous = now;
    let steps = 0;
    while (accumulator >= stepMs && steps < 2) {
      const controls = { ...input, ...mapped?.sample(1 / tickRate) };
      for (const k of pending) controls[k] = true;
      pending.clear();
      game.step(controls);
      accumulator -= stepMs;
      steps++;
    }
    if (accumulator > stepMs * 2) accumulator = 0;
    mapped?.update();
    const drawList = game.frame();
    renderFrame(ctx, drawList, cache, dpr);
    if (!ready) {
      ready = true;
      markGameReady();
    }

    const state = game.app.state as Record<string, any>;
    const statusText = game.paused
      ? 'Paused — press P or tap to resume'
      : game.inCutscene
        ? 'Briefing — tap or press Enter/Space to continue (Esc to skip)'
        : state.status === 'map'
          ? 'Star Chart — tap a glowing sector or use Arrows + Enter to deploy'
          : state.status === 'playing'
            ? `Playing · Score ${state.score ?? 0}`
            : state.status === 'gameover'
              ? `Game Over · Score ${state.score ?? 0} — tap or press Enter for Title`
              : state.status === 'won'
                ? `Mission Clear · Score ${state.score ?? 0} — tap or press Enter for Title`
                : 'Ready — tap screen or press Enter to launch';
    if (statusEl && statusText !== lastStatus) {
      statusEl.textContent = statusText;
      lastStatus = statusText;
    }
    for (const btn of Array.from(document.querySelectorAll('[data-sprite2d-pause]'))) {
      const label = game.paused ? 'Resume' : 'Pause';
      if (btn.textContent !== label) btn.textContent = label;
      btn.setAttribute('aria-pressed', String(game.paused));
    }
    for (const btn of Array.from(document.querySelectorAll('[data-sprite2d-mute]'))) {
      const label = game.muted ? 'Sound off' : 'Sound on';
      if (btn.textContent !== label) btn.textContent = label;
      btn.setAttribute('aria-pressed', String(game.muted));
    }
    frameId = requestAnimationFrame(loop);
  };
  frameId = requestAnimationFrame(loop);

  const dispose = () => {
    const surface = surfaceElement();
    if (surface.classList?.contains('rune-sprite2d-expanded')) setExpanded(surface, false);
    game.flushSave();
    stopped = true;
    game.paused = true;
    detachCache();
    cancelAnimationFrame(frameId);
    mapped?.dispose();
    abort.abort();
    observer.disconnect();
    clear();
  };
  listen(window, 'pagehide', dispose);
  return dispose;
}

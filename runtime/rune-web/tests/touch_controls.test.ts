import { afterEach, describe, expect, it, vi } from 'vitest';
import { GameControls } from '../src/input/game';
import { renderTouchIcon } from '../src/input/icons';
import { mountControlTouch } from '../src/input/touch';
import type { ControlsProfile } from '../src/input/types';

class FakeElement extends EventTarget {
  tagName: string;
  type = '';
  className = '';
  hidden = false;
  textContent: string | null = '';
  innerHTML = '';
  dataset: Record<string, string> = {};
  style: Record<string, string> & { setProperty(k: string, v: string): void } = Object.assign(
    {} as Record<string, string>,
    { setProperty(this: Record<string, string>, k: string, v: string) { this[k] = v; } },
  );
  children: FakeElement[] = [];
  parentElement: FakeElement | null = null;
  clientLeft = 0;
  clientTop = 0;
  private attrs = new Map<string, string>();
  private classes = new Set<string>();
  classList = {
    add: (...names: string[]) => { for (const n of names) this.classes.add(n); this.className = [...this.classes].join(' '); },
    remove: (...names: string[]) => { for (const n of names) this.classes.delete(n); this.className = [...this.classes].join(' '); },
    contains: (name: string) => this.classes.has(name),
  };
  constructor(tag: string) { super(); this.tagName = tag.toUpperCase(); }
  append(...nodes: FakeElement[]) {
    for (const node of nodes) {
      node.parentElement = this;
      this.children.push(node);
    }
  }
  remove() {
    if (!this.parentElement) return;
    this.parentElement.children = this.parentElement.children.filter(c => c !== this);
    this.parentElement = null;
  }
  setAttribute(name: string, value: string) { this.attrs.set(name, value); }
  getAttribute(name: string) { return this.attrs.get(name) ?? null; }
  focus() {}
  setPointerCapture() {}
  releasePointerCapture() {}
  getBoundingClientRect() {
    const w = parseFloat(this.style.width) || 384;
    const h = parseFloat(this.style.height) || 216;
    return { left: 0, top: 0, width: w, height: h, right: w, bottom: h };
  }
  querySelectorAll(selector: string): FakeElement[] {
    const results: FakeElement[] = [];
    const walk = (el: FakeElement) => {
      for (const child of el.children) {
        if (selector === 'button' && child.tagName === 'BUTTON') results.push(child);
        walk(child);
      }
    };
    walk(this);
    return results;
  }
}

function setupDom() {
  const head = new FakeElement('head');
  const surface = new FakeElement('div');
  const canvas = new FakeElement('canvas');
  surface.append(canvas);
  const doc = Object.assign(new EventTarget(), {
    head,
    createElement: (tag: string) => new FakeElement(tag),
  });
  vi.stubGlobal('document', doc);
  vi.stubGlobal('getComputedStyle', () => ({ position: 'relative' }));
  vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
  vi.stubGlobal('innerWidth', 844);
  vi.stubGlobal('innerHeight', 390);
  return { doc, surface, canvas };
}

describe('reusable touch control and icon framework', () => {
  afterEach(() => vi.unstubAllGlobals());

  it('renders small translucent icon badges inside generous transparent hit areas', () => {
    const { surface, canvas } = setupDom();
    const profile: ControlsProfile = {
      version: 1,
      name: 'compact_test',
      keys: {},
      commands: {},
      mouse: {},
      gamepad: {},
      touch: {
        style: 'compact',
        opacity: 0.5,
        joystick: { left: 'left', right: 'right', hit_size: 112, icon_size: 52, offset: [6, 6] },
        buttons: [
          { id: 'smash', input: 'smash', icon: 'fist', aria_label: 'Smash', hit_size: 68, icon_size: 34, offset: [6, 6] },
          { id: 'pause', command: 'host.pause', icon: 'pause', anchor: 'top-right', hit_size: 52, icon_size: 26, offset: [4, 4] },
        ],
      },
    };
    const game = { paused: false, muted: false, app: { state: {} }, start() {}, invoke() {} };
    const controls = new GameControls(profile, game);
    const mounted = mountControlTouch(canvas as unknown as HTMLCanvasElement, controls, profile.touch!, {
      playing: () => true,
      paused: () => game.paused,
      resume: () => { game.paused = false; },
      advance() {},
      interact() {},
      fullscreen() {},
    });

    try {
      const buttons = surface.querySelectorAll('button');
      const stick = buttons.find(b => b.dataset.controlTouch === 'joystick')!;
      const smash = buttons.find(b => b.dataset.controlTouch === 'smash')!;
      const pause = buttons.find(b => b.dataset.controlTouch === 'pause')!;

      // Oversized transparent hit areas vs small translucent visuals.
      expect(stick.classList.contains('control-compact')).toBe(true);
      expect(stick.style.width).toBe('112px');
      expect(stick.children[0].className).toBe('control-stick-ring');
      expect(stick.children[0].style.width).toBe('52px');

      expect(smash.classList.contains('control-compact')).toBe(true);
      expect(smash.style.width).toBe('68px');
      expect(smash.children[0].className).toBe('control-badge');
      expect(smash.children[0].style.width).toBe('34px');
      expect(smash.children[0].innerHTML).toBe(renderTouchIcon('fist'));

      // Pressing sets active state and emits gameplay input.
      smash.dispatchEvent(Object.assign(new Event('pointerdown'), { pointerId: 1, pointerType: 'touch', clientX: 20, clientY: 20 }));
      expect(smash.dataset.active).toBe('true');
      expect(controls.sample(1 / 30).smash).toBe(true);

      // Pause icon swaps to play icon when paused without overflowing with text.
      game.paused = true;
      mounted.update();
      expect(pause.children[0].innerHTML).toBe(renderTouchIcon('play'));
      expect(pause.getAttribute('aria-label')).toBe('Resume game');
    } finally {
      mounted.dispose();
    }
  });

  it('supports tap-only games with zero visible on-screen controls', () => {
    const { doc, surface, canvas } = setupDom();
    const profile: ControlsProfile = {
      version: 1,
      name: 'tap_only',
      keys: {},
      commands: {},
      mouse: {},
      gamepad: {},
      touch: { tap: { input: 'jump', hold: true } },
    };
    const game = { paused: false, muted: false, app: { state: {} }, start() {}, invoke() {} };
    const controls = new GameControls(profile, game);
    const mounted = mountControlTouch(canvas as unknown as HTMLCanvasElement, controls, profile.touch!, {
      playing: () => true,
      paused: () => false,
      resume() {},
      advance() {},
      interact() {},
      fullscreen() {},
    });

    try {
      expect(surface.querySelectorAll('button')).toHaveLength(0);
      canvas.dispatchEvent(Object.assign(new Event('pointerdown'), { pointerId: 7, pointerType: 'touch', clientX: 120, clientY: 90 }));
      expect(controls.sample(1 / 30).jump).toBe(true);
      doc.dispatchEvent(Object.assign(new Event('pointerup'), { pointerId: 7, pointerType: 'touch' }));
      expect(controls.sample(1 / 30).jump).toBe(false);
    } finally {
      mounted.dispose();
    }
  });

  it('supports game-defined custom icons via touch.icons, built-in overrides, inline SVG paths, and image src', () => {
    const { surface, canvas } = setupDom();
    const profile: ControlsProfile = {
      version: 1,
      name: 'custom_icons',
      keys: {},
      commands: {},
      mouse: {},
      gamepad: {},
      touch: {
        style: 'compact',
        icons: {
          claw: 'M6 19L11 5M12 19L15 5',
          fist: { paths: ['M4 4h16', 'M4 20h16'], stroke_width: 2.5 },
          sprite: { src: 'data:image/png;base64,AAAA' },
        },
        buttons: [
          { id: 'slash', input: 'slash', icon: 'claw', hit_size: 68, icon_size: 34 },
          { id: 'override', input: 'punch', icon: 'fist', hit_size: 68, icon_size: 34 },
          { id: 'inline', input: 'beam', icon: { path: 'M4 12h16', view_box: '0 0 24 24', fill: true }, hit_size: 68, icon_size: 34 },
          { id: 'img', input: 'item', icon: 'sprite', hit_size: 68, icon_size: 34 },
        ],
      },
    };
    const game = { paused: false, muted: false, app: { state: {} }, start() {}, invoke() {} };
    const controls = new GameControls(profile, game);
    const mounted = mountControlTouch(canvas as unknown as HTMLCanvasElement, controls, profile.touch!, {
      playing: () => true,
      paused: () => false,
      resume() {},
      advance() {},
      interact() {},
      fullscreen() {},
    });

    try {
      const buttons = surface.querySelectorAll('button');
      const byId = (id: string) => buttons.find(b => b.dataset.controlTouch === id)!;
      expect(byId('slash').children[0].innerHTML).toContain('d="M6 19L11 5M12 19L15 5"');
      expect(byId('override').children[0].innerHTML).toContain('stroke-width="2.5"');
      expect(byId('override').children[0].innerHTML).toContain('d="M4 4h16"');
      expect(byId('inline').children[0].innerHTML).toContain('fill="currentColor"');
      expect(byId('img').children[0].innerHTML).toContain('<img class="control-icon-img" src="data:image/png;base64,AAAA"');
    } finally {
      mounted.dispose();
    }
  });
});

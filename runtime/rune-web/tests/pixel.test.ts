import { afterEach, describe, expect, it, vi } from 'vitest';
import { PixelEngine, type PixelConfig } from '../src/pixel/engine';
import { mount } from '../src/pixel/index';
import type { RuneWebConfig } from '../src/types';

function game() {
  const config: PixelConfig = { width:384,height:216,tickRate:30,background:0x010203,layers:['actor'],rects:[],
    sprites:{dot:{width:2,height:1,origin:[1,0],colors:[null,0xff0000],pixels:[0,1]},blue:{width:1,height:1,origin:[0,0],colors:[0x0000ff],pixels:[0]}},
    animations:{blink:{frames:['dot','blue'],fps:15}} };
  const options = {pageTree:{Comment:'test'},stateJson:{count:0,status:'playing',health:100,actor:{x:10,y:40,sprite:'dot',scale:2}},
    derivedDefinitions:{double:{source:"count",cases:[{matcher:"_",value:"count * 2"}]}},helperDefinitions:{},i18nData:{},actionDefinitions:{start:{params:[],steps:[{Statement:'count = 0'}]},tick:{params:['input'],steps:[{Statement:'count += 1'}]}}} as unknown as RuneWebConfig;
  return new PixelEngine(config,options);
}

describe('portable pixel renderer and simulation', () => {
  it('preserves transparent pixels, scales sprites, and honors origins and flipping', () => {
    const engine=game(); let frame=engine.frame();
    expect(frame[40*384+8]).toBe(0xff030201);
    expect(frame[40*384+10]).toBe(0xff0000ff);
    expect(frame[41*384+11]).toBe(0xff0000ff);
    (engine.app.state.actor as any).flip=true;
    frame=engine.frame();
    expect(frame[40*384+8]).toBe(0xff0000ff);
    expect(frame[40*384+10]).toBe(0xff030201);
  });
  it('clips sprites at every framebuffer edge without writing into adjacent rows', () => {
    const engine=game(); const actor=engine.app.state.actor as any;
    actor.x=384;engine.frame();
    expect(engine.buffer[41*384]).toBe(0xff030201);
    actor.x=-20;actor.y=-20;expect(()=>engine.frame()).not.toThrow();
  });
  it('uses simulation ticks for animation and pauses state changes', () => {
    const engine=game();(engine.app.state.actor as any).sprite='blink';
    expect(engine.frame()[40*384+10]).toBe(0xff0000ff);
    engine.step();engine.step();
    expect(engine.frame()[40*384+10]).toBe(0xffff0000);
    engine.paused=true;engine.step();expect(engine.app.state.count).toBe(2);
    engine.start();expect(engine.app.state.count).toBe(0);expect(engine.paused).toBe(false);
  });
  it('keeps independent game contexts isolated when stepping alternately', () => {
    const first=game(),second=game();first.step();second.step();first.step();
    expect(first.app.state.count).toBe(2);expect(second.app.state.count).toBe(1);
    expect(first.app.derived.double).toBe(4);expect(second.app.derived.double).toBe(2);
  });
  it('matches individual sprite pixels after span caching, clipping, scaling and flipping', () => {
    for(const flip of [false,true]) for(const scale of [1,2,3]) for(const x of [-1,10,384]) {
      const engine=game();
      engine.config.sprites.pattern={width:3,height:2,origin:[1,1],colors:[null,0xff0000,0x00ff00],pixels:[1,1,0,2,0,1]};
      engine.app.state.actor={x,y:41,sprite:'pattern',scale,flip};
      const expected=new Uint32Array(384*216).fill(0xff030201);
      const pattern=[1,1,0,2,0,1], colors=[0,0xff0000ff,0xff00ff00];
      for(let row=0;row<2;row++) for(let col=0;col<3;col++) {
        const color=colors[pattern[row*3+col]];
        if(!color) continue;
        for(let dy=0;dy<scale;dy++) for(let dx=0;dx<scale;dx++) {
          const px=x-scale+(flip ? 2-col : col)*scale+dx, py=41-scale+row*scale+dy;
          if(px>=0 && px<384 && py>=0 && py<216) expected[py*384+px]=color;
        }
      }
      // Compare every pixel, including a warm-cache pass, without Vitest's
      // recursive inspection of multi-megabyte typed arrays on slower CI hosts.
      for(let pass=0;pass<2;pass++) {
        const mismatch=engine.frame().findIndex((pixel,index)=>pixel!==expected[index]);
        expect(mismatch,`flip=${flip} scale=${scale} x=${x} pass=${pass}`).toBe(-1);
      }
    }
  });
  it('uses the current menu for keyboard choices before its next rendered frame', () => {
    const engine=game(); engine.config.menu='menu';
    engine.app.state.menu={title:'OLD',buttons:[{label:'OLD',action:'tick'}]};
    engine.frame(); engine.step(); expect(engine.app.state.count).toBe(1);
    engine.app.state.menu={title:'NEW',buttons:[{label:'START',action:'start'}]};
    expect(engine.key('Enter')).toBe(true);
    expect(engine.app.state.count).toBe(0);
  });
  it('fails clearly on missing sprite names', () => {
    const engine=game();(engine.app.state.actor as any).sprite='typo';
    expect(()=>engine.frame()).toThrow('Unknown pixel sprite: typo');
  });
  it('blocks menu confirmation briefly after winning so spammed input does not skip victory', () => {
    const engine = game();
    engine.config.menu = 'menu';
    engine.app.state.menu = null;
    const origTick = engine.app.invokeAction.bind(engine.app);
    engine.app.invokeAction = (name: string, args: unknown[]) => {
      if (name === 'tick' && engine.app.state.status === 'playing') {
        engine.app.state.status = 'won';
        engine.app.state.menu = { title: 'VICTORY', buttons: [{ label: 'NEXT', action: 'start' }] };
        return;
      }
      origTick(name, args);
    };
    engine.step();
    expect(engine.menuLockTicks).toBeGreaterThan(20);
    // Spammed Space/Enter/click during the victory pause must not skip the menu.
    expect(engine.key('Space')).toBe(true);
    expect(engine.key('Enter')).toBe(true);
    expect(engine.app.state.status).toBe('won');
    // After the ~1.1s pause elapses, Enter confirms normally.
    for (let i = 0; i < 40; i++) engine.step();
    expect(engine.menuLockTicks).toBe(0);
    expect(engine.key('Enter')).toBe(true);
    expect(engine.app.state.count).toBe(0);
  });
});

describe('pixel browser mount blur and pause handling', () => {
  afterEach(() => vi.unstubAllGlobals());

  it('does not pause on null relatedTarget or touch overlay focus, but pauses on unrelated controls and window blur', () => {
    class FakeElement extends EventTarget {
      constructor(private selectorMatch = false) { super(); }
      closest(_selector: string) { return this.selectorMatch ? this : null; }
    }
    vi.stubGlobal('Element', FakeElement);
    vi.stubGlobal('ImageData', class { constructor(public data: Uint8ClampedArray, public width: number, public height: number) {} });
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('requestAnimationFrame', () => 1);
    vi.stubGlobal('cancelAnimationFrame', () => {});
    vi.stubGlobal('getComputedStyle', () => ({ paddingLeft: '0', paddingRight: '0' }));
    vi.stubGlobal('innerHeight', 600);
    const win = Object.assign(new EventTarget(), {} as { parent?: unknown });
    win.parent = win;
    const doc = Object.assign(new EventTarget(), {
      hidden: false,
      fullscreenElement: null,
      documentElement: { dataset: {} as Record<string, string> },
      querySelector: () => null,
      querySelectorAll: () => [],
    });
    vi.stubGlobal('window', win);
    vi.stubGlobal('document', doc);

    const canvas = Object.assign(new FakeElement(), {
      width: 0,
      height: 0,
      style: {} as Record<string, string>,
      parentElement: null,
      focus() {},
      getContext: () => ({ imageSmoothingEnabled: true, putImageData() {} }),
    }) as unknown as HTMLCanvasElement;

    const engine = game();
    const dispose = mount(engine, canvas);
    try {
      // Mobile WebKit fires canvas blur with relatedTarget === null when tapping buttons.
      canvas.dispatchEvent(Object.assign(new Event('blur'), { relatedTarget: null }));
      expect(engine.paused).toBe(false);

      // Focus moving to a game or touch control must not pause.
      canvas.dispatchEvent(Object.assign(new Event('blur'), { relatedTarget: new FakeElement(true) }));
      expect(engine.paused).toBe(false);

      // Focus moving to an unrelated page control (e.g. help toggle) pauses gameplay.
      canvas.dispatchEvent(Object.assign(new Event('blur'), { relatedTarget: new FakeElement(false) }));
      expect(engine.paused).toBe(true);

      // Window blur pauses gameplay.
      engine.paused = false;
      win.dispatchEvent(new Event('blur'));
      expect(engine.paused).toBe(true);
    } finally {
      dispose();
    }
  });

  it('notifies parent iframe with toggle_fullscreen when using fallback fullscreen on mobile', () => {
    const postMessage = vi.fn();
    const classes = new Set<string>();
    const classList = {
      contains: (c: string) => classes.has(c),
      toggle: (c: string, force?: boolean) => {
        const next = force ?? !classes.has(c);
        if (next) classes.add(c); else classes.delete(c);
        return next;
      },
    };
    const fsButton = new EventTarget();
    const surface = Object.assign(new EventTarget(), {
      classList,
      clientWidth: 320,
      clientHeight: 200,
    });
    vi.stubGlobal('ImageData', class { constructor(public data: Uint8ClampedArray, public width: number, public height: number) {} });
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('requestAnimationFrame', () => 1);
    vi.stubGlobal('cancelAnimationFrame', () => {});
    vi.stubGlobal('getComputedStyle', () => ({ paddingLeft: '0', paddingRight: '0' }));
    vi.stubGlobal('innerHeight', 600);
    const win = Object.assign(new EventTarget(), { parent: { postMessage } });
    const doc = Object.assign(new EventTarget(), {
      hidden: false,
      fullscreenElement: null,
      documentElement: { dataset: {} as Record<string, string>, classList },
      querySelector: () => null,
      querySelectorAll: (sel: string) => (sel === '[data-pixel-fullscreen]' ? [fsButton] : []),
    });
    vi.stubGlobal('window', win);
    vi.stubGlobal('document', doc);

    const canvas = Object.assign(new EventTarget(), {
      width: 0,
      height: 0,
      style: {} as Record<string, string>,
      parentElement: surface,
      closest: (sel: string) => (sel === '.game-surface' ? surface : null),
      focus() {},
      getContext: () => ({ imageSmoothingEnabled: true, putImageData() {} }),
    }) as unknown as HTMLCanvasElement;

    const dispose = mount(game(), canvas);
    try {
      fsButton.dispatchEvent(new Event('click'));
      expect(classes.has('rune-pixel-expanded')).toBe(true);
      expect(postMessage).toHaveBeenLastCalledWith({ type: 'toggle_fullscreen', is_fullscreen: true }, '*');

      doc.dispatchEvent(Object.assign(new Event('keydown'), { code: 'Escape', repeat: false }));
      expect(classes.has('rune-pixel-expanded')).toBe(false);
      expect(postMessage).toHaveBeenLastCalledWith({ type: 'toggle_fullscreen', is_fullscreen: false }, '*');
    } finally {
      dispose();
    }
  });
});

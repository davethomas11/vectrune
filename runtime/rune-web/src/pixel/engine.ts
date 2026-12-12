import { withEntityQueries } from '../pixel3d/entities';
import { GameControls } from '../input/game';
import type { ControlsProfile } from '../input/types';
import { GameSave, type Persistence } from './persistence';
import { withContext, type RuneContext } from '../context';
import { createLogicApp } from '../logic';
import { registerSounds, registerMusic, configureAudioHost, setAudioMuted, stopMusic, pauseMusic, resumeMusic, playSound } from '../audio';
import { audioSync } from '../audio_sync';
import type { RuneApp, RuneWebConfig } from '../types';

export interface Sprite { width: number; height: number; origin: number[]; colors: (number | null)[]; pixels: number[] }
export interface MenuTheme {
  style?: 'retro' | 'banner' | 'framed' | 'split' | 'marquee' | 'boardwalk';
  victory_effect?: 'confetti' | 'shockwave' | 'fireworks' | 'sparkles' | 'gems' | 'clouds' | 'none';
  panel?: string | number;
  border?: string | number;
  title?: string | number;
  subtitle?: string | number;
  card?: string | number;
  button?: string | number;
  button_text?: string | number;
  accent?: string | number;
  note?: string | number;
  footer?: string | number;
  stripe?: string | number;
}
export interface PixelConfig {
  controls?: ControlsProfile;
  width: number; height: number; tickRate: number; background: number;
  sprites: Record<string, Sprite>;
  animations: Record<string, { frames: string[]; fps: number }>;
  layers: string[];
  keys?: Record<string,string>;
  commands?: Record<string,string>;
  persistence?: Persistence;
  menu?: string;
  menuTheme?: MenuTheme;
  menuSounds?: {move?:string; confirm?:string};
  hud?: { title: string; score: string; health: string; max_health: number; level?: string; level_label?: string; coins?: string; message?: string; energy?: string; max_energy?: number; special?: string };
  overlays?: Record<string,string>;
  rects: { x: number; y: number; width: number; height: number; color: string }[];
}
export interface Input { [action: string]: boolean | number | undefined }
interface Entity { x: number; y: number; sprite: string; scale?: number; visible?: boolean; flip?: boolean }

// Tiny portable bitmap font: the same HUD is rendered by every presentation host.
const FONT: Record<string, string> = {
 A:'010101111101101', B:'110101110101110', C:'011100100100011', D:'110101101101110',
 E:'111100110100111', F:'111100110100100', G:'011100101101011', H:'101101111101101',
 I:'111010010010111', J:'001001001101010', K:'101101110101101', L:'100100100100111',
 M:'101111111101101', N:'101111111111101', O:'010101101101010', P:'110101110100100',
 Q:'010101101111011', R:'110101110101101', S:'011100010001110', T:'111010010010010',
 U:'101101101101111', V:'101101101101010', W:'101101111111101', X:'101101010101101',
 Y:'101101010010010', Z:'111001010100111',
 '0':'111101101101111','1':'010110010010111','2':'110001010100111','3':'110001010001110',
 '4':'101101111001001','5':'111100110001110','6':'011100111101111','7':'111001010010010',
 '8':'111101111101111','9':'111101111001110', ':':'000010000010000', '-':'000000111000000',
};
const packed = (rgb: number) => (0xff000000 | ((rgb & 255) << 16) | (rgb & 0xff00) | ((rgb >>> 16) & 255)) >>> 0;

export class PixelEngine {
  readonly controls?: GameControls;
  readonly app: RuneApp;
  readonly buffer: Uint32Array;
  private readonly context: RuneContext;
  private _paused = false;
  private _muted = false;
  get paused(): boolean { return this._paused; }
  set paused(value: boolean) {
    if (value === this._paused) return;
    if (value) this.flushSave();
    this._paused = value;
    if (value) pauseMusic();
    setAudioMuted(this._muted || value);
    if (!value) resumeMusic();
  }
  get muted(): boolean { return this._muted; }
  set muted(value: boolean) { this._muted = value; setAudioMuted(value || this._paused); }
  get audioState() { return audioSync.getSnapshot(); }
  private background: Uint32Array;
  private spans = new Map<string, number[]>();
  private save?: GameSave;
  get saveStatus() { return this.save?.status; }
  private buttons: { x:number; y:number; width:number; height:number; action:string; args:unknown[] }[] = [];
  private selected = 0;
  private lastMenu = '';
  ticks = 0;
  constructor(readonly config: PixelConfig, options: RuneWebConfig) {
    // Browser globals used by the shared expression runtime have no host powers in QuickJS.
    if (typeof window === 'undefined') Object.assign(globalThis, { window: globalThis });
    this.buffer = new Uint32Array(config.width * config.height);
    this.buffer.fill(packed(config.background));
    for (const r of config.rects) this.rect(r.x,r.y,r.width,r.height,parseInt(r.color.slice(1),16));
    this.background = this.buffer.slice();
    this.app = createLogicApp(function (this: RuneApp) { this.computeDerived(); });
    this.context = { ...options, app: this.app, isRendering: false, memorySubscriptions: {},
      initialState: JSON.parse(JSON.stringify(options.stateJson)), loadedChunks: {}, loadingChunks: {}, navigator: null };
    // Game state deliberately avoids the DOM reactive proxy. The game clock owns rendering.
    this.app.state = JSON.parse(JSON.stringify(options.stateJson));
    if (config.controls) this.controls = new GameControls(config.controls, this);
    configureAudioHost({ syncPage: false, deferPlayback: typeof document !== 'undefined' });
    registerSounds(options.sounds); registerMusic(options.music);
    if (config.persistence) {
      this.save = new GameSave(config.persistence);
      this.app.state[config.persistence.state] = this.save.load(this.app.state[config.persistence.state]);
    }
    withContext(this.context, () => {
      if (options.actionDefinitions.initialize) this.app.invokeAction('initialize', []);
      this.app.computeDerived();
    });
    this.persist();
  }
  start(): void { stopMusic(); this._paused = false; this.menuLockTicks = 0; this.menuLockTotal = 0; setAudioMuted(this._muted); this.ticks = 0; withContext(this.context, () => { this.app.invokeAction('start', []); this.app.computeDerived(); }); this.persist(); }
  menuLockTicks = 0;
  private menuLockTotal = 0;
  step(input: Input = {}): void {
    if (input.start) { this.start(); return; }
    if (this.paused) return;
    if (this.menuLockTicks > 0) this.menuLockTicks -= 1;
    const prevStatus = String(this.app.state.status || '');
    withEntityQueries(() => withContext(this.context, () => { this.app.invokeAction('tick', [input]); this.app.computeDerived(); }));
    const nextStatus = String(this.app.state.status || '');
    if (prevStatus === 'playing' && (nextStatus === 'won' || nextStatus === 'gameover')) {
      this.menuLockTotal = Math.max(1, Math.round(this.config.tickRate * 1.1));
      this.menuLockTicks = this.menuLockTotal;
    } else if (nextStatus === 'playing') {
      this.menuLockTicks = 0;
      this.menuLockTotal = 0;
    }
    this.ticks++;
    this.persist(false);
  }
  flushSave(): void { this.persist(); }
  private persist(immediate = true): void {
    this.save?.persist(this.app.state, immediate);
  }
  invoke(action: string, args: unknown[] = []): void {
    if (action === 'start') { this.start(); return; }
    this.paused = false; setAudioMuted(this._muted);
    withContext(this.context, () => { this.app.invokeAction(action,args); this.app.computeDerived(); });
    this.persist();
  }
  /** User-triggered menu choice; programmatic Rune actions remain silent. */
  activate(action: string,args: unknown[] = []): void {
    if(this.config.menuSounds?.confirm) playSound(this.config.menuSounds.confirm);
    this.invoke(action,args);
  }
  key(code: string): boolean {
    const command = this.config.commands?.[code];
    if (command) { this.activate(command); return true; }
    const menu = this.config.menu && this.app.state[this.config.menu] as any;
    if (!menu || this.paused) return false;
    const buttons=[...(menu.cards || []),...(menu.buttons || [])];
    if(!buttons.length) return false;
    if(this.lastMenu !== String(menu.id || menu.title)) { this.selected=0; this.lastMenu=String(menu.id || menu.title); }
    if (this.menuLockTicks > 0) return true;
    if (['ArrowLeft','ArrowUp','ArrowRight','ArrowDown'].includes(code)) {
      this.selected = (this.selected + (code === 'ArrowLeft' || code === 'ArrowUp' ? -1 : 1) + buttons.length) % buttons.length;
      if(this.config.menuSounds?.move) playSound(this.config.menuSounds.move);
      return true;
    }
    if (code === 'Enter' || code === 'Space') { const button = buttons[this.selected]; this.activate(button.action,button.args || []); return true; }
    return false;
  }
  click(x:number,y:number): void {
    if (this.menuLockTicks > 0) return;
    this.frame();
    const i = this.buttons.findIndex(b => x >= b.x && y >= b.y && x < b.x+b.width && y < b.y+b.height);
    if (i >= 0) { this.selected = i; const b = this.buttons[i]; this.activate(b.action,b.args); }
  }
  private colorOf(value: string | number | undefined, fallback: number): number {
    if (typeof value === 'number' && Number.isFinite(value)) return value;
    if (typeof value === 'string') {
      const hex = value.trim().replace(/^#/, '');
      if (/^[0-9a-fA-F]{6}$/.test(hex)) return parseInt(hex, 16);
    }
    return fallback;
  }
  private menuFrame(menu: any): void {
    const w = this.config.width, h = this.config.height;
    const identity = String(menu.id || menu.title);
    if (identity !== this.lastMenu) this.selected = 0;
    this.lastMenu = identity; this.buttons = [];
    const t: MenuTheme = { ...(this.config.menuTheme || {}), ...(menu.theme || {}) };
    const style = t.style || 'retro';
    const panel = this.colorOf(t.panel, 0x111c2b);
    const border = this.colorOf(t.border, 0xa6f282);
    const titleColor = this.colorOf(t.title, border);
    const subtitleColor = this.colorOf(t.subtitle, 0xeccc85);
    const cardColor = this.colorOf(t.card, 0x25374a);
    const buttonColor = this.colorOf(t.button, 0x304c40);
    const buttonText = this.colorOf(t.button_text, 0xf5e9cc);
    const accent = this.colorOf(t.accent, 0x86e4ed);
    const noteColor = this.colorOf(t.note, 0xffb295);
    const footerColor = this.colorOf(t.footer, 0x9caeb7);
    const stripeColor = this.colorOf(t.stripe, accent);
    const cards = menu.cards || [];
    const actions = menu.buttons || [];
    const titleStr = String(menu.title || '');
    const subStr = String(menu.subtitle || '');

    // Panel chrome by style
    if (style === 'banner') {
      const px = cards.length ? 10 : 28, py = 30, pw = w - px * 2, ph = cards.length ? h - 38 : h - 46;
      this.rect(px, py, pw, ph, panel);
      this.rect(px, py, pw, 3, border);
      this.rect(px, py + ph - 2, pw, 2, border);
      this.rect(px + 6, py + 6, pw - 12, 1, stripeColor);
    } else if (style === 'framed') {
      this.rect(10, 27, w - 20, h - 34, panel);
      this.rect(10, 27, w - 20, 2, border);
      this.rect(10, h - 9, w - 20, 2, border);
      this.rect(10, 27, 2, h - 34, border);
      this.rect(w - 12, 27, 2, h - 34, border);
      this.rect(14, 31, w - 28, 1, stripeColor);
      this.rect(14, h - 13, w - 28, 1, stripeColor);
      // Corner rivets
      for (const [cx, cy] of [[12, 29], [w - 16, 29], [12, h - 13], [w - 16, h - 13]]) {
        this.rect(cx, cy, 4, 4, accent);
      }
    } else if (style === 'marquee') {
      this.rect(10, 27, w - 20, h - 34, panel);
      this.rect(10, 27, w - 20, 6, cardColor);
      this.rect(10, h - 13, w - 20, 6, cardColor);
      for (let bx = 14; bx < w - 16; bx += 12) {
        const lit = ((bx / 12 + Math.floor(this.ticks / 10)) % 2) === 0;
        this.rect(bx, 29, 4, 2, lit ? border : stripeColor);
        this.rect(bx, h - 11, 4, 2, lit ? stripeColor : border);
      }
    } else if (style === 'boardwalk') {
      this.rect(8, 27, w - 16, h - 34, panel);
      // Striped seaside awning across the top
      for (let sx = 8, idx = 0; sx < w - 8; sx += 16, idx++) {
        const sw = Math.min(16, w - 8 - sx);
        this.rect(sx, 27, sw, 8, idx % 2 === 0 ? border : stripeColor);
      }
      this.rect(8, 35, w - 16, 2, accent);
    } else if (style === 'split') {
      this.rect(8, 27, w - 16, h - 34, panel);
      this.rect(8, 27, 4, h - 34, border);
      this.rect(w - 12, 27, 4, h - 34, border);
      this.rect(12, 27, w - 24, 2, stripeColor);
      if (!cards.length) this.rect(184, 34, 2, h - 54, stripeColor);
    } else {
      this.rect(8, 27, w - 16, h - 34, panel);
      this.rect(8, 27, w - 16, 2, border);
    }

    // Header text placement
    if (style === 'split' && !cards.length) {
      this.text(titleStr, 22, 54, titleColor, 2);
      this.text(subStr, 22, 76, subtitleColor);
      if (menu.note) this.text(String(menu.note).slice(0, 38), 22, 102, noteColor);
    } else {
      const titleY = style === 'boardwalk' ? 41 : 38;
      this.text(titleStr, w / 2 - titleStr.length * 4, titleY, titleColor, 2);
      this.text(subStr, w / 2 - subStr.length * 2, titleY + 18, subtitleColor);
    }
    if (this.saveStatus === 'session') this.text('SESSION ONLY - SAVE STORAGE UNAVAILABLE', 18, 64, noteColor);
    if (this.saveStatus === 'recovered') this.text('SAVE RECOVERED - USING A FRESH PROFILE', 18, 64, noteColor);

    // Shop cards
    for (let i = 0; i < cards.length; i++) {
      const cw = (w - 36) / 3 - 6, card = cards[i], x = 18 + ((3 - cards.length) / 2 + i) * (w - 36) / 3;
      this.rect(x, 70, cw, 92, cardColor);
      if (style === 'framed' || style === 'boardwalk') this.rect(x, 70, cw, 2, border);
      this.sprite({ x: x + cw / 2 - 16, y: 76, sprite: card.sprite, scale: 2 });
      this.text(card.name, x + cw / 2 - card.name.length * 2, 130, buttonText);
      this.text(card.detail, x + cw / 2 - card.detail.length * 2, 142, subtitleColor);
      if (card.caption) this.text(card.caption, x + cw / 2 - card.caption.length * 2, 153, accent);
      this.buttons.push({ x, y: 70, width: cw, height: 92, action: card.action, args: card.args || [] });
    }

    // Action buttons
    for (let i = 0; i < actions.length; i++) {
      const button = actions[i];
      let width: number, x: number, y: number;
      if (cards.length) {
        width = (w - 36) / actions.length - 6;
        x = 18 + i * (w - 36) / actions.length;
        y = 176;
      } else if (style === 'split') {
        width = 166;
        x = 198;
        y = 58 + i * 32;
      } else if (style === 'banner' && actions.length <= 3) {
        width = Math.floor((w - 84) / actions.length) - 6;
        x = 42 + i * (width + 8);
        y = 112;
      } else {
        width = 156;
        x = w / 2 - width / 2;
        y = 98 + i * 28;
      }
      this.rect(x, y, width, 22, buttonColor);
      if (style === 'boardwalk' || style === 'marquee') this.rect(x, y + 20, width, 2, border);
      this.text(button.label, x + width / 2 - button.label.length * 2, y + 8, buttonText);
      this.buttons.push({ x, y, width, height: 22, action: button.action, args: button.args || [] });
    }

    if (this.selected >= this.buttons.length) this.selected = 0;
    const focus = this.buttons[this.selected];
    if (focus && this.menuLockTicks === 0) {
      this.rect(focus.x, focus.y, focus.width, 2, border);
      this.rect(focus.x, focus.y + focus.height - 2, focus.width, 2, border);
      this.rect(focus.x, focus.y, 2, focus.height, border);
      this.rect(focus.x + focus.width - 2, focus.y, 2, focus.height, border);
    }
    // Victory celebration animation: unique per-game effect via menu_theme.victory_effect.
    if (this.app.state.status === 'won') {
      const effect = t.victory_effect || 'sparkles';
      if (effect === 'confetti') {
        const colors = [0xffd166, border, accent, 0xfffdf7, 0xff8966];
        for (let p = 0; p < 18; p++) {
          const phase = (this.ticks * 2 + p * 17) % 64;
          const cx = 20 + ((p * 53 + Math.floor(Math.sin((this.ticks + p * 7) * 0.14) * 10)) % (w - 40));
          const cy = 32 + ((p * 19 + phase * 2) % (h - 52));
          const size = (p + Math.floor(this.ticks / 4)) % 3 === 0 ? 3 : 2;
          this.rect(cx, cy, size, size, colors[p % colors.length]);
        }
      } else if (effect === 'shockwave') {
        // Expanding stomp shockwave rings + rising ember/rubble sparks.
        const r = (this.ticks * 4) % 90;
        const cx = w / 2, cy = 84;
        for (let a = 0; a < 16; a++) {
          const angle = a * Math.PI / 8;
          this.rect(cx + Math.cos(angle) * r, cy + Math.sin(angle) * (r * 0.45), 3, 2, a % 2 === 0 ? border : 0xffb295);
        }
        for (let p = 0; p < 12; p++) {
          const sx = 24 + (p * 31) % (w - 48);
          const sy = h - 18 - ((this.ticks * 3 + p * 23) % 120);
          this.rect(sx, sy, 2, 3, p % 2 === 0 ? 0xffb295 : border);
        }
      } else if (effect === 'fireworks') {
        // Radial desert-sky firework bursts from three centers.
        const centers = [[72, 64], [w - 72, 64], [w / 2, 52]];
        const colors = [0xffd166, border, stripeColor, accent];
        for (let c = 0; c < centers.length; c++) {
          const cycle = (this.ticks + c * 13) % 36;
          const [cx, cy] = centers[c];
          for (let ray = 0; ray < 8; ray++) {
            const angle = ray * Math.PI / 4 + c * 0.2;
            const dist = cycle * 1.4;
            this.rect(cx + Math.cos(angle) * dist, cy + Math.sin(angle) * dist, 2, 2, colors[(c + ray) % colors.length]);
          }
        }
      } else if (effect === 'clouds') {
        // Breezy horizontal sky-streaks and soaring golden star glints.
        for (let s = 0; s < 10; s++) {
          const sx = (w - ((this.ticks * 4 + s * 47) % (w + 24))) - 12;
          const sy = 38 + (s * 17) % (h - 68);
          this.rect(sx, sy, s % 2 === 0 ? 12 : 7, 1, s % 2 === 0 ? accent : 0xfff6e5);
          if (s % 3 === 0) this.rect(sx + 14, sy - 1, 3, 3, border);
        }
      } else if (effect === 'gems') {
        // Gleaming underground crystal cross-glints & rising lantern embers.
        for (let g = 0; g < 10; g++) {
          const gx = 24 + (g * 37) % (w - 48);
          const gy = 38 + (g * 29) % (h - 66);
          const pulse = (Math.floor(this.ticks / 4) + g) % 4;
          if (pulse < 2) {
            const col = g % 2 === 0 ? border : accent;
            this.rect(gx - 2, gy, 5, 1, col);
            this.rect(gx, gy - 2, 1, 5, col);
          }
        }
      } else if (effect === 'sparkles') {
        // Arcane pulsing diamond glints & rising magic motes.
        for (let m = 0; m < 14; m++) {
          const mx = 22 + (m * 29) % (w - 44);
          const my = h - 22 - ((this.ticks * 2 + m * 19) % 130);
          const col = m % 2 === 0 ? border : accent;
          this.rect(mx, my, 2, 2, col);
          if ((this.ticks + m) % 6 < 2) this.rect(mx - 1, my - 1, 4, 1, 0xfffdf7);
        }
      }
    }
    if (this.menuLockTicks > 0 && this.menuLockTotal > 0) {
      const done = (this.menuLockTotal - this.menuLockTicks) / this.menuLockTotal;
      const barW = Math.floor((w - 32) * done);
      this.rect(16, 29, w - 32, 3, cardColor);
      this.rect(16, 29, barW, 3, border);
    }
    if (menu.note && !(style === 'split' && !cards.length)) {
      this.text(menu.note, w / 2 - String(menu.note).length * 2, cards.length ? 166 : (style === 'banner' ? 152 : 185), noteColor);
    }
    const footerY = style === 'marquee' ? h - 20 : h - 10;
    const footerMsg = this.menuLockTicks > 0
      ? (this.app.state.status === 'won' ? 'VICTORY!' : 'HOLD ON...')
      : 'ARROWS SELECT  ENTER CHOOSE  B SHOP  T TITLE';
    this.text(footerMsg, w / 2 - footerMsg.length * 2, footerY, this.menuLockTicks > 0 ? border : footerColor);
  }
  rect(x: number, y: number, width: number, height: number, color: number): void {
    const c = packed(color), w = this.config.width, h = this.config.height;
    const left = Math.min(w, Math.max(0, Math.floor(x))), top = Math.max(0, Math.floor(y));
    const right = Math.min(w, Math.floor(x + width)), bottom = Math.min(h, Math.floor(y + height));
    for (let row = top; row < bottom; row++) this.buffer.fill(c, row * w + left, row * w + Math.max(left, right));
  }
  text(text: string, x: number, y: number, color = 0xf5e9cc, scale = 1): void {
    for (const char of text.toUpperCase()) {
      const glyph = FONT[char];
      if (glyph) for (let p = 0; p < glyph.length; p++) if (glyph[p] === '1') this.rect(x + (p % 3) * scale, y + Math.floor(p / 3) * scale, scale, scale, color);
      x += 4 * scale;
    }
  }
  sprite(entity: Entity): void {
    if (entity.visible === false) return;
    let name = entity.sprite;
    const animation = this.config.animations[name];
    if (animation) name = animation.frames[Math.floor(this.ticks * animation.fps / this.config.tickRate) % animation.frames.length];
    const sprite = this.config.sprites[name];
    if (!sprite) throw new Error(`Unknown pixel sprite: ${name}`);
    const scale = Math.max(1, Math.min(8, Math.floor(entity.scale || 1)));
    const key = name + ':' + scale + ':' + !!entity.flip;
    let spans = this.spans.get(key);
    if (!spans) {
      spans = [];
      for (let row=0;row<sprite.height;row++) {
        let col=0;
        while(col<sprite.width) {
          const start=col, color=sprite.colors[sprite.pixels[row*sprite.width+(entity.flip ? sprite.width-1-col : col)]];
          while(++col<sprite.width && sprite.colors[sprite.pixels[row*sprite.width+(entity.flip ? sprite.width-1-col : col)]]===color) {}
          if(color !== null) spans.push(start*scale,row*scale,(col-start)*scale,packed(color));
        }
      }
      if(this.spans.size >= 256) this.spans.clear();
      this.spans.set(key,spans);
    }
    const x=Math.floor(entity.x-sprite.origin[0]*scale), y=Math.floor(entity.y-sprite.origin[1]*scale);
    const w=this.config.width,h=this.config.height;
    for(let i=0;i<spans.length;i+=4) {
      const left=Math.max(0,x+spans[i]), right=Math.min(w,x+spans[i]+spans[i+2]);
      if(left>=right) continue;
      const top=Math.max(0,y+spans[i+1]), bottom=Math.min(h,y+spans[i+1]+scale), color=spans[i+3];
      for(let row=top;row<bottom;row++) this.buffer.fill(color,row*w+left,row*w+right);
    }
  }
  frame(): Uint32Array {
    this.buffer.set(this.background);
    const state = this.app.state as Record<string, any>;
    for (const path of this.config.layers) {
      const value = path.split('.').reduce((value: any, part) => value?.[part], state);
      if (value) for (const entity of Array.isArray(value) ? value : [value]) this.sprite(entity);
    }
    // HUD bindings and overlay copy belong to the scene, rather than the engine.
    const hud = this.config.hud;
    if (hud) {
      const width = this.config.width;
      this.rect(0, 0, width, 23, 0x10131d);
      const coins = hud.coins?.split('.').reduce((value:any,part) => value?.[part],state);
      const levelLabel = hud.level_label || 'LVL';
      this.text(hud.level ? levelLabel + ' ' + state[hud.level] + '  COINS ' + (coins || 0) : hud.title,10,9,0xa6f282);
      if(hud.message && state[hud.message]) this.text(String(state[hud.message]),10,17,0x86e4ed);
      if(hud.special && state[hud.special]) this.text(String(state[hud.special]),160,17,0xeccc85);
      if(hud.energy) {
        const energy=Math.max(0,Math.min(hud.max_energy || 100,Number(state[hud.energy]) || 0));
        this.text('E '+Math.floor(energy),width-114,17,0x86e4ed);
        this.rect(width-70,17,59,4,0x294056);
        this.rect(width-70,17,energy*59/(hud.max_energy || 100),4,0x65d5ed);
      }
      this.text('SCORE ' + String(state[hud.score] || 0).padStart(5, '0'), width - 156, 9);
      if (this.muted) this.text('MUTE',width - 76,9,0xffb295);
      this.rect(width - 54, 9, 43, 5, 0x403447);
      this.rect(width - 54, 9, Math.max(0, Math.min(43, Number(state[hud.health] || 0) * 43 / hud.max_health)), 5, 0xff8966);
    }
    this.buttons = [];
    const menu = this.config.menu && state[this.config.menu];
    if (menu && !this.paused) { this.menuFrame(menu); return this.buffer; }
    const title = this.paused ? 'PAUSED' : this.config.overlays?.[String(state.status)];
    if (title) {
      const center = this.config.width / 2, top = this.config.height / 2 - 38;
      this.rect(center - 124, top, 248, 70, 0x111824);
      this.rect(center - 124, top, 248, 2, 0xa6f282);
      this.text(title, center - title.length * 4, top + 18, 0xa6f282, 2);
      const hint = this.paused ? 'PRESS P TO RESUME' : 'PRESS ENTER TO START';
      this.text(hint, center - hint.length * 2, top + 50);
    }
    return this.buffer;
  }
}

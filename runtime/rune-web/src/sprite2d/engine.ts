import { withEntityQueries } from '../pixel3d/entities';
import { GameControls } from '../input/game';
import { GameSave } from '../pixel/persistence';
import { withContext, type RuneContext } from '../context';
import { createLogicApp } from '../logic';
import { PartitionManager, type CompiledPartial, type PartitionAssetKeys } from '../partitions';
import type { SpriteCache } from './canvas';
import {
  registerSounds,
  registerMusic,
  configureAudioHost,
  setAudioMuted,
  stopMusic,
  pauseMusic,
  resumeMusic,
  playSound,
  playMusic,
} from '../audio';
import { audioSync } from '../audio_sync';
import type { RuneApp, RuneWebConfig } from '../types';
import type {
  CameraState,
  CutsceneAsset,
  FrameDrawList,
  FrameLayer,
  Input,
  LayerDescriptor,
  ShapeDraw,
  Sprite2DConfig,
  SpriteDraw,
} from './types';

function readPath(root: Record<string, any>, path: string): unknown {
  let value: any = root;
  for (const part of path.split('.')) {
    if (value == null) return undefined;
    value = value[part];
  }
  return value;
}

function normalizeLayer(entry: string | LayerDescriptor): LayerDescriptor {
  if (typeof entry === 'string') {
    return { type: 'sprites', state: entry };
  }
  return entry;
}

function wrapText(text: string, maxChars: number): string[] {
  const words = text.split(/\s+/);
  const lines: string[] = [];
  let current = '';
  for (const word of words) {
    if (!current) {
      current = word;
    } else if (current.length + 1 + word.length <= maxChars) {
      current += ' ' + word;
    } else {
      lines.push(current);
      current = word;
    }
  }
  if (current) lines.push(current);
  return lines;
}

interface CutsceneRuntime {
  id: string;
  asset: CutsceneAsset;
  index: number;
  revealed: number;
  talkTicks: number;
  left: string | null;
  right: string | null;
  side: 'left' | 'right';
}

export class Sprite2DEngine {
  readonly controls?: GameControls;
  readonly app: RuneApp;
  private readonly context: RuneContext;
  private readonly normalizedLayers: LayerDescriptor[];
  private readonly spriteCaches = new Set<SpriteCache>();
  private save?: GameSave;
  private _paused = false;
  private _muted = false;
  private cutscene: CutsceneRuntime | null = null;
  ticks = 0;

  get paused(): boolean {
    return this._paused;
  }
  set paused(value: boolean) {
    if (value === this._paused) return;
    if (value) this.flushSave();
    this._paused = value;
    if (value) pauseMusic();
    setAudioMuted(this._muted || value);
    if (!value) resumeMusic();
  }

  get muted(): boolean {
    return this._muted;
  }
  set muted(value: boolean) {
    this._muted = value;
    setAudioMuted(value || this._paused);
  }

  get inCutscene(): boolean {
    return this.cutscene !== null;
  }

  get audioState() {
    return audioSync.getSnapshot();
  }

  get saveStatus() {
    return this.save?.status;
  }

  constructor(readonly config: Sprite2DConfig, options: RuneWebConfig) {
    if (typeof window === 'undefined') Object.assign(globalThis, { window: globalThis });
    this.normalizedLayers = config.layers.map(normalizeLayer);
    this.app = createLogicApp(function (this: RuneApp) {
      this.computeDerived();
    });
    const partitions = new PartitionManager(options.partitions);
    partitions.setHooks({
      onLoad: (_name: string, partial: CompiledPartial) => {
        if (partial.atlases) {
          this.config.atlases = this.config.atlases || {};
          for (const [k, atlas] of Object.entries(partial.atlases)) {
            this.config.atlases[k] = atlas as any;
            for (const cache of this.spriteCaches) cache.addAtlas(k, atlas as any);
          }
        }
        if (partial.sprites) {
          for (const [k, sprite] of Object.entries(partial.sprites)) {
            this.config.sprites[k] = sprite as any;
            for (const cache of this.spriteCaches) cache.addSprite(k, sprite as any);
          }
        }
        if (partial.animations) {
          this.config.animations = this.config.animations || {};
          for (const [k, anim] of Object.entries(partial.animations)) {
            this.config.animations[k] = anim as any;
          }
        }
        if (partial.cutscenes) {
          this.config.cutscenes = this.config.cutscenes || {};
          for (const [k, cs] of Object.entries(partial.cutscenes)) {
            this.config.cutscenes[k] = cs as any;
          }
        }
      },
      onUnload: (_name: string, owned: PartitionAssetKeys) => {
        for (const k of owned.sprites) {
          delete this.config.sprites[k];
          for (const cache of this.spriteCaches) cache.evictSprite(k);
        }
        for (const k of owned.atlases) {
          if (this.config.atlases) delete this.config.atlases[k];
          for (const cache of this.spriteCaches) cache.evictAtlas(k);
        }
        for (const k of owned.animations) {
          if (this.config.animations) delete this.config.animations[k];
        }
        for (const k of owned.cutscenes) {
          if (this.config.cutscenes) delete this.config.cutscenes[k];
        }
      },
    });
    this.context = {
      ...options,
      app: this.app,
      isRendering: false,
      compactScopes: true,
      memorySubscriptions: {},
      initialState: JSON.parse(JSON.stringify(options.stateJson)),
      loadedChunks: {},
      loadingChunks: {},
      navigator: null,
      partitionManager: partitions,
    };
    this.app.state = JSON.parse(JSON.stringify(options.stateJson));
    if (config.controls) this.controls = new GameControls(config.controls, this);
    configureAudioHost({ syncPage: false, deferPlayback: typeof document !== 'undefined' });
    registerSounds(options.sounds);
    registerMusic(options.music);
    if (config.persistence) {
      this.save = new GameSave(config.persistence);
      this.app.state[config.persistence.state] = this.save.load(
        this.app.state[config.persistence.state],
      );
    }
    withContext(this.context, () => {
      if (options.actionDefinitions.initialize) this.app.invokeAction('initialize', []);
      this.app.computeDerived();
      partitions.preloadDeclared();
    });
    this.syncCutsceneFromState();
    this.persist();
  }

  attachSpriteCache(cache: SpriteCache): () => void {
    this.spriteCaches.add(cache);
    return () => {
      this.spriteCaches.delete(cache);
    };
  }

  private syncCutsceneFromState(): void {
    const field = this.config.cutscene;
    if (!field) {
      this.cutscene = null;
      return;
    }
    const id = String((this.app.state as Record<string, any>)[field] || '');
    if (!id) {
      this.cutscene = null;
      return;
    }
    if (this.cutscene?.id === id) return;
    const asset = this.config.cutscenes?.[id];
    if (!asset || !asset.lines.length) {
      this.cutscene = null;
      return;
    }
    const first = asset.lines[0];
    this.cutscene = {
      id,
      asset,
      index: 0,
      revealed: 0,
      talkTicks: 0,
      left: first.left && first.left !== 'none' ? first.left : null,
      right: first.right && first.right !== 'none' ? first.right : null,
      side: first.side || (first.right ? 'right' : 'left'),
    };
    if (asset.music) playMusic(asset.music);
    if (first.sound) playSound(first.sound);
  }

  private applyCutsceneBeat(cs: CutsceneRuntime, index: number): void {
    cs.index = index;
    cs.revealed = 0;
    cs.talkTicks = 0;
    const beat = cs.asset.lines[index];
    if (beat.left !== undefined) cs.left = beat.left === 'none' ? null : beat.left;
    if (beat.right !== undefined) cs.right = beat.right === 'none' ? null : beat.right;
    if (beat.side) cs.side = beat.side;
    else if (beat.right && !beat.left) cs.side = 'right';
    else if (beat.left && !beat.right) cs.side = 'left';
    if (beat.sound) playSound(beat.sound);
  }

  private finishCutscene(): void {
    const cs = this.cutscene;
    if (!cs) return;
    const field = this.config.cutscene;
    if (field) (this.app.state as Record<string, any>)[field] = '';
    this.cutscene = null;
    if (cs.asset.next) {
      this.invoke(cs.asset.next);
    }
  }

  advanceCutscene(): boolean {
    const cs = this.cutscene;
    if (!cs) return false;
    const beat = cs.asset.lines[cs.index];
    if (cs.revealed < beat.text.length) {
      cs.revealed = beat.text.length;
      return true;
    }
    if (cs.index + 1 < cs.asset.lines.length) {
      this.applyCutsceneBeat(cs, cs.index + 1);
      return true;
    }
    this.finishCutscene();
    return true;
  }

  skipCutscene(): boolean {
    if (!this.cutscene) return false;
    this.finishCutscene();
    return true;
  }

  start(force = false): void {
    // Pressing Enter (host.start) during a cutscene advances dialogue; on a map screen it confirms selection.
    if (!force && this.cutscene) {
      this.advanceCutscene();
      return;
    }
    const status = String((this.app.state as Record<string, any>).status || '');
    if (!force && status === 'map' && this.context.actionDefinitions.onKey) {
      this.invoke('onKey', ['Enter']);
      return;
    }
    stopMusic();
    this._paused = false;
    setAudioMuted(this._muted);
    this.ticks = 0;
    this.cutscene = null;
    withContext(this.context, () => {
      this.app.invokeAction('start', []);
      this.app.computeDerived();
    });
    this.syncCutsceneFromState();
    this.persist();
  }

  step(input: Input = {}): void {
    if (this.paused) return;
    this.syncCutsceneFromState();
    if (this.cutscene) {
      const beat = this.cutscene.asset.lines[this.cutscene.index];
      if (this.cutscene.revealed < beat.text.length) {
        const charsPerTick = Math.max(0.5, 52 / this.config.tickRate);
        this.cutscene.revealed = Math.min(beat.text.length, this.cutscene.revealed + charsPerTick);
        this.cutscene.talkTicks++;
      }
      // Keep ambient background/stars animating while gameplay is paused for cutscene.
      withEntityQueries(() =>
        withContext(this.context, () => {
          this.app.invokeAction('tick', [{}]);
          this.app.computeDerived();
        }),
      );
      this.ticks++;
      return;
    }
    if (input.start) {
      this.start();
      return;
    }
    withEntityQueries(() =>
      withContext(this.context, () => {
        this.app.invokeAction('tick', [input]);
        this.app.computeDerived();
      }),
    );
    this.syncCutsceneFromState();
    this.ticks++;
    this.persist(false);
  }

  flushSave(): void {
    this.persist();
  }

  private persist(immediate = true): void {
    this.save?.persist(this.app.state, immediate);
  }

  invoke(action: string, args: unknown[] = []): void {
    if (action === 'start') {
      this.start();
      return;
    }
    this.paused = false;
    setAudioMuted(this._muted);
    withContext(this.context, () => {
      this.app.invokeAction(action, args);
      this.app.computeDerived();
    });
    this.syncCutsceneFromState();
    this.persist();
  }

  activate(action: string, args: unknown[] = []): void {
    this.invoke(action, args);
  }

  key(code: string): boolean {
    if (this.cutscene) {
      if (code === 'Escape' || code === 'KeyS') {
        return this.skipCutscene();
      }
      if (code === 'Enter' || code === 'Space' || code === 'KeyZ') {
        return this.advanceCutscene();
      }
      return true;
    }
    const status = String((this.app.state as Record<string, any>).status || '');
    if (status === 'map' && this.context.actionDefinitions.onKey) {
      this.invoke('onKey', [code]);
      return true;
    }
    const command = this.config.commands?.[code];
    if (command) {
      this.activate(command);
      return true;
    }
    return false;
  }

  /** Handle canvas click/tap in logical game coordinates. */
  click(x: number, y: number): boolean {
    if (this.cutscene) {
      const boxRight = this.config.width - 36;
      const boxTop = this.config.height - 154;
      // Top-right SKIP pill inside the dialogue box
      if (x >= boxRight - 88 && x <= boxRight - 10 && y >= boxTop + 8 && y <= boxTop + 34) {
        return this.skipCutscene();
      }
      return this.advanceCutscene();
    }
    if (this.paused) {
      this.paused = false;
      return true;
    }
    const status = String((this.app.state as Record<string, any>).status || '');
    if (status === 'map' && this.context.actionDefinitions.onClick) {
      this.invoke('onClick', [x, y]);
      return true;
    }
    if (status === 'playing' && this.context.actionDefinitions.onPlayClick) {
      this.invoke('onPlayClick', [x, y]);
      return this.app.state.status !== 'playing';
    }
    if (status !== 'playing') {
      this.start();
      return true;
    }
    return false;
  }

  resolveSpriteName(name: string): string {
    const anim = this.config.animations[name];
    if (!anim) return name;
    const raw = Math.floor((this.ticks * anim.fps) / this.config.tickRate);
    const index =
      anim.loop === false
        ? Math.min(anim.frames.length - 1, Math.max(0, raw))
        : ((raw % anim.frames.length) + anim.frames.length) % anim.frames.length;
    return anim.frames[index];
  }

  private resolvePortraitSprite(base: string, active: boolean, cs: CutsceneRuntime): string {
    const beat = cs.asset.lines[cs.index];
    const isTyping = active && cs.revealed < beat.text.length;
    if (isTyping) {
      const ch = beat.text.charAt(Math.max(0, Math.floor(cs.revealed) - 1));
      const isPause = ch.length > 0 && /[\s.,!?;:\-—]/.test(ch);
      if (!isPause) {
        const talkKey = `${base}/talk`;
        const talkAnim = this.config.animations[talkKey];
        if (talkAnim && talkAnim.frames.length > 0) {
          const idx = Math.floor((cs.talkTicks * talkAnim.fps) / this.config.tickRate) % talkAnim.frames.length;
          return talkAnim.frames[idx];
        }
        if (this.config.sprites[talkKey]) {
          const open = Math.floor((cs.talkTicks * 10) / this.config.tickRate) % 2 === 1;
          return open ? talkKey : this.resolveSpriteName(base);
        }
      }
    }
    return this.resolveSpriteName(base);
  }

  private buildCutsceneLayer(cs: CutsceneRuntime): FrameLayer {
    const w = this.config.width;
    const h = this.config.height;
    const beat = cs.asset.lines[cs.index];
    const accent = beat.color || '#5ce1ff';
    const items: (SpriteDraw | ShapeDraw)[] = [];

    // Soft cinematic scrim so the live starfield still shines through
    items.push({ kind: 'rect', x: 0, y: 0, w, h, fill: '#040814', alpha: 0.45 });

    const boxX = 36;
    const boxW = w - 72;
    const boxH = 136;
    const boxY = h - boxH - 18;

    // Anime portrait staging — auto-aligned flush with the top of the dialogue box
    if (cs.left) {
      const active = cs.side === 'left';
      const spriteName = this.resolvePortraitSprite(cs.left, active, cs);
      const asset = this.config.sprites[spriteName];
      if (asset) {
        const scale = active ? 1.04 : 0.94;
        const bottomOffset = (asset.height - asset.origin[1]) * scale;
        items.push({
          sprite: spriteName,
          x: 176,
          y: boxY - bottomOffset + 10 - (active ? 6 : 0),
          scale,
          alpha: active ? 1 : 0.5,
        });
      }
    }
    if (cs.right) {
      const active = cs.side === 'right';
      const spriteName = this.resolvePortraitSprite(cs.right, active, cs);
      const asset = this.config.sprites[spriteName];
      if (asset) {
        const scale = active ? 1.04 : 0.94;
        const bottomOffset = (asset.height - asset.origin[1]) * scale;
        items.push({
          sprite: spriteName,
          x: w - 176,
          y: boxY - bottomOffset + 10 - (active ? 6 : 0),
          scale,
          alpha: active ? 1 : 0.5,
        });
      }
    }

    // Dialogue box
    items.push({
      kind: 'rect',
      x: boxX,
      y: boxY,
      w: boxW,
      h: boxH,
      r: 10,
      fill: '#081022',
      stroke: accent,
      width: 2,
      alpha: 0.94,
    });
    items.push({
      kind: 'rect',
      x: boxX + 2,
      y: boxY + 2,
      w: boxW - 4,
      h: 4,
      r: 2,
      fill: accent,
      alpha: 0.85,
    });

    // Speaker nameplate
    if (beat.name) {
      const plateW = Math.max(120, beat.name.length * 11 + 32);
      const plateX = cs.side === 'right' ? boxX + boxW - plateW - 110 : boxX + 18;
      items.push({
        kind: 'rect',
        x: plateX,
        y: boxY - 16,
        w: plateW,
        h: 28,
        r: 6,
        fill: accent,
        stroke: '#081022',
        width: 2,
      });
      items.push({
        kind: 'text',
        x: plateX + plateW / 2,
        y: boxY - 2,
        text: beat.name,
        size: 13,
        align: 'center',
        weight: '800',
        fill: '#061120',
      });
    }

    // Skip pill
    items.push({
      kind: 'rect',
      x: boxX + boxW - 88,
      y: boxY + 10,
      w: 74,
      h: 24,
      r: 5,
      fill: '#13213b',
      stroke: '#3a5982',
      width: 1,
    });
    items.push({
      kind: 'text',
      x: boxX + boxW - 51,
      y: boxY + 22,
      text: 'SKIP',
      size: 11,
      align: 'center',
      fill: '#b5c8e3',
    });

    // Typewriter dialogue lines
    const visibleText = beat.text.slice(0, Math.floor(cs.revealed));
    const maxChars = Math.max(36, Math.floor((boxW - 60) / 10));
    const wrapped = wrapText(visibleText, maxChars);
    for (let i = 0; i < Math.min(3, wrapped.length); i++) {
      items.push({
        kind: 'text',
        x: boxX + 24,
        y: boxY + 46 + i * 26,
        text: wrapped[i],
        size: 16,
        weight: '600',
        fill: '#f0f6ff',
      });
    }

    // Advance hint
    const done = cs.revealed >= beat.text.length;
    const blink = Math.floor(this.ticks / 20) % 2 === 0;
    items.push({
      kind: 'text',
      x: boxX + boxW - 22,
      y: boxY + boxH - 18,
      text: done ? (blink ? 'TAP / ENTER ▸' : 'TAP / ENTER  ') : 'TAP TO REVEAL',
      size: 11,
      align: 'right',
      fill: done ? accent : '#7e95b5',
    });

    return { type: 'ui', speed: 1, blend: 'normal', items };
  }

  /** Build a host-agnostic draw list for the current frame (consumed by Web Canvas 2D or Desktop GPU). */
  frame(): FrameDrawList {
    this.syncCutsceneFromState();
    const state = this.app.state as Record<string, any>;
    const rawCam = this.config.camera
      ? (state[this.config.camera] as Partial<CameraState> | undefined)
      : undefined;
    const camera: CameraState = {
      x: Number(rawCam?.x) || 0,
      y: Number(rawCam?.y) || 0,
      zoom: Number(rawCam?.zoom) > 0 ? Number(rawCam?.zoom) : 1,
      shake_x: Number(rawCam?.shake_x) || 0,
      shake_y: Number(rawCam?.shake_y) || 0,
    };

    const layers: FrameLayer[] = [];
    for (let li = 0; li < this.normalizedLayers.length; li++) {
      const desc = this.normalizedLayers[li];
      if (desc.type === 'starfield') {
        const pal = desc.state ? readPath(state, desc.state) : undefined;
        layers.push({
          type: 'starfield',
          speed: desc.speed ?? 1.2,
          count: desc.count ?? 64,
          colors: Array.isArray(pal) ? (pal as string[]) : ['#7c94b8', '#dcecff'],
          ticks: this.ticks,
          blend: desc.blend ?? 'normal',
          items: [],
        });
        continue;
      }
      if (!desc.state) continue;
      const value = readPath(state, desc.state);
      if (!value) continue;
      const list = Array.isArray(value) ? value : [value];
      const items: (SpriteDraw | ShapeDraw)[] = [];
      for (let i = 0; i < list.length; i++) {
        const entry = list[i];
        if (!entry || entry.visible === false) continue;
        if (desc.type === 'sprites' || (desc.type === 'parallax' && typeof entry.sprite === 'string')) {
          const rawName = String(entry.sprite);
          const spriteName = this.resolveSpriteName(rawName);
          if (this.config.sprites[spriteName]) {
            items.push(spriteName === rawName ? entry : { ...entry, sprite: spriteName });
          }
        } else {
          items.push(entry);
        }
      }
      layers.push({
        type: desc.type,
        speed: desc.speed ?? 1,
        blend: desc.blend ?? 'normal',
        items,
      });
    }

    if (this.cutscene) {
      layers.push(this.buildCutsceneLayer(this.cutscene));
    }

    const overlay = this.cutscene
      ? null
      : this._paused
        ? 'PAUSED'
        : this.config.overlays?.[String(state.status)] ?? null;

    const bg = typeof state.bg_color === 'string' && state.bg_color ? state.bg_color : this.config.background;
    return {
      width: this.config.width,
      height: this.config.height,
      background: bg,
      camera,
      layers,
      overlay,
      paused: this._paused,
    };
  }
}

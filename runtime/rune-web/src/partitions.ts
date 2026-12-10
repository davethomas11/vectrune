// ============================================================================
// Rune-Web & Sprite2D Document Partitions & Partials Runtime
//
// Manages on-demand loading and unloading of @Partition/<name> partials:
// - Keeps partitions unloaded until requested via partition.load(...)
// - Supports synchronous host disk loader (__RuneLoadPartition) for QuickJS/native
// - Supports HTTP/static JSON fetch via hostedUrl(descriptor.url) on the web
// - Tracks per-partition ownership so partition.unload(...) cleanly removes
//   logic, sprites, audio, cutscenes, styles, and maps without leaking memory.
// ============================================================================

import { ctx, withContext, type RuneContext } from './context';
import { hostedUrl } from './utils';
import {
  registerSounds,
  registerMusic,
  unregisterSounds,
  unregisterMusic,
} from './audio';
import type {
  ActionDefinition,
  ComputedDefinition,
  DerivedDefinition,
  HelperDefinition,
  MusicDefinition,
  SoundDefinition,
  WatcherDefinition,
} from './types';

export type PartitionStatus = 'unloaded' | 'loading' | 'loaded' | 'error';

export interface PartialImageAssetDescriptor {
  section?: 'Sprite' | 'Atlas' | string;
  key: string;
  url: string;
  origin?: [number, number] | null;
  region?: [number, number, number, number] | null;
  cell?: [number, number] | null;
}

export interface PartitionDescriptor {
  name: string;
  kind?: 'partition' | 'partial' | 'lazy_image_loader';
  url: string;
  preload?: boolean;
  label?: string;
  assets?: PartialImageAssetDescriptor[];
}

export interface CompiledPartial {
  name: string;
  label?: string;
  state?: Record<string, unknown>;
  helpers?: Record<string, HelperDefinition>;
  actions?: Record<string, ActionDefinition>;
  derived?: Record<string, DerivedDefinition>;
  computed?: ComputedDefinition[];
  watchers?: WatcherDefinition[];
  sprites?: Record<string, unknown>;
  atlases?: Record<string, unknown>;
  animations?: Record<string, unknown>;
  cutscenes?: Record<string, unknown>;
  sounds?: Record<string, SoundDefinition>;
  music?: Record<string, MusicDefinition>;
  styles?: string;
  maps?: Record<string, unknown>;
  sideMaps?: Record<string, unknown>;
  data?: Record<string, unknown>;
}

export interface PartitionHostHooks {
  onLoad?: (name: string, partial: CompiledPartial) => void;
  onUnload?: (name: string, owned: PartitionAssetKeys) => void;
}

export interface PartitionAssetKeys {
  sprites: string[];
  atlases: string[];
  animations: string[];
  cutscenes: string[];
}

interface PartitionOwnership {
  addedStateKeys: string[];
  previousActions: Map<string, ActionDefinition | undefined>;
  previousCompiledActions: Map<
    string,
    ((state: Record<string, unknown>, locals: Record<string, unknown>, rt: unknown) => void) | undefined
  >;
  previousHelpers: Map<string, HelperDefinition | undefined>;
  previousDerived: Map<string, DerivedDefinition | undefined>;
  addedComputed: ComputedDefinition[];
  addedWatchers: WatcherDefinition[];
  addedSounds: string[];
  addedMusic: string[];
  addedMaps: string[];
  addedSideMaps: string[];
  assets: PartitionAssetKeys;
  styleElementId: string | null;
}

interface PendingCallback {
  onReady?: string;
  onError?: string;
}

export class PartitionManager {
  private readonly descriptors = new Map<string, PartitionDescriptor>();
  private readonly statuses = new Map<string, PartitionStatus>();
  private readonly errors = new Map<string, string | null>();
  private readonly ownership = new Map<string, PartitionOwnership>();
  private readonly pending = new Map<string, PendingCallback[]>();
  private readonly loadedData = new Map<string, Record<string, unknown>>();
  private hooks?: PartitionHostHooks;

  constructor(manifest?: Record<string, PartitionDescriptor> | null) {
    if (manifest) {
      for (const [key, desc] of Object.entries(manifest)) {
        const name = desc.name || key;
        this.descriptors.set(name, {
          name,
          kind: desc.kind ?? 'partition',
          url: desc.url,
          preload: Boolean(desc.preload),
          label: desc.label || name,
          assets: desc.assets,
        });
        this.statuses.set(name, 'unloaded');
        this.errors.set(name, null);
      }
    }
  }

  setHooks(hooks: PartitionHostHooks): void {
    this.hooks = hooks;
  }

  list(): string[] {
    return Array.from(this.descriptors.keys());
  }

  active(): string[] {
    const out: string[] = [];
    for (const [name, st] of this.statuses) {
      if (st === 'loaded') out.push(name);
    }
    return out;
  }

  status(name: string): PartitionStatus {
    return this.statuses.get(name) ?? 'unloaded';
  }

  isLoaded(name: string): boolean {
    return this.statuses.get(name) === 'loaded';
  }

  isLoading(name: string): boolean {
    return this.statuses.get(name) === 'loading';
  }

  error(name: string): string | null {
    return this.errors.get(name) ?? null;
  }

  label(name: string): string {
    return this.descriptors.get(name)?.label ?? name;
  }

  data(name: string): Record<string, unknown> | null {
    return this.loadedData.get(name) ?? null;
  }

  snapshot(): Record<string, { status: PartitionStatus; label: string; error: string | null }> {
    const out: Record<string, { status: PartitionStatus; label: string; error: string | null }> = {};
    for (const [name, desc] of this.descriptors) {
      out[name] = {
        status: this.statuses.get(name) ?? 'unloaded',
        label: desc.label ?? name,
        error: this.errors.get(name) ?? null,
      };
    }
    return out;
  }

  load(name: string, onReady?: string, onError?: string): void {
    const context = ctx();
    const desc = this.descriptors.get(name);
    if (!desc) {
      const msg = `Unknown partition '${name}'`;
      this.statuses.set(name, 'error');
      this.errors.set(name, msg);
      if (onError) context.app.invokeAction(onError, [name, msg]);
      return;
    }

    const current = this.statuses.get(name);
    if (current === 'loaded') {
      if (onReady) context.app.invokeAction(onReady, [name]);
      return;
    }

    const callbacks = this.pending.get(name) ?? [];
    if (onReady || onError) {
      callbacks.push({ onReady, onError });
      this.pending.set(name, callbacks);
    }

    if (current === 'loading') {
      return;
    }

    this.statuses.set(name, 'loading');
    this.errors.set(name, null);
    this.bumpVersion(context);
    context.app.render();

    // 1. Synchronous native/QuickJS on-disk host loader when available
    const hostLoader = (globalThis as any).__RuneLoadPartition as
      | ((partitionName: string) => string | { ok: boolean; partial?: CompiledPartial; error?: string })
      | undefined;

    if (typeof hostLoader === 'function') {
      try {
        const raw = hostLoader(name);
        const res = typeof raw === 'string' ? JSON.parse(raw) : raw;
        if (res && res.ok && res.partial) {
          this.completeLoad(context, name, res.partial as CompiledPartial);
        } else {
          this.failLoad(context, name, String(res?.error || `Failed to load partition '${name}'`));
        }
      } catch (err: any) {
        this.failLoad(context, name, String(err?.message ?? err));
      }
      return;
    }

    // 2. Lazy raw image loader for @Partial with type = lazy_image_loader
    if (desc.kind === 'lazy_image_loader' && Array.isArray(desc.assets) && desc.assets.length > 0) {
      if (typeof Image !== 'function') {
        this.failLoad(context, name, `No image loader available for partial '${name}'`);
        return;
      }

      const loadOne = (asset: PartialImageAssetDescriptor): Promise<{
        asset: PartialImageAssetDescriptor;
        img: HTMLImageElement;
        url: string;
      }> =>
        new Promise((resolve, reject) => {
          const url = hostedUrl(asset.url);
          const img = new Image();
          let settled = false;
          const finishOk = () => {
            if (settled) return;
            settled = true;
            resolve({ asset, img, url });
          };
          const finishErr = () => {
            if (settled) return;
            settled = true;
            reject(new Error(`Failed to load image '${asset.key}' from ${url}`));
          };
          img.onload = () => {
            if (typeof img.decode === 'function') {
              img.decode().then(finishOk, finishOk);
            } else {
              finishOk();
            }
          };
          img.onerror = finishErr;
          img.src = url;
          if (img.complete && img.naturalWidth > 0) {
            if (typeof img.decode === 'function') {
              img.decode().then(finishOk, finishOk);
            } else {
              finishOk();
            }
          }
        });

      Promise.all(desc.assets.map(loadOne))
        .then((loaded) => {
          const sprites: Record<string, unknown> = {};
          const atlases: Record<string, unknown> = {};
          for (const { asset, img, url } of loaded) {
            const w = img.naturalWidth || img.width || 0;
            const h = img.naturalHeight || img.height || 0;
            if (asset.section === 'Atlas') {
              atlases[asset.key] = {
                width: w,
                height: h,
                cell: asset.cell ?? null,
                url,
                image: img,
              };
            } else {
              const region: [number, number, number, number] = asset.region ?? [0, 0, w, h];
              const origin: [number, number] = asset.origin ?? [region[2] / 2, region[3] / 2];
              sprites[asset.key] = {
                type: 'png',
                url,
                image: img,
                region,
                width: region[2],
                height: region[3],
                origin,
              };
            }
          }
          withContext(context, () => {
            this.completeLoad(context, name, {
              name: desc.name,
              label: desc.label,
              sprites,
              atlases,
            });
          });
        })
        .catch((err: unknown) => {
          withContext(context, () => {
            const msg = err instanceof Error ? err.message : String(err);
            this.failLoad(context, name, msg);
          });
        });
      return;
    }

    // 3. Web fetch loader for dev server and static site partial JSON files
    if (typeof fetch !== 'function') {
      this.failLoad(context, name, `No partition loader available for '${name}'`);
      return;
    }

    const url = hostedUrl(desc.url);
    fetch(url)
      .then((res) => {
        if (!res.ok) {
          throw new Error(`HTTP ${res.status} loading partition '${name}' from ${url}`);
        }
        return res.json();
      })
      .then((partial: CompiledPartial) => {
        withContext(context, () => {
          this.completeLoad(context, name, partial);
        });
      })
      .catch((err: unknown) => {
        withContext(context, () => {
          const msg = err instanceof Error ? err.message : String(err);
          this.failLoad(context, name, msg);
        });
      });
  }

  unload(name: string): boolean {
    const context = ctx();
    const ledger = this.ownership.get(name);
    if (!ledger || this.statuses.get(name) !== 'loaded') {
      return false;
    }

    // Restore or delete actions & compiledActions
    for (const [actionName, prev] of ledger.previousActions) {
      if (prev === undefined) {
        delete context.actionDefinitions[actionName];
      } else {
        context.actionDefinitions[actionName] = prev;
      }
    }
    if (context.compiledActions) {
      for (const [actionName, prev] of ledger.previousCompiledActions) {
        if (prev === undefined) {
          delete context.compiledActions[actionName];
        } else {
          context.compiledActions[actionName] = prev;
        }
      }
    }

    // Restore or delete helpers
    for (const [helperName, prev] of ledger.previousHelpers) {
      if (prev === undefined) {
        delete context.helperDefinitions[helperName];
      } else {
        context.helperDefinitions[helperName] = prev;
      }
    }

    // Restore or delete derived definitions
    for (const [derivedName, prev] of ledger.previousDerived) {
      if (prev === undefined) {
        delete context.derivedDefinitions[derivedName];
      } else {
        context.derivedDefinitions[derivedName] = prev;
      }
    }

    // Remove added computed & watchers
    if (context.computedDefinitions && ledger.addedComputed.length > 0) {
      const toRemove = new Set(ledger.addedComputed);
      context.computedDefinitions = context.computedDefinitions.filter((c) => !toRemove.has(c));
    }
    if (context.watcherDefinitions && ledger.addedWatchers.length > 0) {
      const toRemove = new Set(ledger.addedWatchers);
      context.watcherDefinitions = context.watcherDefinitions.filter((w) => !toRemove.has(w));
    }

    // Remove state keys that were newly introduced by this partition
    for (const key of ledger.addedStateKeys) {
      delete (context.app.state as Record<string, unknown>)[key];
    }

    // Unregister audio
    if (ledger.addedSounds.length > 0) {
      unregisterSounds(ledger.addedSounds);
    }
    if (ledger.addedMusic.length > 0) {
      unregisterMusic(ledger.addedMusic);
    }

    // Remove spatial maps
    if (ledger.addedMaps.length > 0 && (globalThis as any).__RuneSpatialMaps) {
      for (const mapName of ledger.addedMaps) {
        delete (globalThis as any).__RuneSpatialMaps[mapName];
      }
    }
    if (ledger.addedSideMaps.length > 0 && (globalThis as any).__RuneSideMaps) {
      for (const mapName of ledger.addedSideMaps) {
        delete (globalThis as any).__RuneSideMaps[mapName];
      }
    }

    // Remove injected <style>
    if (ledger.styleElementId && typeof document !== 'undefined') {
      const el = document.getElementById(ledger.styleElementId);
      el?.remove();
    }

    // Notify host (e.g. Sprite2DEngine + SpriteCache eviction)
    this.hooks?.onUnload?.(name, ledger.assets);

    this.ownership.delete(name);
    this.loadedData.delete(name);
    this.statuses.set(name, 'unloaded');
    this.errors.set(name, null);
    this.bumpVersion(context);
    context.app.render();
    return true;
  }

  preloadDeclared(): void {
    if (typeof window === 'undefined' || (typeof fetch !== 'function' && typeof Image !== 'function')) {
      return;
    }
    const context = ctx();
    const toPreload = Array.from(this.descriptors.values()).filter(
      (d) => d.preload && this.statuses.get(d.name) === 'unloaded',
    );
    if (toPreload.length === 0) return;

    const run = () => {
      withContext(context, () => {
        for (const desc of toPreload) {
          if (this.statuses.get(desc.name) === 'unloaded') {
            this.load(desc.name);
          }
        }
      });
    };

    if ('requestIdleCallback' in window) {
      (window as any).requestIdleCallback(run, { timeout: 2000 });
    } else {
      setTimeout(run, 300);
    }
  }

  private completeLoad(context: RuneContext, name: string, partial: CompiledPartial): void {
    // Guard against duplicate completion if unloaded while in flight
    if (this.statuses.get(name) !== 'loading') return;

    const ledger: PartitionOwnership = {
      addedStateKeys: [],
      previousActions: new Map(),
      previousCompiledActions: new Map(),
      previousHelpers: new Map(),
      previousDerived: new Map(),
      addedComputed: [],
      addedWatchers: [],
      addedSounds: [],
      addedMusic: [],
      addedMaps: [],
      addedSideMaps: [],
      assets: {
        sprites: Object.keys(partial.sprites || {}),
        atlases: Object.keys(partial.atlases || {}),
        animations: Object.keys(partial.animations || {}),
        cutscenes: Object.keys(partial.cutscenes || {}),
      },
      styleElementId: null,
    };

    // Merge state defaults (only keys not already defined on app.state)
    if (partial.state) {
      const stateObj = context.app.state as Record<string, unknown>;
      for (const [k, v] of Object.entries(partial.state)) {
        if (!Object.prototype.hasOwnProperty.call(stateObj, k)) {
          stateObj[k] = JSON.parse(JSON.stringify(v));
          ledger.addedStateKeys.push(k);
        }
      }
    }

    // Merge actions (and mask any AOT compiled version of an overridden action)
    if (partial.actions) {
      for (const [actionName, def] of Object.entries(partial.actions)) {
        ledger.previousActions.set(actionName, context.actionDefinitions[actionName]);
        context.actionDefinitions[actionName] = def;
        if (context.compiledActions && Object.prototype.hasOwnProperty.call(context.compiledActions, actionName)) {
          ledger.previousCompiledActions.set(actionName, context.compiledActions[actionName]);
          delete context.compiledActions[actionName];
        }
      }
    }

    // Merge helpers
    if (partial.helpers) {
      for (const [helperName, def] of Object.entries(partial.helpers)) {
        ledger.previousHelpers.set(helperName, context.helperDefinitions[helperName]);
        context.helperDefinitions[helperName] = def;
      }
    }

    // Merge derived
    if (partial.derived) {
      for (const [derivedName, def] of Object.entries(partial.derived)) {
        ledger.previousDerived.set(derivedName, context.derivedDefinitions[derivedName]);
        context.derivedDefinitions[derivedName] = def;
      }
    }

    // Merge computed & watchers
    if (partial.computed && partial.computed.length > 0) {
      if (!context.computedDefinitions) context.computedDefinitions = [];
      for (const comp of partial.computed) {
        context.computedDefinitions.push(comp);
        ledger.addedComputed.push(comp);
      }
    }
    if (partial.watchers && partial.watchers.length > 0) {
      if (!context.watcherDefinitions) context.watcherDefinitions = [];
      for (const w of partial.watchers) {
        context.watcherDefinitions.push(w);
        ledger.addedWatchers.push(w);
      }
    }

    // Register sounds & music
    if (partial.sounds && Object.keys(partial.sounds).length > 0) {
      registerSounds(partial.sounds);
      ledger.addedSounds.push(...Object.keys(partial.sounds));
    }
    if (partial.music && Object.keys(partial.music).length > 0) {
      registerMusic(partial.music);
      ledger.addedMusic.push(...Object.keys(partial.music));
    }

    // Register spatial maps if present
    if (partial.maps && Object.keys(partial.maps).length > 0) {
      const store = ((globalThis as any).__RuneSpatialMaps ||= {});
      for (const [mapName, mapVal] of Object.entries(partial.maps)) {
        store[mapName] = mapVal;
        ledger.addedMaps.push(mapName);
      }
    }
    if (partial.sideMaps && Object.keys(partial.sideMaps).length > 0) {
      const store = ((globalThis as any).__RuneSideMaps ||= {});
      for (const [mapName, mapVal] of Object.entries(partial.sideMaps)) {
        store[mapName] = mapVal;
        ledger.addedSideMaps.push(mapName);
      }
    }

    // Inject scoped styles in browser
    if (partial.styles && partial.styles.trim() && typeof document !== 'undefined' && document.head) {
      const styleId = `rune-partition-style-${name.replace(/[^a-zA-Z0-9_-]/g, '_')}`;
      let el = document.getElementById(styleId) as HTMLStyleElement | null;
      if (!el) {
        el = document.createElement('style');
        el.id = styleId;
        el.setAttribute('data-rune-partition', name);
        document.head.appendChild(el);
      }
      el.textContent = partial.styles;
      ledger.styleElementId = styleId;
    }

    if (partial.data) {
      this.loadedData.set(name, partial.data);
    }

    // Notify host (e.g. Sprite2DEngine + SpriteCache baking)
    this.hooks?.onLoad?.(name, partial);

    this.ownership.set(name, ledger);
    this.statuses.set(name, 'loaded');
    this.errors.set(name, null);
    this.bumpVersion(context);

    const callbacks = this.pending.get(name) ?? [];
    this.pending.delete(name);
    for (const cb of callbacks) {
      if (cb.onReady) {
        context.app.invokeAction(cb.onReady, [name]);
      }
    }
    context.app.render();
  }

  private failLoad(context: RuneContext, name: string, message: string): void {
    this.statuses.set(name, 'error');
    this.errors.set(name, message);
    this.bumpVersion(context);

    const callbacks = this.pending.get(name) ?? [];
    this.pending.delete(name);
    for (const cb of callbacks) {
      if (cb.onError) {
        context.app.invokeAction(cb.onError, [name, message]);
      }
    }
    context.app.render();
  }

  private bumpVersion(context: RuneContext): void {
    context.stateVersion = (context.stateVersion || 0) + 1;
  }
}

/** Get the active PartitionManager from the current RuneContext. */
export function partitionManager(): PartitionManager {
  const context = ctx();
  if (!context.partitionManager) {
    context.partitionManager = new PartitionManager();
  }
  return context.partitionManager;
}

/**
 * Opt-in, in-browser LLM host capability backed by WebLLM (WebGPU).
 *
 * The runtime is application independent: an app configures it with an
 * `@WebLLM` section and drives it with `webllm.subscribe`, `webllm.select`,
 * `webllm.install`, `webllm.generate`, `webllm.cancel` and `webllm.remove`.
 * Nothing is downloaded or imported until the app calls `webllm.install` or
 * `webllm.generate`.
 */

export const DEFAULT_WEBLLM_MODEL = 'Qwen2.5-1.5B-Instruct-q4f16_1-MLC';
/** Pinned so a CDN update cannot change the code that runs on the page. */
export const DEFAULT_WEBLLM_MODULE_URL = 'https://cdn.jsdelivr.net/npm/@mlc-ai/web-llm@0.2.79/+esm';

export type WebLlmStatus =
  | 'unsupported' | 'not_installed' | 'installed' | 'downloading' | 'loading' | 'ready' | 'generating' | 'error';

export interface WebLlmConfig {
  model?: string;
  module_url?: string;
  /** Approximate download size in MB, shown by apps before they ask to install. */
  size_mb?: number;
}

/** Event handlers receive the event's arguments; see `WebLlm.subscribe`. */
export interface WebLlmHandlers {
  /** (status, model, size_mb, installed_models) */
  status?(args: unknown[]): void;
  /** (fraction 0..1, text) */
  progress?(args: unknown[]): void;
  /** (delta, text_so_far) */
  token?(args: unknown[]): void;
  /** (text) */
  done?(args: unknown[]): void;
  /** (message) */
  error?(args: unknown[]): void;
}

export interface WebLlmChatMessage {
  role: string;
  content: string;
}

export interface WebLlmGenerateOptions {
  system?: string;
  /** Optional conversation history for multi-turn chat. */
  messages?: WebLlmChatMessage[];
  /** JSON Schema (object or string) that constrains the reply to valid JSON. */
  schema?: unknown;
  max_tokens?: number;
  temperature?: number;
}

/** The subset of the WebLLM engine the runtime relies on. */
export interface WebLlmEngine {
  chat: { completions: { create(request: Record<string, unknown>): Promise<AsyncIterable<any>> } };
  interruptGenerate?(): void;
  unload?(): Promise<void>;
}

export interface WebLlmBackend {
  isSupported(): boolean;
  createEngine(model: string, onProgress: (fraction: number, text: string) => void): Promise<WebLlmEngine>;
  removeModel(model: string): Promise<void>;
}

const INSTALLED_REGISTRY_KEY = 'vectrune:webllm:installed';
const installedKey = (model: string): string => `vectrune:webllm:installed:${model}`;

function readInstalledModels(): string[] {
  try {
    if (typeof localStorage === 'undefined') return [];
    const list: string[] = [];
    const raw = localStorage.getItem(INSTALLED_REGISTRY_KEY);
    if (raw) {
      const parsed = JSON.parse(raw);
      if (Array.isArray(parsed)) {
        for (const item of parsed) {
          if (typeof item === 'string' && item && !list.includes(item)) list.push(item);
        }
      }
    }
    return list;
  } catch {
    return [];
  }
}

function writeInstalledModels(models: string[]): void {
  try {
    if (typeof localStorage === 'undefined') return;
    localStorage.setItem(INSTALLED_REGISTRY_KEY, JSON.stringify(models));
  } catch { /* storage may be unavailable */ }
}

function readFlag(model: string): boolean {
  try {
    if (typeof localStorage === 'undefined') return false;
    return localStorage.getItem(installedKey(model)) === '1' || readInstalledModels().includes(model);
  } catch { return false; }
}

function writeFlag(model: string, value: boolean): void {
  try {
    if (typeof localStorage === 'undefined') return;
    const list = readInstalledModels();
    if (value) {
      localStorage.setItem(installedKey(model), '1');
      if (!list.includes(model)) writeInstalledModels([...list, model]);
    } else {
      localStorage.removeItem(installedKey(model));
      writeInstalledModels(list.filter(m => m !== model));
    }
  } catch { /* storage may be unavailable */ }
}

function parseSchema(schema: unknown): string | undefined {
  if (schema == null) return undefined;
  if (typeof schema === 'string') {
    const trimmed = schema.trim();
    if (!trimmed) return undefined;
    JSON.parse(trimmed);
    return trimmed;
  }
  return JSON.stringify(schema);
}

export class WebLlm {
  private config: WebLlmConfig = {};
  private activeModel: string | undefined;
  private engine: WebLlmEngine | null = null;
  private installing: Promise<void> | null = null;
  private generation = 0;
  private run = 0;
  private busy = false;
  /** Subscription key that asked for the running generation; token/done/error go only to it. */
  private requester: string | undefined;
  private state: WebLlmStatus = 'not_installed';
  private subscribers = new Map<string, WebLlmHandlers>();

  constructor(private readonly backend: WebLlmBackend) {}

  get model(): string { return this.activeModel ?? this.config.model ?? DEFAULT_WEBLLM_MODEL; }
  get status(): WebLlmStatus { return this.state; }
  get installedModels(): string[] {
    const list = readInstalledModels();
    if (readFlag(this.model) && !list.includes(this.model)) list.push(this.model);
    return list;
  }

  /**
   * Register handlers under a key (one subscription per key; re-subscribing replaces it).
   * The current status is delivered immediately. Returns an unsubscribe function.
   */
  subscribe(key: string, handlers: WebLlmHandlers): () => void {
    this.subscribers.set(key, handlers);
    handlers.status?.([this.state, this.model, this.config.size_mb ?? 0, this.installedModels]);
    return () => { if (this.subscribers.get(key) === handlers) this.subscribers.delete(key); };
  }

  configure(config: WebLlmConfig | null | undefined): void {
    this.config = config ?? {};
    this.activeModel = undefined;
    this.engine = null;
    this.installing = null;
    this.generation++;
    this.run++;
    this.busy = false;
    this.requester = undefined;
    this.setStatus(!this.backend.isSupported() ? 'unsupported' : readFlag(this.model) ? 'installed' : 'not_installed');
  }

  private emit(name: keyof WebLlmHandlers, args: unknown[]): void {
    const targeted = this.requester !== undefined && (name === 'token' || name === 'done' || (name === 'error' && this.busy));
    for (const [key, handlers] of [...this.subscribers.entries()]) {
      if (targeted && key !== this.requester) continue;
      handlers[name]?.(args);
    }
  }

  private setStatus(status: WebLlmStatus): void {
    this.state = status;
    this.emit('status', [status, this.model, this.config.size_mb ?? 0, this.installedModels]);
  }

  private fail(error: unknown): void {
    const message = error instanceof Error ? error.message : String(error);
    this.setStatus('error');
    this.emit('error', [message]);
  }

  /** Switch the active model ID without downloading it yet. */
  async select(modelId: string): Promise<void> {
    const next = String(modelId || '').trim();
    if (!next || next === this.model) return;
    this.generation++;
    this.run++;
    this.busy = false;
    this.requester = undefined;
    const engine = this.engine;
    this.engine = null;
    this.installing = null;
    this.activeModel = next;
    try { await engine?.unload?.(); } catch { /* ignore unload errors when switching */ }
    this.setStatus(!this.backend.isSupported() ? 'unsupported' : readFlag(this.model) ? 'installed' : 'not_installed');
  }

  /** Download (first use) and load the active or specified model. Resolves when ready. */
  async install(modelId?: string): Promise<void> {
    const requested = typeof modelId === 'string' ? modelId.trim() : '';
    if (requested && requested !== this.model) {
      await this.select(requested);
    }
    if (this.engine) {
      if (this.state === 'error') this.setStatus('ready');
      return;
    }
    if (this.installing) return this.installing;
    if (!this.backend.isSupported()) {
      this.setStatus('unsupported');
      this.emit('error', ['WebGPU is not available in this browser.']);
      return;
    }
    const targetModel = this.model;
    const cached = readFlag(targetModel);
    const epoch = this.generation;
    this.setStatus(cached ? 'loading' : 'downloading');
    this.installing = (async () => {
      try {
        const engine = await this.backend.createEngine(targetModel, (fraction, text) => {
          if (epoch === this.generation) this.emit('progress', [Math.max(0, Math.min(1, fraction)), text]);
        });
        if (epoch !== this.generation) { void engine.unload?.(); return; }
        this.engine = engine;
        writeFlag(targetModel, true);
        this.setStatus('ready');
      } catch (error) {
        if (epoch === this.generation) this.fail(error);
      } finally {
        if (epoch === this.generation) this.installing = null;
      }
    })();
    return this.installing;
  }

  async generate(prompt: string, options: WebLlmGenerateOptions = {}, requester?: string): Promise<void> {
    if (this.busy) { this.emit('error', ['A generation is already running.']); return; }
    if (!this.engine && !this.backend.isSupported()) {
      this.setStatus('unsupported');
      this.emit('error', ['WebGPU is not available in this browser.']);
      return;
    }
    this.busy = true;
    this.requester = requester;
    const id = ++this.run;
    await this.install();
    const engine = this.engine;
    if (id !== this.run) return;
    if (!engine) { this.busy = false; this.requester = undefined; return; }
    this.setStatus('generating');
    let text = '';
    try {
      const messages: Array<{ role: string; content: string }> = [];
      if (options.system) messages.push({ role: 'system', content: options.system });
      if (Array.isArray(options.messages) && options.messages.length > 0) {
        for (const msg of options.messages) {
          if (msg && typeof msg.role === 'string' && typeof msg.content === 'string') {
            messages.push({ role: msg.role, content: msg.content });
          }
        }
        if (prompt) messages.push({ role: 'user', content: prompt });
      } else {
        messages.push({ role: 'user', content: prompt });
      }
      const schema = parseSchema(options.schema);
      const request: Record<string, unknown> = {
        messages, stream: true,
        max_tokens: options.max_tokens ?? 1024,
        temperature: options.temperature ?? 0.6,
      };
      if (schema) request.response_format = { type: 'json_object', schema };
      const stream = await engine.chat.completions.create(request);
      for await (const chunk of stream) {
        if (id !== this.run) return;
        const delta: string = chunk?.choices?.[0]?.delta?.content ?? '';
        if (!delta) continue;
        text += delta;
        this.emit('token', [delta, text]);
      }
      if (id !== this.run) return;
      this.setStatus('ready');
      this.emit('done', [text]);
      this.busy = false;
      this.requester = undefined;
    } catch (error) {
      if (id === this.run) { this.fail(error); this.busy = false; this.requester = undefined; }
    }
  }

  cancel(): void {
    if (!this.busy) return;
    this.run++;
    this.busy = false;
    this.requester = undefined;
    try { this.engine?.interruptGenerate?.(); } catch { /* engine may already be idle */ }
    this.setStatus(this.engine ? 'ready' : this.state === 'error' ? 'error' : 'not_installed');
  }

  async remove(modelId?: string): Promise<void> {
    const target = typeof modelId === 'string' && modelId.trim() ? modelId.trim() : this.model;
    const removingActive = target === this.model;
    if (removingActive) {
      this.generation++;
      this.run++;
      this.busy = false;
      this.requester = undefined;
      const engine = this.engine;
      this.engine = null;
      this.installing = null;
      try { await engine?.unload?.(); await this.backend.removeModel(target); } catch (error) { this.fail(error); return; }
      writeFlag(target, false);
      this.setStatus(this.backend.isSupported() ? 'not_installed' : 'unsupported');
      return;
    }
    try { await this.backend.removeModel(target); } catch (error) { this.fail(error); return; }
    writeFlag(target, false);
    this.setStatus(this.state);
  }
}

// ---------------------------------------------------------------------------
// Browser backend: lazy-loads WebLLM and runs the engine in a module Web Worker.
// ---------------------------------------------------------------------------

function checkModuleUrl(url: string): string {
  const parsed = new URL(url, typeof location === 'undefined' ? 'https://localhost/' : location.href);
  if (parsed.protocol !== 'https:' && !(parsed.protocol === 'http:' && parsed.hostname === 'localhost')) {
    throw new Error('@WebLLM module_url must use https');
  }
  return parsed.href;
}

export function createBrowserBackend(getModuleUrl: () => string | undefined): WebLlmBackend {
  let module: Promise<any> | null = null;
  let loadedFrom = '';
  const load = (): Promise<any> => {
    const url = checkModuleUrl(getModuleUrl() ?? DEFAULT_WEBLLM_MODULE_URL);
    if (!module || loadedFrom !== url) { loadedFrom = url; module = import(/* @vite-ignore */ url); }
    return module;
  };
  return {
    isSupported: () => typeof navigator !== 'undefined' && 'gpu' in navigator,
    async createEngine(model, onProgress) {
      const webllm = await load();
      const initProgressCallback = (report: { progress?: number; text?: string }) =>
        onProgress(report.progress ?? 0, report.text ?? '');
      if (typeof Worker !== 'undefined' && typeof Blob !== 'undefined') {
        const source = `import { WebWorkerMLCEngineHandler } from ${JSON.stringify(loadedFrom)};\n`
          + 'const handler = new WebWorkerMLCEngineHandler();\nself.onmessage = (message) => handler.onmessage(message);\n';
        const workerUrl = URL.createObjectURL(new Blob([source], { type: 'text/javascript' }));
        try {
          return await webllm.CreateWebWorkerMLCEngine(new Worker(workerUrl, { type: 'module' }), model, { initProgressCallback });
        } catch (error) {
          // Fall back to the main thread when module workers are blocked.
          if (typeof webllm.CreateMLCEngine !== 'function') throw error;
        } finally { URL.revokeObjectURL(workerUrl); }
      }
      return webllm.CreateMLCEngine(model, { initProgressCallback });
    },
    async removeModel(model) {
      const webllm = await load();
      if (typeof webllm.deleteModelAllInfoInCache === 'function') await webllm.deleteModelAllInfoInCache(model);
    },
  };
}

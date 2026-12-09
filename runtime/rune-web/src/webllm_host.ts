import { currentContext, withContext, type RuneContext } from './context';
import { createBrowserBackend, WebLlm, type WebLlmConfig, type WebLlmGenerateOptions, type WebLlmHandlers } from './webllm';

let moduleUrl: string | undefined;
export const webLlm = new WebLlm(createBrowserBackend(() => moduleUrl));

const EVENTS = ['status', 'progress', 'token', 'done', 'error'] as const;

/** Configure the shared WebLLM host from the page's `@WebLLM` section. */
export function configureWebLlm(config: WebLlmConfig | null | undefined): void {
  moduleUrl = config?.module_url;
  webLlm.configure(config);
}

/**
 * `webllm.subscribe({status: "on_status", token: "on_token", ...})`
 *
 * Handler names are actions resolved in the scope of the caller. A module that
 * subscribes receives its own module actions, so a library never needs to know
 * the alias an app mounted it under. One subscription per calling scope.
 */
function subscribe(spec: unknown): void {
  const context = currentContext();
  if (!context) throw new Error('webllm.subscribe requires a running app');
  if (!spec || typeof spec !== 'object' || Array.isArray(spec)) throw new Error('webllm.subscribe expects an object of action names');
  const names = spec as Record<string, unknown>;
  for (const key of Object.keys(names)) {
    if (!(EVENTS as readonly string[]).includes(key)) throw new Error(`Unknown webllm event: ${key}`);
    if (typeof names[key] !== 'string') throw new Error(`webllm.subscribe ${key} must be an action name`);
  }
  const owner = context.logicOwner ?? '';
  const root: RuneContext = rootContext ?? context;
  const handlers: WebLlmHandlers = {};
  for (const key of EVENTS) {
    const action = names[key] as string | undefined;
    if (!action) continue;
    const qualified = owner ? `${owner}.${action}` : action;
    handlers[key] = args => {
      withContext(root, () => {
        root.app.invokeAction(qualified, args);
        root.app.render();
      });
    };
  }
  webLlm.subscribe(owner, handlers);
}

let rootContext: RuneContext | null = null;
export function setWebLlmRootContext(context: RuneContext): void { rootContext = context; }

/** Run a `webllm.*` action from Rune. */
export function runWebLlmAction(name: string, args: unknown[]): boolean {
  switch (name) {
    case 'subscribe': subscribe(args[0]); return true;
    case 'select': void webLlm.select(String(args[0] ?? '')); return true;
    case 'install': void webLlm.install(args[0] != null ? String(args[0]) : undefined); return true;
    case 'generate': {
      const options = (args[1] ?? {}) as WebLlmGenerateOptions;
      void webLlm.generate(String(args[0] ?? ''), typeof options === 'object' ? options : {}, currentContext()?.logicOwner ?? '');
      return true;
    }
    case 'cancel': webLlm.cancel(); return true;
    case 'remove': void webLlm.remove(args[0] != null ? String(args[0]) : undefined); return true;
    default: throw new Error(`Unknown webllm action: ${name}`);
  }
}

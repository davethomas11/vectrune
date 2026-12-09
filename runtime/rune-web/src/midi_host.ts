import { currentContext, withContext, type RuneContext } from './context';
import { createBrowserMidiBackend, MidiController, type MidiControllerConfig, type MidiHandlers } from './midi';

export const midiController = new MidiController(createBrowserMidiBackend());

const EVENTS = ['status', 'devices', 'note_on', 'note_off', 'cc', 'pitch_bend', 'error'] as const;

let rootContext: RuneContext | null = null;
export function setMidiRootContext(context: RuneContext): void { rootContext = context; }

/** Configure the shared Web MIDI host from the page's `@MidiController` section. */
export function configureMidiController(config: MidiControllerConfig | null | undefined): void {
  midiController.configure(config);
}

/**
 * `midi.subscribe({status: "onStatus", note_on: "onNoteOn", ...})`
 *
 * Handler names are resolved in the calling module's scope, matching `webllm.subscribe`.
 */
function subscribe(spec: unknown): void {
  const context = currentContext();
  if (!context) throw new Error('midi.subscribe requires a running app');
  if (!spec || typeof spec !== 'object' || Array.isArray(spec)) throw new Error('midi.subscribe expects an object of action names');
  const names = spec as Record<string, unknown>;
  for (const key of Object.keys(names)) {
    if (!(EVENTS as readonly string[]).includes(key)) throw new Error(`Unknown midi event: ${key}`);
    if (typeof names[key] !== 'string') throw new Error(`midi.subscribe ${key} must be an action name`);
  }
  const owner = context.logicOwner ?? '';
  const root: RuneContext = rootContext ?? context;
  const handlers: MidiHandlers = {};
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
  midiController.subscribe(owner, handlers);
}

/** Run a `midi.*` action from Rune. */
export function runMidiAction(name: string, args: unknown[]): boolean {
  switch (name) {
    case 'subscribe': subscribe(args[0]); return true;
    case 'connect': void midiController.connect(); return true;
    case 'select': midiController.select(String(args[0] ?? 'all')); return true;
    case 'disconnect': midiController.disconnect(); return true;
    default: throw new Error(`Unknown midi action: ${name}`);
  }
}

/**
 * Opt-in Web MIDI host capability for Rune-Web pages.
 *
 * Application-independent: pages configure defaults with `@MidiController`
 * and drive it from Rune with `midi.subscribe`, `midi.connect`, `midi.select`,
 * and `midi.disconnect`. Browser MIDI permission is only requested when the
 * user explicitly triggers `midi.connect`.
 */

export type MidiStatus = 'unsupported' | 'disconnected' | 'connecting' | 'connected' | 'error';

export interface MidiControllerConfig {
  /** 'all' (default) or a MIDI channel number 1..16. */
  channel?: number | 'all';
  sysex?: boolean;
}

export interface MidiDeviceInfo {
  id: string;
  name: string;
  manufacturer: string;
  state: string;
}

export interface MidiHandlers {
  /** (status, selected_device, devices) */
  status?(args: unknown[]): void;
  /** (devices) */
  devices?(args: unknown[]): void;
  /** (note 0..127, velocity 0..1, channel 1..16, device_name) */
  note_on?(args: unknown[]): void;
  /** (note 0..127, channel 1..16, device_name) */
  note_off?(args: unknown[]): void;
  /** (cc 0..127, value 0..127, channel 1..16, device_name) */
  cc?(args: unknown[]): void;
  /** (bend -1..1, channel 1..16, device_name) */
  pitch_bend?(args: unknown[]): void;
  /** (message) */
  error?(args: unknown[]): void;
}

export interface MidiInputLike {
  id: string;
  name?: string | null;
  manufacturer?: string | null;
  state?: string;
  onmidimessage: ((event: { data: Uint8Array | ArrayLike<number> | null }) => void) | null;
}

export interface MidiAccessLike {
  inputs: Iterable<MidiInputLike> | { values(): Iterable<MidiInputLike> };
  onstatechange: ((event: unknown) => void) | null;
}

export interface MidiBackend {
  isSupported(): boolean;
  requestAccess(sysex: boolean): Promise<MidiAccessLike>;
}

function listInputs(access: MidiAccessLike | null): MidiInputLike[] {
  if (!access) return [];
  const raw = access.inputs;
  const iter = typeof (raw as any)?.values === 'function' ? (raw as any).values() : raw;
  return Array.from(iter as Iterable<MidiInputLike>);
}

function toDeviceInfo(input: MidiInputLike): MidiDeviceInfo {
  return {
    id: String(input.id ?? ''),
    name: String(input.name || 'MIDI Input'),
    manufacturer: String(input.manufacturer || ''),
    state: String(input.state || 'connected'),
  };
}

export class MidiController {
  private config: MidiControllerConfig = {};
  private access: MidiAccessLike | null = null;
  private attached = new Map<string, MidiInputLike>();
  private selected = 'all';
  private state: MidiStatus = 'disconnected';
  private subscribers = new Map<string, MidiHandlers>();

  constructor(private readonly backend: MidiBackend) {}

  get status(): MidiStatus { return this.state; }
  get selectedDevice(): string { return this.selected; }
  get devices(): MidiDeviceInfo[] { return listInputs(this.access).map(toDeviceInfo); }

  subscribe(key: string, handlers: MidiHandlers): () => void {
    this.subscribers.set(key, handlers);
    handlers.status?.([this.state, this.selected, this.devices]);
    return () => { if (this.subscribers.get(key) === handlers) this.subscribers.delete(key); };
  }

  configure(config: MidiControllerConfig | null | undefined): void {
    this.detachInputs();
    if (this.access) this.access.onstatechange = null;
    this.access = null;
    this.config = config ?? {};
    this.selected = 'all';
    this.setStatus(this.backend.isSupported() ? 'disconnected' : 'unsupported');
  }

  private emit(name: keyof MidiHandlers, args: unknown[]): void {
    for (const handlers of [...this.subscribers.values()]) handlers[name]?.(args);
  }

  private setStatus(status: MidiStatus): void {
    this.state = status;
    this.emit('status', [status, this.selected, this.devices]);
  }

  private detachInputs(): void {
    for (const input of this.attached.values()) input.onmidimessage = null;
    this.attached.clear();
  }

  private rebindInputs(): void {
    this.detachInputs();
    const inputs = listInputs(this.access);
    if (this.selected !== 'all' && !inputs.some(input => input.id === this.selected)) {
      this.selected = 'all';
    }
    for (const input of inputs) {
      if (this.selected !== 'all' && input.id !== this.selected) continue;
      const deviceName = String(input.name || 'MIDI Input');
      input.onmidimessage = event => this.handleMessage(event?.data, deviceName);
      this.attached.set(input.id, input);
    }
    this.emit('devices', [this.devices]);
  }

  private channelAllowed(channel: number): boolean {
    const filter = this.config.channel;
    return filter == null || filter === 'all' || Number(filter) === channel;
  }

  private handleMessage(data: Uint8Array | ArrayLike<number> | null | undefined, deviceName: string): void {
    if (!data || data.length < 2) return;
    const status = data[0] & 0xf0;
    const channel = (data[0] & 0x0f) + 1;
    if (!this.channelAllowed(channel)) return;
    const d1 = data[1] & 0x7f;
    const d2 = data.length > 2 ? (data[2] & 0x7f) : 0;

    if (status === 0x90) {
      if (d2 > 0) this.emit('note_on', [d1, Number((d2 / 127).toFixed(4)), channel, deviceName]);
      else this.emit('note_off', [d1, channel, deviceName]);
    } else if (status === 0x80) {
      this.emit('note_off', [d1, channel, deviceName]);
    } else if (status === 0xb0) {
      this.emit('cc', [d1, d2, channel, deviceName]);
    } else if (status === 0xe0) {
      const value = ((d2 << 7) | d1) - 8192;
      this.emit('pitch_bend', [Number((value / 8192).toFixed(4)), channel, deviceName]);
    }
  }

  async connect(): Promise<void> {
    if (typeof window !== 'undefined' && window.isSecureContext === false) {
      this.setStatus('error');
      this.emit('error', ['Web MIDI requires https:// or http://localhost (current page is not a secure context).']);
      return;
    }
    if (!this.backend.isSupported()) {
      this.setStatus('unsupported');
      this.emit('error', ['Web MIDI is not available in this browser. Try Chrome, Edge, or Firefox.']);
      return;
    }
    if (this.access) {
      this.rebindInputs();
      this.setStatus('connected');
      return;
    }
    this.setStatus('connecting');
    try {
      const access = await this.backend.requestAccess(this.config.sysex === true);
      this.access = access;
      access.onstatechange = () => {
        this.rebindInputs();
        this.setStatus('connected');
      };
      this.rebindInputs();
      this.setStatus('connected');
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      this.setStatus('error');
      this.emit('error', [message]);
    }
  }

  select(deviceId: string): void {
    const next = String(deviceId || 'all').trim() || 'all';
    this.selected = next;
    if (this.access) this.rebindInputs();
    this.setStatus(this.state);
  }

  disconnect(): void {
    this.detachInputs();
    if (this.access) this.access.onstatechange = null;
    this.access = null;
    this.selected = 'all';
    this.setStatus(this.backend.isSupported() ? 'disconnected' : 'unsupported');
  }
}

export function createBrowserMidiBackend(): MidiBackend {
  return {
    isSupported: () => typeof navigator !== 'undefined' && typeof (navigator as any).requestMIDIAccess === 'function',
    requestAccess(sysex: boolean) {
      return (navigator as any).requestMIDIAccess({ sysex });
    },
  };
}

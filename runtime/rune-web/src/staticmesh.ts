import { createHandshake, createRoom } from '../vendor/staticmesh/staticmesh.mjs';
import { createShareURL, parseShareURL } from '../vendor/staticmesh/sharing.mjs';

interface MeshConfig {
  handshake_path?: string;
  invite_origin?: string;
  stun_servers: string[];
  on_link: string | null;
  on_connected: string | null;
  on_disconnected: string | null;
  on_reconnecting?: string;
  on_reconnect_failed?: string;
  on_message: string | null;
  on_error: string | null;
}

type Room = ReturnType<typeof createRoom>;
type Connection = { room: Room; session?: string; controller: AbortController };
type Dispatch = (action: string, args: unknown[]) => void;
export type MeshOperation = 'invite' | 'join' | 'accept' | 'send' | 'close';
export type MeshCommand = (operation: MeshOperation, value?: unknown) => void;

export function createStaticMesh(config: MeshConfig, dispatch: Dispatch): MeshCommand {
  let active: Connection | undefined;
  let incoming = '';
  const initialUrl = new URL(window.location.href);
  const handshake = config.handshake_path
    ? createHandshake({ serverUrl: new URL(config.handshake_path, initialUrl).href })
    : null;
  const initialFragment = new URLSearchParams(initialUrl.hash.slice(1));
  if (initialFragment.has(handshake ? 'staticmesh' : 'mesh')) {
    incoming = initialUrl.href;
    initialUrl.hash = initialFragment.get('anchor') ?? '';
    window.history.replaceState(window.history.state, '', initialUrl);
  }

  function emit(action: string | null | undefined, ...args: unknown[]): void {
    if (action) dispatch(action, args);
  }

  function report(error: unknown, action = config.on_error): void {
    const message = error instanceof Error ? error.message : String(error);
    if (action) emit(action, { message });
    else console.warn('StaticMesh:', message);
  }

  function close(notify: boolean): void {
    const previous = active;
    active = undefined;
    if (!previous) return;
    previous.controller.abort();
    previous.room.close();
    if (notify) emit(config.on_disconnected);
  }

  function open(session?: string): Connection {
    if (active) throw new Error('Close the current connection before starting another.');
    const room = createRoom({ iceServers: config.stun_servers.map(urls => ({ urls })) });
    active = { room, session, controller: new AbortController() };
    room.on('connected', () => { if (active?.room === room) emit(config.on_connected); });
    room.on('disconnected', () => {
      if (active?.room === room && room.phase !== 'closed') emit(config.on_disconnected);
    });
    room.on('reconnecting', () => { if (active?.room === room) emit(config.on_reconnecting); });
    room.on('reconnect-failed', error => {
      if (active?.room !== room) return;
      close(false);
      report(error, config.on_reconnect_failed ?? config.on_error);
    });
    room.on('message', value => { if (active?.room === room) emit(config.on_message, value); });
    room.on('error', error => { if (active?.room === room) report(error); });
    return active;
  }

  function sharePageLink(base: URL, invitation: string): string {
    const url = new URL(invitation);
    const hostname = base.hostname.replace(/\.$/, '');
    const localHost = hostname === '0.0.0.0' || hostname === 'localhost' || hostname.endsWith('.localhost') ||
      hostname === '[::1]' || /^127(?:\.\d{1,3}){3}$/.test(hostname);
    if (config.invite_origin && base.protocol === 'http:' && localHost) {
      url.host = new URL(config.invite_origin).host;
    }
    url.search = base.search;
    if (base.hash) {
      const fragment = new URLSearchParams(url.hash.slice(1));
      fragment.set('anchor', base.hash);
      url.hash = fragment.toString();
    }
    return url.href;
  }

  async function execute(operation: MeshOperation, value: unknown): Promise<void> {
    let room: Room | undefined;
    try {
      switch (operation) {
        case 'invite': {
          const base = new URL(window.location.href);
          if (handshake) {
            const connection = open();
            room = connection.room;
            const options = { signal: connection.controller.signal };
            const invitation = sharePageLink(base, await handshake.createInvitation(room, base.href, options));
            if (active?.room !== room) return;
            emit(config.on_link, invitation, 'offer');
            await handshake.waitForAnswer(room, invitation, options);
            break;
          }
          const bytes = crypto.getRandomValues(new Uint8Array(16));
          const session = Array.from(bytes, byte => byte.toString(16).padStart(2, '0')).join('');
          room = open(session).room;
          const offer = await room.createOffer();
          if (active?.room === room) {
            emit(config.on_link, sharePageLink(base, createShareURL(base.href, session, offer)), 'offer');
          }
          break;
        }
        case 'join': {
          const invitation = value === undefined ? incoming : String(value).trim();
          if (!invitation) throw new Error('Open an invitation link before joining.');
          if (handshake) {
            const connection = open();
            room = connection.room;
            await handshake.joinInvitation(room, invitation, { signal: connection.controller.signal });
            if (active?.room === room) incoming = '';
            break;
          }
          const offer = parseShareURL(invitation);
          if (offer.type !== 'offer') throw new Error('Use the invitation link to join.');
          const base = new URL(window.location.href);
          room = open(offer.session).room;
          const answer = await room.createAnswer(offer);
          if (active?.room === room) {
            incoming = '';
            emit(config.on_link, sharePageLink(base, createShareURL(base.href, offer.session, answer)), 'answer');
          }
          break;
        }
        case 'accept': {
          if (handshake) throw new Error('The handshake server exchanges responses automatically.');
          const answer = parseShareURL(String(value).trim());
          if (answer.type !== 'answer') throw new Error('Paste the response link from the other browser.');
          if (!active || active.room.phase !== 'awaiting-answer') {
            throw new Error('Accept the response in the original tab that created the invitation.');
          }
          if (active.session !== answer.session) throw new Error('This response belongs to a different invitation.');
          room = active.room;
          await room.acceptAnswer(answer);
          break;
        }
        case 'send':
          if (!active) throw new Error('Connect to a peer before sending.');
          active.room.send(value);
          break;
        case 'close':
          close(true);
          break;
      }
    } catch (error) {
      if (room && active?.room !== room) return;
      if (room) close(false);
      report(error);
    }
  }

  window.addEventListener('pagehide', event => close(event.persisted));
  return (operation, value) => { void execute(operation, value); };
}

// Host for precompiled Pixel 3D HTML. Only the packaging step supplies code.
// Scene data and controls travel on a fresh channel for each launch.
type Request = {
  command: 'start' | 'pause' | 'resume' | 'stop';
  resource?: string;
  action?: string;
  args?: unknown[];
  sideMaps?: Record<string, unknown>;
  keys?: string[];
};
type Notify = (event: string, detail: string) => void;
const sessions = new Map<string, { port: MessagePort; stop: () => void }>();

export function pixel3DSession(id: string, request: Request, notify: Notify): void {
  if (typeof document === 'undefined') return;
  const previous = sessions.get(id);
  if (request.command !== 'start') {
    if (request.command === 'stop') previous?.stop();
    else previous?.port.postMessage(request.command);
    return;
  }
  previous?.stop();
  // Rune state can contain reactive proxies, which structured clone rejects.
  const snapshot = JSON.parse(JSON.stringify(request));
  const channel = new MessageChannel();
  const port = channel.port1;
  let frame: HTMLIFrameElement | null = null;
  const timeout = window.setTimeout(() => fail('Game startup timed out'), 15000);
  function stop() {
    clearTimeout(timeout);
    port.close();
    channel.port2.close();
    if (frame) {
      frame.onload = null;
      frame.removeAttribute('srcdoc');
      frame.removeAttribute('src');
    }
    sessions.delete(id);
  }
  function fail(message: string) {
    stop();
    notify('error', message);
  }
  sessions.set(id, { port, stop });
  requestAnimationFrame(() => {
    if (sessions.get(id)?.port !== port) return;
    const target = document.getElementById(id);
    const resource = document.getElementById(request.resource || '');
    if (!(target instanceof HTMLIFrameElement) ||
        resource?.getAttribute('type') !== 'application/x-pixel3d') {
      fail('Missing game frame or compiled Pixel 3D resource');
      return;
    }
    frame = target;
    frame.setAttribute('sandbox', 'allow-scripts');
    port.onmessage = ({ data }) => {
      if (sessions.get(id)?.port !== port) return;
      if (data.event === 'error') return fail(String(data.detail));
      if (data.event === 'ready') clearTimeout(timeout);
      notify(data.event, data.detail ?? '');
    };
    frame.onload = () => {
      if (!frame?.contentWindow) return;
      frame.onload = null;
      frame.contentWindow.postMessage({ type: 'pixel3d-session', request: snapshot }, '*', [channel.port2]);
    };
    const source = resource.getAttribute('data-src');
    if (source) {
      const url = new URL(source, document.baseURI);
      if (url.origin !== location.origin || !['http:', 'https:'].includes(url.protocol)) {
        fail('Pixel 3D resource must be hosted on the same site');
        return;
      }
      frame.src = url.href;
      return;
    }
    try {
      const bytes = Uint8Array.from(atob(resource.textContent || ''), c => c.charCodeAt(0));
      frame.srcdoc = new TextDecoder().decode(bytes);
    } catch {
      fail('Invalid Pixel 3D resource');
    }
  });
}

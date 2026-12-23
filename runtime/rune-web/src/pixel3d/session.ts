import type { SideMapData } from './sidemap';
import type { Pixel3DEngine } from './engine';

// Explicit opt-in for an embedded build. Standalone games never listen.
export function connectSession(start: (maps: Record<string, SideMapData>) => Pixel3DEngine): void {
  if (window === parent) return;
  function connect(event: MessageEvent) {
    if (event.source !== parent || event.data?.type !== 'pixel3d-session' || !event.ports[0]) return;
    window.removeEventListener('message', connect);
    const port = event.ports[0];
    const { action, args, sideMaps, keys } = event.data.request;
    const send = (event: string, detail = '') => port.postMessage({ event, detail });
    const focus = () => document.querySelector<HTMLCanvasElement>('canvas[data-rune-pixel-3d],canvas[data-rune-pixel]')?.focus();
    try {
      const game = start(sideMaps ?? {});
      if (!game.hasAction(action)) throw new Error('Missing game action ' + action);
      game.invoke(action, args ?? []);
      game.paused = false;
      focus();
      window.addEventListener('keydown', e => {
        if (!keys?.includes(e.code)) return;
        e.preventDefault();
        e.stopImmediatePropagation();
        if (!e.repeat) send('key', e.code);
      }, true);
      let paused = game.paused;
      port.onmessage = ({ data }) => {
        if (data === 'pause' || data === 'resume') {
          focus();
          game.paused = data === 'pause';
        }
      };
      const monitor = () => {
        if (game.paused !== paused) {
          paused = game.paused;
          send(paused ? 'paused' : 'running');
        }
        requestAnimationFrame(monitor);
      };
      monitor();
      send('ready');
    } catch (error) {
      send('error', String(error));
    }
  }
  window.addEventListener('message', connect);
}

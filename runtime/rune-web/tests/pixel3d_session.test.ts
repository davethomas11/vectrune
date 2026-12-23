import { expect, it, vi } from 'vitest';
import { connectSession } from '../src/pixel3d/session';
import type { Pixel3DEngine } from '../src/pixel3d/engine';

it('accepts a single launch from the parent and reports errors through its port', () => {
  const host = {};
  const target = new EventTarget();
  const start = vi.fn(() => ({ hasAction: () => false } as unknown as Pixel3DEngine));
  const port = { postMessage: vi.fn() };
  vi.stubGlobal('window', target);
  vi.stubGlobal('parent', host);
  const launch = (source: object) => {
    const event = Object.assign(new Event('message'), {
      source, ports: [port],
      data: { type: 'pixel3d-session', request: { action: 'missing', sideMaps: { demo: {} } } },
    });
    target.dispatchEvent(event);
  };
  try {
    connectSession(start);
    launch({});
    expect(start).not.toHaveBeenCalled();
    launch(host);
    launch(host);
    expect(start).toHaveBeenCalledExactlyOnceWith({ demo: {} });
    expect(port.postMessage).toHaveBeenCalledWith({ event: 'error', detail: 'Error: Missing game action missing' });
  } finally {
    vi.unstubAllGlobals();
  }
});

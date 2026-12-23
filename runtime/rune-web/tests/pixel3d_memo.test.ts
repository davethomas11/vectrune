import { expect, it, vi } from 'vitest';
import { withContext, type RuneContext } from '../src/context';
import { createPixel3DViewManager, drawPixel3DView } from '../src/pixel3d_view';

it('reuses a memoized frame until a draw or memo change and keeps normal restore behavior', () => {
  const manager = createPixel3DViewManager();
  const putImageData = vi.fn();
  const dataset: Record<string, string> = { pixel3dView: 'memo-test', runeMemo: 'first' };
  const canvas = {
    dataset, isConnected: true, addEventListener: vi.fn(),
    getContext: () => ({ putImageData }),
  };
  const root = { querySelectorAll: () => [canvas] } as unknown as HTMLElement;
  const context = {} as RuneContext;
  const restore = () => withContext(context, () => manager.restore(root, new Map(), context.app));
  vi.stubGlobal('ImageData', class {});
  vi.stubGlobal('document', { querySelector: () => null });
  try {
    const draw = () => drawPixel3DView('memo-test', { width: 80, height: 60, models: [] });
    draw();
    restore();
    restore();
    expect(putImageData).toHaveBeenCalledTimes(1);
    draw();
    restore();
    expect(putImageData).toHaveBeenCalledTimes(2);
    dataset.runeMemo = 'second';
    restore();
    restore();
    expect(putImageData).toHaveBeenCalledTimes(3);
    delete dataset.runeMemo;
    restore();
    restore();
    expect(putImageData).toHaveBeenCalledTimes(5);
  } finally {
    vi.unstubAllGlobals();
    manager.restore({ querySelectorAll: () => [] } as unknown as HTMLElement, new Map(), context.app);
  }
});

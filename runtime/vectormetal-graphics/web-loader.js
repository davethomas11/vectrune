// Optional Rune-Web integration; the app supplies both the module and fallback.
const mounted = new Map();
const selector = '[data-vectormetal-module]';
const declaredModules = typeof vectormetalModules === 'undefined' ? {} : vectormetalModules;

function report(host, error) {
  console.error('VectorMetal:', error);
  const status = host.querySelector('[data-vectormetal-status]');
  if (status) status.textContent = `VectorMetal unavailable: ${error instanceof Error ? error.message : String(error)}`;
}

function attach(host) {
  const canvas = host.querySelector('canvas[data-vectormetal-canvas]');
  const fallback = host.querySelector('[data-vectormetal-fallback]');
  const display = canvas?.style.getPropertyValue('display');
  const priority = canvas?.style.getPropertyPriority('display');
  const restoreCanvas = () => {
    if (!canvas) return;
    if (display) canvas.style.setProperty('display', display, priority);
    else canvas.style.removeProperty('display');
  };
  const state = { disposed: false, cleanup: null, failed: false, restoreCanvas };
  mounted.set(host, state);

  const fail = async (error) => {
    if (state.disposed || state.failed) return;
    state.failed = true;
    state.cleanup?.();
    state.cleanup = null;
    report(host, error);
    if (canvas) {
      canvas.hidden = true;
      canvas.style.setProperty('display', 'none', 'important');
    }
    if (!fallback) return;
    fallback.hidden = false;
    const url = host.dataset.vectormetalFallbackModule;
    if (!url) return;
    try {
      const module = await import(new URL(url, document.baseURI).href);
      if (state.disposed) return;
      if (typeof module.mount !== 'function') throw new TypeError('Fallback module must export mount(element, options)');
      const cleanup = await module.mount(fallback, { onError: (cause) => report(host, cause) });
      if (typeof cleanup !== 'function') throw new TypeError('Fallback mount must return a cleanup function');
      if (state.disposed) cleanup();
      else state.cleanup = cleanup;
    } catch (cause) {
      if (!state.disposed) report(host, cause);
    }
  };

  const start = async () => {
    try {
      if (!canvas) throw new Error('VectorMetal host requires a canvas with data-vectormetal-canvas');
      canvas.hidden = false;
      restoreCanvas();
      if (fallback) fallback.hidden = true;
      const status = host.querySelector('[data-vectormetal-status]');
      if (status) status.textContent = '';
      const url = host.dataset.vectormetalModule;
      if (!url) throw new Error('VectorMetal module URL is empty');
      const moduleUrl = Object.hasOwn(declaredModules, url) ? declaredModules[url] : new URL(url, document.baseURI).href;
      const module = await import(moduleUrl);
      if (state.disposed) return;
      if (typeof module.mount !== 'function') throw new TypeError('VectorMetal module must export mount(canvas, options)');
      const cleanup = await module.mount(canvas, { onError: fail });
      if (typeof cleanup !== 'function') throw new TypeError('VectorMetal mount must return a cleanup function');
      if (state.disposed || state.failed) cleanup();
      else state.cleanup = cleanup;
    } catch (error) {
      await fail(error);
    }
  };
  void start();
}

function sync() {
  for (const [host, state] of mounted) {
    if (!host.isConnected || !host.matches(selector)) {
      state.disposed = true;
      state.cleanup?.();
      state.restoreCanvas();
      mounted.delete(host);
    }
  }
  document.querySelectorAll(selector).forEach((host) => {
    if (!mounted.has(host)) attach(host);
  });
}

const observer = new MutationObserver(sync);
function start() {
  observer.observe(document.documentElement, { childList: true, subtree: true });
  sync();
}
start();
window.addEventListener('pageshow', (event) => {
  if (event.persisted) start();
});
window.addEventListener('pagehide', () => {
  observer.disconnect();
  for (const state of mounted.values()) {
    state.disposed = true;
    state.cleanup?.();
    state.restoreCanvas();
  }
  mounted.clear();
});

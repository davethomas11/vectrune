import './practice-values.js?v=1';

(() => {
  const editors = new WeakSet();
  const editorSelector = '[data-practice-editor]';

  function compilePreview(request, onCompiling) {
    return new Promise((resolve, reject) => {
      const worker = new Worker(new URL('./practice-compiler.js?v=2', import.meta.url));
      const timeout = setTimeout(() => finish(reject, new Error('The browser compiler timed out')), 15000);
      function finish(callback, result) {
        clearTimeout(timeout);
        worker.terminate();
        callback(result);
      }
      worker.onmessage = ({ data }) => {
        if (data.phase === 'compiling') onCompiling();
        else if (data.error) finish(reject, new Error(data.error));
        else finish(resolve, data.html);
      };
      worker.onerror = ({ message }) => finish(reject, new Error(message));
      worker.postMessage(request);
    });
  }

  function isolatedPreview(html, runtimePrefix, engine, attempt) {
    const scripts = new URL(runtimePrefix, location.origin).href;
    const policy = `default-src 'none'; script-src 'unsafe-inline' 'unsafe-eval' ${scripts}; worker-src blob:; style-src 'unsafe-inline'; img-src data: blob:; media-src data: blob:; form-action 'none'; base-uri 'none'`;
    const boot = `<meta http-equiv="Content-Security-Policy" content="${policy}"><script>
      (() => {
        const send = (event) => parent.postMessage({ practicePreview: true, attempt: ${attempt}, ...event }, '*');
        const engine = ${JSON.stringify(engine)};
        addEventListener('error', event => send({ message: event.message || 'A preview script failed to load.' }), true);
        addEventListener('unhandledrejection', event => send({ message: String(event.reason) }));
        addEventListener('DOMContentLoaded', () => {
          new ResizeObserver(() => send({ height: document.body.scrollHeight })).observe(document.body);
          const ready = () => engine === 'rune-web' ? Boolean(window.runeWebApp)
            : engine === 'ascii-animator' ? Boolean(document.querySelector('canvas[data-tick]'))
            : document.documentElement.dataset.runeGameState === 'ready';
          const check = () => {
            if (!ready()) return;
            observer.disconnect();
            send({ phase: 'ready' });
          };
          const observer = new MutationObserver(check);
          observer.observe(document.documentElement, { subtree: true, childList: true,
            attributes: true, attributeFilter: ['data-rune-game-state', 'data-tick'] });
          send({ phase: 'loaded' });
          check();
        }, { once: true });
      })();
    </script>`;
    return html.replace(/<head>/i, '$&' + boot);
  }

  function parseSource(text, fields) {
    const definitions = new Map(fields.map(field => [field.section + '\n' + field.name, field]));
    const values = new Map();
    let section = '';
    const structure = [];
    for (const line of text.split(/\r?\n/)) {
      const trimmed = line.trim();
      if (!trimmed || trimmed.startsWith('#')) continue;
      if (trimmed.startsWith('@')) section = trimmed;
      const assignment = line.match(/^(\s*)(\w+)\s*=\s*(.*?)\s*$/);
      const field = assignment && definitions.get(section + '\n' + assignment[2]);
      if (!field) {
        structure.push(line.trimEnd());
        continue;
      }
      if (values.has(field.name)) return null;
      values.set(field.name, assignment[3]);
      structure.push(assignment[1] + field.name + ' = <editable>');
    }
    return { structure: structure.join('\n'), values };
  }

  function mount(editor) {
    if (editors.has(editor)) return;
    editors.add(editor);
    const slug = editor.dataset.practiceEditor;
    const article = editor.closest('article');
    const starterLink = article.querySelector('[data-practice-starter]');
    const frame = article.querySelector('[data-practice-frame]');
    const overlay = article.querySelector('[data-practice-build-overlay]');
    const progress = overlay?.querySelector('[data-practice-build-message]');
    const area = editor.querySelector('[data-practice-source]');
    const controls = editor.querySelectorAll('[data-practice-action]');
    const status = editor.querySelector('[data-practice-status]');
    const sourceUrl = new URL(starterLink.href);
    const manifestUrl = new URL(sourceUrl);
    manifestUrl.pathname = manifestUrl.pathname.replace(/\.rune$/, '.json');
    const originalPreview = frame && new URL(frame.src);
    const storageKey = 'vectrune.practice.' + slug;
    let previous;
    try { previous = JSON.parse(localStorage.getItem(storageKey)); } catch {}
    let pending;
    let originalSource, originalShape, fields, version, applied, compiler;
    let compilation = 0;
    let activeRun;

    function message(key, detail) {
      status.textContent = status.dataset[key] + (detail ? ' ' + detail : '');
    }

    function showProgress(run, key) {
      message(key);
      if (run.navigate) {
        progress.textContent = status.textContent;
        if (!overlay.open) overlay.showModal();
      }
    }

    function endRun() {
      clearTimeout(activeRun?.timeout);
      activeRun = undefined;
      if (overlay?.open) overlay.close();
    }

    function scrollToGame() {
      frame.scrollIntoView({ block: 'start', behavior: 'instant' });
    }

    function finishPreview(run) {
      endRun();
      applied = run.source;
      save();
      message('updated');
      if (run.navigate) {
        frame.focus({ preventScroll: true });
        scrollToGame();
      }
    }

    function startPreview(run) {
      showProgress(run, 'starting');
      if (run.navigate) {
        run.timeout = setTimeout(() => {
          if (activeRun !== run) return;
          endRun();
          message('previewTimeout');
        }, 15000);
      }
    }

    function save() {
      try { localStorage.setItem(storageKey, JSON.stringify({ version, draft: area.value, applied })); }
      catch { /* Editing and downloads still work without storage. */ }
    }

    function setSource(text) {
      area.value = text;
      area.dispatchEvent(new Event('editor-source-change', { bubbles: true }));
    }

    function collectEdits(text) {
      const result = parseSource(text, fields);
      if (!result || result.structure !== originalShape.structure) return { error: 'limited' };
      const changed = new Map();
      for (const field of fields) {
        const literal = result.values.get(field.name);
        const value = window.__RunePractice.parseValue(field, literal);
        if (value === undefined) return { error: 'invalid', field: field.name };
        if (value !== field.default) changed.set(field.name, literal);
      }
      return { changed };
    }

    function showPreview(changed, restart) {
      const url = new URL(originalPreview);
      for (const [key, literal] of changed) url.searchParams.set('edit.' + key, literal);
      if (restart) url.searchParams.set('run', String(Date.now()));
      frame.src = url.href;
      return url.href;
    }

    async function runCompiled(source, navigate = true) {
      endRun();
      const run = { attempt: ++compilation, source, navigate };
      activeRun = run;
      const runtimePrefix = new URL('../runtime/', originalPreview).pathname;
      showProgress(run, 'compilerLoading');
      try {
        const html = await compilePreview({ ...compiler, source, runtimePrefix }, () => {
          if (activeRun === run && editor.isConnected) showProgress(run, 'compiling');
        });
        if (activeRun !== run || !editor.isConnected) return;
        startPreview(run);
        frame.setAttribute('sandbox', 'allow-scripts');
        frame.srcdoc = isolatedPreview(html, runtimePrefix, compiler.engine, run.attempt);
      } catch (error) {
        if (activeRun === run && editor.isConnected) {
          endRun();
          message('compileError', error.message);
        }
      }
    }

    async function load(url, convert) {
      const response = await fetch(url);
      if (!response.ok) throw Error('Could not load practice file');
      return response[convert]();
    }

    function initialize() {
      if (pending) return;
      message('loading');
      pending = Promise.all([load(sourceUrl, 'text'), load(manifestUrl, 'json')]).then(([source, manifest]) => {
        if (!editor.isConnected) return;
        originalSource = source;
        ({ fields, version } = manifest);
        if (frame && manifest.compiler) {
          compiler = { moduleUrl: new URL(manifest.compiler, manifestUrl).href, engine: manifest.engine };
          editor.querySelector('[data-practice-literal-help]').hidden = true;
          editor.querySelector('[data-practice-compiled-help]').hidden = false;
          editor.querySelector('[data-practice-compiler-note]').hidden = false;
        }
        originalShape = parseSource(source, fields);
        const saved = previous?.version === version ? previous : null;
        setSource(typeof saved?.draft === 'string' ? saved.draft : source);
        area.readOnly = false;
        controls.forEach(button => { button.disabled = false; });
        const label = editor.querySelector('[data-practice-fields]');
        if (label && !compiler) {
          label.textContent = fields.map(field => {
            const range = field.kind === 'color' ? '"#RRGGBB"' : `${field.min}–${field.max}`;
            return `${field.name} (${range})`;
          }).join(' · ');
          label.parentElement.hidden = false;
        }
        if (frame && typeof saved?.applied === 'string') {
          if (compiler && saved.applied !== source) {
            applied = saved.applied;
            runCompiled(applied, false);
            return;
          }
          const result = collectEdits(saved.applied);
          if (result.changed) {
            applied = saved.applied;
            if (result.changed.size) showPreview(result.changed, false);
          }
        }
        message(area.value === (applied ?? source) ? 'ready' : 'dirty');
      }).catch(() => {
        pending = null;
        message('unavailable');
      });
    }

    editor.addEventListener('toggle', () => { if (editor.open) initialize(); });
    if (editor.open || (frame && previous?.applied)) initialize();

    area.addEventListener('input', () => {
      save();
      if (!activeRun) message('dirty');
    });
    editor.addEventListener('click', event => {
      const action = event.target.closest('[data-practice-action]')?.dataset.practiceAction;
      if (!action || !originalSource) return;
      if (action === 'download') {
        const url = URL.createObjectURL(new Blob([area.value], { type: 'text/plain;charset=utf-8' }));
        const link = document.createElement('a');
        link.href = url;
        link.download = slug + '.rune';
        link.click();
        setTimeout(() => URL.revokeObjectURL(url), 1000);
      } else if (action === 'reset') {
        ++compilation;
        endRun();
        setSource(originalSource);
        applied = undefined;
        save();
        if (frame) {
          frame.setAttribute('sandbox', 'allow-scripts allow-same-origin');
          showPreview(new Map(), true);
          frame.removeAttribute('srcdoc');
        }
        message('reset');
        area.focus();
      } else if (action === 'run' && frame) {
        if (compiler) {
          runCompiled(area.value);
          return;
        }
        const result = collectEdits(area.value);
        if (result.error) {
          message(result.error, result.field);
          return;
        }
        const run = { source: area.value, navigate: true };
        activeRun = run;
        startPreview(run);
        run.url = showPreview(result.changed, true);
      }
    });
    overlay?.addEventListener('cancel', () => {
      if (!activeRun) return;
      activeRun.navigate = false;
      clearTimeout(activeRun.timeout);
    });
    frame?.addEventListener('load', () => {
      if (activeRun?.url && frame.contentDocument?.URL === activeRun.url) finishPreview(activeRun);
    });
    frame?.addEventListener('practice-preview-event', ({ detail }) => {
      if (detail.attempt !== compilation) return;
      if (typeof detail.message === 'string') {
        endRun();
        message('compileError', detail.message.slice(0, 1000));
      } else if (activeRun?.attempt === detail.attempt) {
        if (detail.phase === 'loaded' && activeRun.navigate) scrollToGame();
        if (detail.phase === 'ready') finishPreview(activeRun);
      }
    });
  }

  function setup() {
    const root = document.getElementById('app');
    if (!root) return;
    const scan = () => root.querySelectorAll(editorSelector).forEach(mount);
    new MutationObserver(scan).observe(root, { childList: true, subtree: true });
    scan();
    window.addEventListener('message', event => {
      if (event.origin !== 'null' || event.data?.practicePreview !== true) return;
      const frame = Array.from(root.querySelectorAll('iframe[data-practice-frame][srcdoc]'))
        .find(candidate => candidate.contentWindow === event.source);
      if (!frame) return;
      if (Number.isFinite(event.data.height)) {
        frame.style.height = `${Math.max(200, Math.min(1600, event.data.height + 2))}px`;
      } else {
        frame.dispatchEvent(new CustomEvent('practice-preview-event', { detail: event.data }));
      }
    });
  }

  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', setup, { once: true });
  else setup();
})();

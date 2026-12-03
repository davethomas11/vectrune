// Keep each game's state while switching between play and its source files.
(() => {
  const instances = new WeakMap();
  const readyHandlers = new WeakMap();
  let nextId = 0;
  window.addEventListener('message', event => {
    if (event.origin === location.origin && event.data?.type === 'rune-game-ready' && event.source) {
      readyHandlers.get(event.source)?.();
    }
  });

  function setAttr(el, name, value) {
    if (el && el.getAttribute(name) !== value) el.setAttribute(name, value);
  }

  function removeAttr(el, name) {
    if (el && el.hasAttribute(name)) el.removeAttribute(name);
  }

  function enhanceGames() {
    document.querySelectorAll('.web-example[data-game="true"]').forEach(example => {
      const tabs = [...example.querySelectorAll('[data-example-tab]')];
      const panels = [example.querySelector('.example-game-panel'), example.querySelector('.example-source-panel')];
      const iframe = example.querySelector('.example-preview');
      if (!iframe || !panels[0]) return;

      const existing = instances.get(example);
      if (existing) {
        if (existing.iframe === iframe && existing.tab0 === tabs[0] && existing.panel0 === panels[0]) {
          existing.reapply();
          return;
        }
        existing.cleanup();
      }

      const id = `game-example-${++nextId}`;
      let activeIndex = 0;
      let resize;

      function applyTabChrome() {
        tabs.forEach((tab, index) => {
          const panel = panels[index];
          const tabId = `${id}-tab-${index}`;
          const panelId = `${id}-panel-${index}`;
          if (tab.id !== tabId) tab.id = tabId;
          if (panel) {
            if (panel.id !== panelId) panel.id = panelId;
            setAttr(tab, 'aria-controls', panelId);
            setAttr(panel, 'role', 'tabpanel');
            setAttr(panel, 'aria-labelledby', tabId);
          }
        });
      }

      function select(index, focus = false) {
        activeIndex = index;
        if (!tabs[index]) return;
        if (example.dataset.activeTab !== tabs[index].dataset.exampleTab) {
          example.dataset.activeTab = tabs[index].dataset.exampleTab;
        }
        tabs.forEach((tab, i) => {
          setAttr(tab, 'aria-selected', String(i === index));
          if (tab.tabIndex !== (i === index ? 0 : -1)) tab.tabIndex = i === index ? 0 : -1;
          if (panels[i] && panels[i].hidden !== (i !== index)) panels[i].hidden = i !== index;
        });
        if (focus) tabs[index].focus();
        if (index === 0) requestAnimationFrame(() => resize?.());
      }

      applyTabChrome();
      tabs.forEach((tab, index) => {
        tab.addEventListener('click', () => select(index));
        tab.addEventListener('keydown', event => {
          let target;
          if (event.key === 'ArrowRight' || event.key === 'ArrowLeft') target = 1 - index;
          if (event.key === 'Home') target = 0;
          if (event.key === 'End') target = tabs.length - 1;
          if (target === undefined) return;
          event.preventDefault();
          select(target, true);
        });
      });
      select(0);

      // Same-origin exports let the cabinet grow when menus, touch controls,
      // fonts or responsive layouts change, without an inner scrollbar.
      setAttr(iframe, 'scrolling', 'no');
      let observer;
      let loaded = false, ready = false, problemKind = null, retiredDocument = null, legacyDocument = null;
      let poll = 0, slowTimer = 0;
      const loader = example.querySelector('.game-loader');
      const status = example.querySelector('.game-load-status');
      const progress = example.querySelector('.game-load-progress');
      const retry = example.querySelector('.game-load-retry');
      function documentForGame() {
        try {
          const doc = iframe.contentDocument;
          return doc && doc !== retiredDocument && doc.URL !== 'about:blank' ? doc : null;
        } catch { return null; }
      }
      function stopWaiting() { clearInterval(poll); clearTimeout(slowTimer); }
      function applyReadyState() {
        if (example.dataset.loadState !== 'ready') example.dataset.loadState = 'ready';
        setAttr(panels[0], 'aria-busy', 'false');
        removeAttr(iframe, 'inert');
        removeAttr(iframe, 'aria-hidden');
        removeAttr(iframe, 'tabindex');
        if (loader && !loader.hidden) loader.hidden = true;
        resize?.();
      }
      function reveal(doc) {
        if (!loaded || !iframe.isConnected || doc !== documentForGame()) return;
        stopWaiting();
        ready = true;
        problemKind = null;
        applyReadyState();
      }
      function checkReady() {
        if (!iframe.isConnected) { stopWaiting(); observer?.disconnect(); return; }
        const doc = documentForGame();
        if (!doc) return;
        if (!loaded && (doc.readyState === 'complete' || doc.documentElement.dataset.runeGameState === 'ready')) {
          loaded = true;
          retiredDocument = null;
          fit();
        }
        if (!loaded) return;
        if (doc.documentElement.dataset.runeGameState === 'ready') { reveal(doc); return; }
        if (doc.documentElement.dataset.runeGameState === 'loading' || legacyDocument === doc) return;
        // An older cached export has no handshake. Let navigation settle on the
        // host's clock; covered child frames can be throttled by the browser.
        const win = iframe.contentWindow;
        if (win.__RunePixel || win.__RunePixel3D || win.__RuneSprite2D || win.runeWebApp) {
          legacyDocument = doc;
          requestAnimationFrame(() => requestAnimationFrame(() => reveal(doc)));
        }
      }
      function showProblem(kind) {
        if (ready) return;
        problemKind = kind;
        if (example.dataset.loadState !== kind) example.dataset.loadState = kind;
        if (status) {
          const nextText = kind === 'slow' ? status.dataset.slow : status.dataset.failed;
          if (status.textContent !== nextText) status.textContent = nextText;
        }
        if (progress) progress.hidden = kind === 'error';
        if (retry) retry.hidden = false;
        setAttr(panels[0], 'aria-busy', kind === 'slow' ? 'true' : 'false');
      }
      function startWaiting() {
        stopWaiting();
        ready = false;
        problemKind = null;
        // Render behind the opaque loading panel: hiding the iframe itself can
        // suspend WebKit's first animation frame and prevent its ready signal.
        if (example.dataset.loadState !== 'loading') example.dataset.loadState = 'loading';
        setAttr(panels[0], 'aria-busy', 'true');
        setAttr(iframe, 'inert', '');
        setAttr(iframe, 'aria-hidden', 'true');
        if (iframe.tabIndex !== -1) iframe.tabIndex = -1;
        if (loader) loader.hidden = false;
        if (status) status.textContent = status.dataset.loading;
        if (progress) progress.hidden = false;
        if (retry) retry.hidden = true;
        poll = setInterval(checkReady, 100);
        slowTimer = setTimeout(() => showProblem('slow'), 30000);
      }
      function fit() {
        observer?.disconnect();
        const body = documentForGame()?.body;
        if (!body) return;
        body.classList.add('rune-embedded-game');
        resize = () => {
          if (!iframe.isConnected) {
            observer.disconnect();
            return;
          }
          if (body.ownerDocument !== documentForGame() || example.dataset.loadState !== 'ready' ||
              panels[0].hidden || iframe.classList.contains('iframe-fullscreen')) return;
          const style = iframe.contentWindow.getComputedStyle(body);
          const margin = parseFloat(style.marginTop) + parseFloat(style.marginBottom);
          const border = getComputedStyle(iframe);
          const chrome = parseFloat(border.borderTopWidth) + parseFloat(border.borderBottomWidth);
          const height = Math.ceil(Math.max(body.scrollHeight, body.getBoundingClientRect().height) + margin + chrome);
          if (height > 2 && iframe.style.height !== `${height}px`) iframe.style.height = `${height}px`;
        };
        // Resize outside observer delivery so changing the iframe's viewport
        // cannot trigger a nested layout notification in Safari.
        let resizePending = false;
        observer = new ResizeObserver(() => {
          if (resizePending) return;
          resizePending = true;
          requestAnimationFrame(() => { resizePending = false; resize(); });
        });
        observer.observe(body);
        resize();
        iframe.contentDocument.fonts.ready.then(resize);
      }
      function onLoad() {
        if (!documentForGame()) return;
        loaded = true;
        retiredDocument = null;
        fit();
        checkReady();
      }
      function reapply() {
        applyTabChrome();
        select(activeIndex);
        setAttr(iframe, 'scrolling', 'no');
        if (ready && documentForGame()) {
          applyReadyState();
        } else if (problemKind) {
          showProblem(problemKind);
        } else {
          checkReady();
        }
      }
      function cleanup() {
        stopWaiting();
        observer?.disconnect();
      }

      instances.set(example, { iframe, tab0: tabs[0], panel0: panels[0], reapply, cleanup });
      if (iframe.contentWindow) readyHandlers.set(iframe.contentWindow, checkReady);
      iframe.addEventListener('load', onLoad);
      iframe.addEventListener('error', () => { clearTimeout(slowTimer); showProblem('error'); });
      retry?.addEventListener('click', () => {
        retiredDocument = iframe.contentDocument;
        legacyDocument = null;
        loaded = false;
        observer?.disconnect();
        startWaiting();
        iframe.src = iframe.src;
      });
      startWaiting();
      if (documentForGame()?.readyState === 'complete') onLoad();
    });
  }

  let scheduled = false;
  new MutationObserver(() => {
    if (scheduled) return;
    scheduled = true;
    requestAnimationFrame(() => {
      scheduled = false;
      enhanceGames();
    });
  }).observe(document.documentElement, { childList: true, subtree: true, attributes: true, attributeFilter: ['data-load-state', 'inert', 'id'] });
  enhanceGames();
})();

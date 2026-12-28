// Teaching-site navigation: keep focus, anchors, history and lazy routes in sync.
(() => {
  function setup() {
    const root = document.getElementById('app');
    if (!root) return;
    let pending = null;
    let queued = false;
    const narrow = matchMedia('(max-width: 900px)');
    const base = (document.querySelector('meta[name="rune-base-path"]')?.content || '').replace(/\/$/, '');
    history.scrollRestoration = 'manual';

    // Measure the embedded document, so a wrapped row of controls expands the
    // teaching page instead of adding a second scroll area inside it.
    const demoFrameSelector = '.ascii-demo iframe, iframe[data-practice-frame]';
    const demoFrames = new Map();
    let practiceEditorRequested = false;
    function loadPracticeEditor() {
      const editor = root.querySelector('[data-practice-editor]');
      if (practiceEditorRequested || !editor) return;
      practiceEditorRequested = true;
      import('./practice-editor.js?v=4').catch(() => {
        practiceEditorRequested = false;
        const status = editor.querySelector('[data-practice-status]');
        status.textContent = status.dataset.unavailable;
      });
    }
    loadPracticeEditor();
    function fitDemo(frame) {
      const body = frame.contentDocument?.body;
      const previous = demoFrames.get(frame);
      if (!body) {
        previous?.observer.disconnect();
        demoFrames.delete(frame);
        return;
      }
      if (previous?.body === body || !body.querySelector('main')) return;
      previous?.observer.disconnect();
      function resize() {
        const height = `${Math.ceil(body.getBoundingClientRect().height) + 2}px`;
        if (frame.style.height !== height) frame.style.height = height;
      }
      const observer = new ResizeObserver(resize);
      observer.observe(body);
      observer.observe(frame);
      demoFrames.set(frame, { body, observer });
      resize();
    }
    document.addEventListener('load', event => {
      if (event.target.matches?.(demoFrameSelector)) fitDemo(event.target);
    }, true);
    root.querySelectorAll(demoFrameSelector).forEach(fitDemo);

    // The compiler leaves the initial route inline and describes the other
    // routes as LazyRoute nodes. Let Rune own state/history and chunk caching,
    // but defer the site's render until the selected route is available.
    const app = window.runeWebApp;
    const tree = window.__RuneWeb?.ctx().pageTree;
    const chunks = new Map();
    function collectChunks(node) {
      if (!node || typeof node !== 'object') return;
      if (node.LazyRoute) chunks.set(node.LazyRoute.route.toLowerCase(), node.LazyRoute.chunk_url);
      for (const value of Object.values(node)) {
        if (Array.isArray(value)) value.forEach(collectChunks);
        else if (value && typeof value === 'object') collectChunks(value);
      }
    }
    collectChunks(tree);
    let waitingRoute = null;
    let failedRoute = null;
    let attempt = 0;
    let transition = 0;
    let loadingTimer = 0;
    function status(kind) {
      const box = root.querySelector('.route-load-status');
      if (!box) return;
      box.hidden = !kind;
      if (!kind) return;
      box.querySelector('.route-load-message').textContent =
        app.state.i18n.Nav[kind === 'error' ? 'loading_page_failed' : 'loading_page'];
      box.querySelector('.route-load-retry').hidden = kind !== 'error';
    }
    function clearLoading() {
      ++attempt;
      waitingRoute = null;
      clearTimeout(loadingTimer);
      status(null);
    }
    if (app && tree && app.loadChunk) {
      const render = app.render;
      app.render = function (...args) {
        const route = String(app.state.activePage || 'home').toLowerCase();
        const url = chunks.get(route);
        if (url && !app.loadedChunks[route]) {
          if (failedRoute === route || waitingRoute === route) return;
          clearLoading();
          failedRoute = null;
          waitingRoute = route;
          const currentAttempt = attempt;
          loadingTimer = setTimeout(() => {
            if (attempt === currentAttempt) status('loading');
          }, 300);
          app.loadChunk(route, url).then(data => {
            if (attempt !== currentAttempt || app.state.activePage.toLowerCase() !== route) return;
            if (!data) {
              waitingRoute = null;
              failedRoute = route;
              clearTimeout(loadingTimer);
              status('error');
            }
          });
          return;
        }
        clearLoading();
        failedRoute = null;
        const previousMain = root.querySelector('main[data-route]');
        const previousRoute = previousMain?.dataset.route;
        const entering = previousMain?.classList.contains('route-enter');
        const result = render.apply(this, args);
        const main = root.querySelector('main[data-route]');
        if (main && previousRoute && main.dataset.route !== previousRoute) {
          if (!pending) {
            pending = { route: main.dataset.route, anchor: location.hash === '#app' ? '' : location.hash };
          }
          schedule();
        }
        if (main && previousRoute && main.dataset.route !== previousRoute &&
            !matchMedia('(prefers-reduced-motion: reduce)').matches) {
          const currentTransition = ++transition;
          main.classList.add('route-enter');
          setTimeout(() => {
            if (transition === currentTransition) main.classList.remove('route-enter');
          }, 450);
        } else if (main && entering && main.dataset.route === previousRoute) {
          main.classList.add('route-enter');
        }
        return result;
      };
      root.addEventListener('click', event => {
        if (!event.target.closest('.route-load-retry')) return;
        failedRoute = null;
        app.render();
      });
    }

    function setMobileMenu(open) {
      const header = root.querySelector('.site-header');
      const toggle = header?.querySelector('.navigation-toggle');
      if (!header || !toggle) return;
      header.dataset.mobileMenu = String(open);
      toggle.setAttribute('aria-expanded', String(open));
      if (!open) closeCategory();
    }

    function closeCategory() {
      const category = root.querySelector('#site-navigation .menu-category[open]');
      if (category) category.open = false;
      return category;
    }

    function closeMenu() {
      setMobileMenu(false);
    }

    // Rune-Web can replace the header when it renders a route. Delegate events
    // and look up the current elements when handling navigation.
    root.addEventListener('click', event => {
      const toggle = event.target.closest('.navigation-toggle');
      if (toggle) setMobileMenu(toggle.getAttribute('aria-expanded') !== 'true');
    });
    function dismissOutsideMenu(event) {
      if (!event.target.closest('#site-navigation, .navigation-toggle')) closeMenu();
    }
    document.addEventListener('pointerdown', dismissOutsideMenu);
    document.addEventListener('focusin', dismissOutsideMenu);
    narrow.addEventListener('change', closeMenu);

    function scrollInstant(left, top) {
      const html = document.documentElement;
      const prev = html.style.scrollBehavior;
      html.style.scrollBehavior = 'auto';
      window.scrollTo(left, top);
      html.scrollLeft = left;
      html.scrollTop = top;
      if (document.body) {
        document.body.scrollLeft = left;
        document.body.scrollTop = top;
      }
      html.style.scrollBehavior = prev;
    }
    function savePosition() {
      if (!pending) history.replaceState({ ...history.state, sitePosition: [scrollX, scrollY] }, '', location.href);
    }
    function finish() {
      queued = false;
      const main = root.querySelector('main[data-route]');
      const recovery = main?.querySelector('.not-found a');
      if (recovery) {
        const locale = location.pathname.slice(base.length).split('/')[1];
        recovery.href = base + (locale === 'fr' || locale === 'es' ? `/${locale}/` : '/');
      }
      if (!pending || !main || main.dataset.route !== pending.route || main.querySelector('.rune-lazy-placeholder')) return;
      // A same-page action can queue its render after this frame callback.
      if (main.dataset.section !== window.runeWebApp?.state.activeSection) return;
      const navigation = pending;
      pending = null;
      let target = main.querySelector('h1') || main;
      if (navigation.anchor) {
        try { target = document.getElementById(decodeURIComponent(navigation.anchor.slice(1))) || target; } catch (_) { /* Use page title. */ }
      }
      target.setAttribute('tabindex', '-1');
      target.focus({ preventScroll: true });
      if (navigation.position) {
        scrollInstant(navigation.position[0], navigation.position[1]);
      } else if (navigation.anchor) {
        const html = document.documentElement;
        const prev = html.style.scrollBehavior;
        html.style.scrollBehavior = 'auto';
        target.scrollIntoView({ block: 'start', behavior: 'auto' });
        html.style.scrollBehavior = prev;
      } else {
        scrollInstant(0, 0);
        requestAnimationFrame(() => {
          if (!pending && (window.scrollY > 0 || document.documentElement.scrollTop > 0)) {
            scrollInstant(0, 0);
          }
        });
      }
      savePosition();
    }
    function schedule() {
      loadPracticeEditor();
      for (const [frame, { observer }] of demoFrames) {
        if (!frame.isConnected) {
          observer.disconnect();
          demoFrames.delete(frame);
        }
      }
      root.querySelectorAll(demoFrameSelector).forEach(fitDemo);
      if (!queued) { queued = true; requestAnimationFrame(finish); }
    }
    document.addEventListener('click', event => {
      if (event.ctrlKey || event.metaKey || event.shiftKey || event.altKey || event.button !== 0) return;
      const link = event.target.closest('a');
      if (!link || link.target === '_blank') return;
      if (link.closest('#site-navigation')) closeMenu();
      const action = link.getAttribute('data-on-click');
      if (!action) return;
      const route = action.match(/^navigate\('([^']+)'\)/)?.[1]
        || (action.startsWith('navigateSection(') ? 'home' : null)
        || (action.startsWith('openExample(') ? 'examples' : null)
        || (action.startsWith('openApiStudio(') ? 'api-studio' : null);
      if (!route) return;
      savePosition();
      const anchor = new URL(link.href).hash;
      // Rune owns route and fragment updates. Focus moves after rendering.
      if (anchor) event.preventDefault();
      pending = { route, anchor: anchor === '#app' ? '' : anchor };
      schedule();
    }, true);
    document.addEventListener('keydown', event => {
      if (event.key !== 'Escape') return;
      const language = root.querySelector('.language-control[open]');
      if (language) {
        language.open = false;
        language.querySelector('summary').focus();
        return;
      }
      const disclosure = document.activeElement?.closest('.menu-category[open] .nav-disclosure[open]');
      if (disclosure) {
        disclosure.open = false;
        disclosure.querySelector('summary').focus({ preventScroll: true });
        return;
      }
      const category = closeCategory();
      if (category) {
        category.querySelector('summary').focus({ preventScroll: true });
      } else {
        const toggle = root.querySelector('.navigation-toggle[aria-expanded="true"]');
        if (toggle) {
          closeMenu();
          toggle.focus({ preventScroll: true });
        }
      }
    });
    function restoreNavigation(position) {
      closeMenu();
      // A new native fragment link has no saved position. Honor its anchor;
      // actual Back/Forward entries can restore their recorded position.
      pending = { route: window.runeWebApp?.state.activePage || 'home', position: position || (location.hash ? null : [0, 0]), anchor: location.hash };
      schedule();
    }
    window.addEventListener('popstate', event => restoreNavigation(event.state?.sitePosition));
    window.addEventListener('hashchange', () => {
      if (!pending) restoreNavigation(history.state?.sitePosition);
    });
    let saving = false;
    window.addEventListener('scroll', () => {
      if (!saving) requestAnimationFrame(() => { saving = false; savePosition(); });
      saving = true;
    }, { passive: true });
    window.addEventListener('pagehide', savePosition);
    new MutationObserver(schedule).observe(root, {
      childList: true, subtree: true, attributes: true, attributeFilter: ['data-section'],
    });
    const route = window.runeWebApp?.state.activePage || 'home';
    if (history.state?.sitePosition) pending = { route, position: history.state.sitePosition, anchor: location.hash };
    else if (location.hash) pending = { route, anchor: location.hash };
    schedule();
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', setup, { once: true });
  else setup();
})();

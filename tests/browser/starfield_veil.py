"""Exercise the landing-page nebula in Canvas 2D and WebGPU browsers."""
from pathlib import Path

from playwright.sync_api import sync_playwright


ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / 'teaching_website/starfield-veil.js'

SETUP = """
Object.defineProperty(navigator, 'gpu', {value: undefined, configurable: true});
let clock = 0;
let callbacks = new Map();
let nextId = 0;
window.requestAnimationFrame = callback => {
  const id = ++nextId;
  callbacks.set(id, callback);
  return id;
};
window.cancelAnimationFrame = id => callbacks.delete(id);
performance.now = () => clock;
window.stepFrames = count => {
  for (let i = 0; i < count; i++) {
    clock += 50;
    window.gradients = [];
    window.strokes = [];
    window.lines = [];
    const pending = callbacks;
    callbacks = new Map();
    for (const callback of pending.values()) callback(clock);
  }
};
window.pendingFrames = () => callbacks.size;
window.gradients = [];
window.strokes = [];
window.lines = [];
for (const name of ['moveTo', 'lineTo']) {
  const original = CanvasRenderingContext2D.prototype[name];
  CanvasRenderingContext2D.prototype[name] = function(x, y) {
    window.lines.push([name, x, y]);
    return original.call(this, x, y);
  };
}
const stroke = CanvasRenderingContext2D.prototype.stroke;
CanvasRenderingContext2D.prototype.stroke = function(...args) {
  window.strokes.push({style: this.strokeStyle, width: this.lineWidth});
  return stroke.apply(this, args);
};
const gradient = CanvasRenderingContext2D.prototype.createRadialGradient;
CanvasRenderingContext2D.prototype.createRadialGradient = function(...args) {
  const record = {args, stops: []};
  window.gradients.push(record);
  const result = gradient.apply(this, args);
  const addStop = result.addColorStop.bind(result);
  result.addColorStop = (offset, color) => {
    record.stops.push([offset, color]);
    addStop(offset, color);
  };
  return result;
};
"""

HTML = """
<div class="app-layout" data-route="home">
  <section class="starfield-veil">
    <canvas data-starfield-veil-canvas style="width: 800px; height: 500px"></canvas>
    <h1 class="veil-wordmark"><span class="wm-v">V</span><span>ECT</span><span class="wm-r">R</span><span>UNE</span></h1>
  </section>
  <span data-veil-mode></span>
</div>
"""


def new_page(browser, reduced_motion):
    context = browser.new_context(reduced_motion=reduced_motion)
    page = context.new_page()
    page.add_init_script(SETUP)
    page.goto('about:blank')
    page.set_content(HTML)
    page.add_script_tag(path=str(SCRIPT))
    page.wait_for_function("document.querySelector('[data-veil-mode]').textContent === 'Canvas 2D fallback'")
    return context, page


def frame(page, count=1):
    return page.evaluate("""count => {
      window.gradients = [];
      window.stepFrames(count);
      return window.gradients;
    }""", count)


def check_webgpu(playwright):
    browser = playwright.chromium.launch(args=[
        '--enable-unsafe-webgpu', '--use-angle=swiftshader', '--enable-unsafe-swiftshader',
    ])
    for reduced in ('no-preference', 'reduce'):
        context = browser.new_context(reduced_motion=reduced)
        page = context.new_page()
        page.route('https://starfield.test/', lambda route: route.fulfill(body=HTML, content_type='text/html'))
        page.goto('https://starfield.test/')
        if not page.evaluate('async () => !!(navigator.gpu && await navigator.gpu.requestAdapter())'):
            print('WebGPU adapter unavailable; skipping WebGPU checks')
            context.close()
            break
        page.evaluate("""() => {
          window.shaderModules = [];
          const create = GPUDevice.prototype.createShaderModule;
          GPUDevice.prototype.createShaderModule = function(descriptor) {
            const module = create.call(this, descriptor);
            window.shaderModules.push(module);
            return module;
          };
          window.frames = [];
          const write = GPUQueue.prototype.writeBuffer;
          GPUQueue.prototype.writeBuffer = function(buffer, offset, data, ...rest) {
            if (data instanceof ArrayBuffer && data.byteLength === 96 + 28 * 16) {
              const frame = new Float32Array(data);
              window.frames.push({time: frame[4], lightning: frame[10], shape: frame[11],
                placement: Array.from(frame.slice(12, 15)), energy: Array.from(frame.slice(16, 22)),
                segments: Array.from(frame.slice(24))});
            }
            return write.call(this, buffer, offset, data, ...rest);
          };
        }""")
        page.add_script_tag(path=str(SCRIPT))
        page.wait_for_function("document.querySelector('[data-veil-mode]').textContent.startsWith('WebGPU')")
        page.wait_for_function('frames.length > 0')
        errors = page.evaluate("""async () => {
          const infos = await Promise.all(shaderModules.map(module => module.getCompilationInfo()));
          return infos.flatMap(info => [...info.messages]
            .filter(message => message.type === 'error').map(message => message.message));
        }""")
        assert not errors, errors
        if reduced == 'reduce':
            page.evaluate("window.dispatchEvent(new Event('focus'))")
            page.wait_for_function('frames.length > 1')
            assert page.evaluate('frames.every(frame => frame.time === 0 && frame.lightning === 0 && frame.energy[3] === 0)')
        else:
            page.wait_for_function('frames.some(frame => frame.lightning > 0.8)')
            page.wait_for_function('frames.some(frame => frame.shape === 2 && frame.lightning > 0.8)')
            page.wait_for_function('frames.some(frame => frame.time > 5.2 && frame.lightning === 0)')
            page.wait_for_function('frames.some(frame => frame.energy[3] > 0.8)')
            assert page.evaluate('frames.some(frame => frame.energy[3] > 0.8 && frame.energy[0] < 0.4)')
            assert page.evaluate('frames.some(frame => frame.shape === 0 && frame.lightning > 0.8)')
            assert page.evaluate('frames.some(frame => frame.shape === 1 && frame.lightning > 0.8)')
            assert page.evaluate('frames.some(frame => frame.segments.filter(v => v !== 0).length > 40)')
            assert page.evaluate("""() => {
              const left = frames.find(f => f.shape === 0 && f.lightning > 0.8).placement;
              const snap = frames.find(f => f.shape === 1 && f.lightning > 0.8).placement;
              const right = frames.find(f => f.shape === 2 && f.lightning > 0.8).placement;
              return left[0] < 0.4 && right[0] > 0.6 && left.every((v, i) => v === snap[i])
                && left[1] >= 0.3 && left[1] <= 0.7 && left[2] >= 0.65 && left[2] <= 1.45;
            }""")
        context.close()
    browser.close()


def main():
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch()
        context, page = new_page(browser, 'no-preference')
        assert page.locator('.veil-wordmark > span').count() == 4
        shine = page.locator('.wm-v')
        assert shine.evaluate('e => e.getAnimations().length') == 1
        positions = shine.evaluate("""e => {
          const animation = e.getAnimations()[0];
          animation.pause();
          animation.currentTime = 0;
          const start = getComputedStyle(e).backgroundPosition;
          animation.currentTime = 1500;
          const middle = getComputedStyle(e).backgroundPosition;
          return [start, middle];
        }""")
        assert positions[0] != positions[1], 'The wordmark shine should move independently'
        initial = frame(page)
        assert len(initial) == 3
        frame(page, 40)
        early_lines = page.evaluate('window.lines')
        assert 0 < len(early_lines) < 40, 'Lightning should begin as a partial arc'
        strike = frame(page, 4)
        assert len(strike) == 4, 'A localized lightning glow should appear'
        glow_alpha = float(strike[3]['stops'][0][1].split(',')[-1].strip(' )'))
        assert 0.1 < glow_alpha <= 0.20, 'The lightning glow should remain subtle but visible'
        assert len(page.evaluate('window.strokes')) == 2, 'The strike should have a colored bolt and bright core'
        lines = page.evaluate('window.lines')
        segments = [(lines[i][1:], lines[i + 1][1:]) for i in range(0, len(lines), 2)]
        assert len(segments) >= 20, 'The bolt should contain many segments'
        assert len(lines) > len(early_lines), 'Lightning should grow outward before reaching full size'
        starts = [tuple(start) for start, _ in segments]
        assert any(start != (0, 0) and starts.count(start) > 1 for start in starts), \
            'Lightning should branch away from its origin'
        assert strike[3]['args'][0] < 400 and strike[3]['stops'][0][1].startswith('rgba(56, 191, 214,'), \
            'The left strike should illuminate the teal clouds'
        assert initial[0]['args'] != strike[0]['args'], 'Clouds should move'
        assert initial[0]['stops'][0] != strike[0]['stops'][0], 'Lighting should change'
        lingering = frame(page, 6)
        assert len(lingering) == 4 and page.evaluate('window.strokes.length') == 0, \
            'The cloud glow should linger after the bolt fades'
        second_snap = frame(page, 6)
        assert len(second_snap) == 4 and page.evaluate('window.lines') != lines, \
            'The same flash should contain a second, different arc'
        assert second_snap[3]['args'] == strike[3]['args'], 'Snaps in a burst should share a location and size'
        after = frame(page, 8)
        assert len(after) == 3 and page.evaluate('window.strokes.length') == 0, \
            'The lightning and glow should fade between strikes'
        warm_strike = frame(page, 20)
        assert len(warm_strike) == 4 and warm_strike[3]['args'][0] > 400
        assert warm_strike[3]['stops'][0][1].startswith('rgba(255, 125, 74,'), \
            'The right strike should illuminate the warm clouds'
        frame(page, 20)

        page.evaluate("Object.defineProperty(document, 'hidden', {value: true, configurable: true})")
        assert frame(page, 200) == [], 'Hidden pages should not render'
        page.evaluate("Object.defineProperty(document, 'hidden', {value: false, configurable: true})")
        resumed = frame(page)
        assert len(resumed) == 3, 'Hidden time should not advance the lightning'
        next_strike = frame(page, 139)
        assert len(next_strike) == 4
        assert page.evaluate('window.lines') != lines, 'Each strike should take a different path'
        placements = [strike[3]['args'], warm_strike[3]['args'], next_strike[3]['args']]
        for _ in range(6):
            placements.append(frame(page, 40)[3]['args'])
            placements.append(frame(page, 160)[3]['args'])
        assert len({round(p[0], 2) for p in placements}) >= 8, 'Strikes should vary horizontally'
        assert len({round(p[1], 2) for p in placements}) >= 8, 'Strikes should vary vertically'
        assert len({round(p[5], 2) for p in placements}) >= 8, 'Strikes should vary in size'
        assert all(0.13 <= p[0] / 800 <= 0.87 and 0.30 <= p[1] / 500 <= 0.70
                   and 0.65 <= p[5] / 150 <= 1.45 for p in placements), 'Strikes should stay in the cloud regions'
        frame(page, 40)
        early_bloom = frame(page, 48)
        assert len(early_bloom) == 4 and early_bloom[3]['stops'][0][1].startswith('rgba(230, 92, 51,')
        late_bloom = frame(page, 8)
        assert len(late_bloom) == 4 and late_bloom[3]['args'][5] > early_bloom[3]['args'][5], \
            'The warm energy bloom should expand'
        assert len(frame(page, 32)) == 3, 'Energy blooms should fade completely'
        frame(page, 112)
        teal_bloom = frame(page, 48)
        assert len(teal_bloom) == 4 and teal_bloom[3]['stops'][0][1].startswith('rgba(46, 173, 176,')
        context.close()

        context, page = new_page(browser, 'reduce')
        still = frame(page)
        assert page.locator('.wm-v').evaluate('e => e.getAnimations().length') == 0
        assert len(still) == 3
        assert page.evaluate('pendingFrames()') == 0
        image = page.locator('canvas').screenshot()
        page.evaluate("window.dispatchEvent(new Event('focus'))")
        assert frame(page) == []
        assert page.locator('canvas').screenshot() == image, 'Reduced motion must remain still after focus'
        assert page.evaluate('pendingFrames()') == 0
        context.close()
        browser.close()
        check_webgpu(playwright)


if __name__ == '__main__':
    main()

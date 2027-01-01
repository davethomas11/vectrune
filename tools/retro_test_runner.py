#!/usr/bin/env python3
"""Playwright integration test runner for `vectrune retro test <suite.retro.test.rune>`.

Serves compiled ROMs + EmulatorJS WASM pages (or retro-web previews) over a local
HTTP server, hooks Web Audio for real gameplay audio verification (RMS + spectral
variance), reads WebGL/2D canvas frames for visual & diff assertions, drives
keyboard/gamepad inputs, and saves screenshots + a JSON report.
"""

from __future__ import annotations

import argparse
import functools
import http.server
import json
import os
import socketserver
import sys
import threading
import time
from pathlib import Path
from typing import Any

from playwright.sync_api import Page, sync_playwright


INIT_PROBE_JS = r"""
(() => {
  // 1. Force preserveDrawingBuffer=true on WebGL contexts so canvas pixel readback & screenshots always work.
  const origGetContext = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = function(type, attrs) {
    if (type === "webgl" || type === "webgl2" || type === "experimental-webgl") {
      attrs = Object.assign({}, attrs || {}, { preserveDrawingBuffer: true });
    }
    return origGetContext.call(this, type, attrs);
  };

  // 2. Tap Web Audio API to measure real gameplay audio RMS & spectral dynamics.
  const probe = {
    contexts: [],
    analysers: [],
    rmsHistory: [],
    centroidHistory: [],
    peakRms: 0,
    activeFrames: 0,
    totalFrames: 0,
    resetWindow() {
      this.rmsHistory = [];
      this.centroidHistory = [];
      this.peakRms = 0;
      this.activeFrames = 0;
      this.totalFrames = 0;
    },
    sample() {
      let maxRms = 0;
      let centroid = 0;
      for (const a of this.analysers) {
        try {
          const td = new Float32Array(a.fftSize);
          a.getFloatTimeDomainData(td);
          let sum = 0;
          for (let i = 0; i < td.length; i++) sum += td[i] * td[i];
          const rms = Math.sqrt(sum / td.length);
          if (rms > maxRms) {
            maxRms = rms;
            const fd = new Uint8Array(a.frequencyBinCount);
            a.getByteFrequencyData(fd);
            let wSum = 0, mSum = 0;
            for (let i = 1; i < fd.length; i++) {
              wSum += i * fd[i];
              mSum += fd[i];
            }
            centroid = mSum > 0 ? wSum / mSum : 0;
          }
        } catch (_) {}
      }
      this.totalFrames++;
      this.rmsHistory.push(maxRms);
      if (maxRms > 0.0015) {
        this.activeFrames++;
        this.centroidHistory.push(centroid);
      }
      if (maxRms > this.peakRms) this.peakRms = maxRms;
      return maxRms;
    },
    summary() {
      const avgRms = this.rmsHistory.length
        ? this.rmsHistory.reduce((a, b) => a + b, 0) / this.rmsHistory.length
        : 0;
      let variance = 0;
      if (this.centroidHistory.length >= 2) {
        const mean = this.centroidHistory.reduce((a, b) => a + b, 0) / this.centroidHistory.length;
        variance = this.centroidHistory.reduce((a, b) => a + (b - mean) * (b - mean), 0) / this.centroidHistory.length;
      }
      return {
        contexts: this.contexts.length,
        analysers: this.analysers.length,
        avgRms,
        peakRms: this.peakRms,
        activeFrames: this.activeFrames,
        totalFrames: this.totalFrames,
        spectralStdDev: Math.sqrt(variance),
      };
    }
  };
  window.__VECTRUNE_AUDIO_PROBE__ = probe;

  // Frame-rate counter via requestAnimationFrame
  const fpsProbe = {
    frames: 0,
    lastReset: performance.now(),
    reset() {
      this.frames = 0;
      this.lastReset = performance.now();
    },
    fps() {
      const dt = (performance.now() - this.lastReset) / 1000;
      return dt > 0.05 ? this.frames / dt : 0;
    }
  };
  function rafTick() {
    fpsProbe.frames++;
    probe.sample();
    requestAnimationFrame(rafTick);
  }
  requestAnimationFrame(rafTick);
  setInterval(() => probe.sample(), 40);
  window.__VECTRUNE_FPS_PROBE__ = fpsProbe;

  function patchAudioCtx(Ctor) {
    if (!Ctor || Ctor.__vectrunePatched) return;
    const origConnect = AudioNode.prototype.connect;
    if (!AudioNode.prototype.__vectrunePatched) {
      AudioNode.prototype.connect = function(dest, ...rest) {
        try {
          if (dest && this.context && dest === this.context.destination) {
            if (!this.context.__vectruneTap) {
              const an = this.context.createAnalyser();
              an.fftSize = 1024;
              this.context.__vectruneTap = an;
              probe.analysers.push(an);
            }
            origConnect.call(this, this.context.__vectruneTap);
          }
        } catch (_) {}
        return origConnect.call(this, dest, ...rest);
      };
      AudioNode.prototype.__vectrunePatched = true;
    }
    const Wrapped = function(...args) {
      const ctx = new Ctor(...args);
      probe.contexts.push(ctx);
      return ctx;
    };
    Wrapped.prototype = Ctor.prototype;
    Wrapped.__vectrunePatched = true;
    return Wrapped;
  }

  if (window.AudioContext) {
    window.AudioContext = patchAudioCtx(window.AudioContext);
  }
  if (window.webkitAudioContext) {
    window.webkitAudioContext = patchAudioCtx(window.webkitAudioContext);
  }
})();
"""


ANALYZE_CANVAS_JS = r"""
(selector) => {
  const canvases = Array.from(document.querySelectorAll(selector));
  let canvas = null;
  for (const c of canvases) {
    if (c.width > 16 && c.height > 16) { canvas = c; break; }
  }
  if (!canvas) return { ok: false, reason: "no_canvas" };

  const w = 64, h = 48;
  const tmp = document.createElement("canvas");
  tmp.width = w;
  tmp.height = h;
  const ctx = tmp.getContext("2d");
  try {
    ctx.drawImage(canvas, 0, 0, w, h);
  } catch (e) {
    return { ok: false, reason: "draw_failed: " + String(e) };
  }
  const data = ctx.getImageData(0, 0, w, h).data;
  const colors = new Set();
  const sample = [];
  let nonBlack = 0;
  for (let i = 0; i < data.length; i += 4) {
    const r = data[i] >> 3, g = data[i + 1] >> 3, b = data[i + 2] >> 3;
    const key = (r << 10) | (g << 5) | b;
    colors.add(key);
    if (r > 1 || g > 1 || b > 1) nonBlack++;
    if ((i & 15) === 0) sample.push(key);
  }
  return {
    ok: true,
    width: canvas.width,
    height: canvas.height,
    uniqueColors: colors.size,
    nonBlackRatio: nonBlack / (w * h),
    sample,
  };
}
"""


# Libretro RETRO_DEVICE_ID_JOYPAD_* indices used by EmulatorJS `gameManager.simulateInput(0, id, 1/0)`
LIBRETRO_BUTTON_IDS: dict[str, int] = {
    "b": 0,
    "y": 1,
    "select": 2,
    "start": 3,
    "up": 4,
    "down": 5,
    "left": 6,
    "right": 7,
    "a": 8,
    "x": 9,
}

# Fallback keyboard map if simulateInput is unavailable
EMUJS_KEYS: dict[str, str] = {
    "up": "ArrowUp",
    "down": "ArrowDown",
    "left": "ArrowLeft",
    "right": "ArrowRight",
    "a": "x",
    "b": "z",
    "btn_1": "x",
    "btn_2": "z",
    "start": "Enter",
    "select": "ShiftRight",
}


def map_button_for_target(btn: str, target: str) -> str:
    b = btn.strip().lower()
    if b == "menu":
        return "b" if target == "sms" else "start"
    if b == "action":
        return "a"
    if b == "back":
        return "b"
    if target == "sms":
        # Libretro SMS core (Genesis Plus GX): Button 1 = B (0), Button 2 = A (8)
        if b in ("a", "btn_1"):
            return "b"
        if b in ("b", "btn_2"):
            return "a"
    return b


def make_handler(serve_dir: Path, emu_data_dir: Path | None):
    class RetroTestHandler(http.server.SimpleHTTPRequestHandler):
        def translate_path(self, path: str) -> str:
            clean = path.split("?", 1)[0].split("#", 1)[0]
            if emu_data_dir is not None and clean.startswith("/emu-data/"):
                rel = clean[len("/emu-data/") :].lstrip("/")
                return str(emu_data_dir / rel)
            rel = clean.lstrip("/")
            return str(serve_dir / rel)

        def end_headers(self) -> None:
            self.send_header("Cross-Origin-Opener-Policy", "same-origin")
            self.send_header("Cross-Origin-Embedder-Policy", "credentialless")
            self.send_header("Cache-Control", "no-store")
            super().end_headers()

        def log_message(self, format: str, *args: Any) -> None:
            return

    return RetroTestHandler


def start_http_server(serve_dir: Path, emu_data_dir: Path | None):
    handler = make_handler(serve_dir, emu_data_dir)
    httpd = socketserver.TCPServer(("127.0.0.1", 0), handler)
    port = httpd.server_address[1]
    thread = threading.Thread(target=httpd.serve_forever, daemon=True)
    thread.start()
    return httpd, port


def sample_diff_ratio(prev: list[int] | None, cur: list[int]) -> float:
    if not prev or len(prev) != len(cur):
        return 1.0
    diff = sum(1 for a, b in zip(prev, cur) if a != b)
    return diff / max(1, len(cur))


def capture_screen_sample(page: Page, selector: str):
    """Element screenshot downsampled (nearest) to 160x120 RGB for sprite-level diffing; None if PIL missing."""
    try:
        from PIL import Image  # type: ignore
        import io

        raw = page.locator(selector).first.screenshot()
        img = Image.open(io.BytesIO(raw)).convert("RGB").resize((160, 120), Image.NEAREST)
        return list(img.getdata())
    except Exception:
        return None


def image_diff_ratio(prev, cur) -> float:
    if not prev or not cur or len(prev) != len(cur):
        return 1.0
    diff = sum(1 for a, b in zip(prev, cur) if a != b)
    return diff / max(1, len(cur))


def wait_for_boot(page: Page, kind: str, timeout_secs: float) -> dict[str, Any]:
    selector = "#screen" if kind == "web" else "#game canvas"
    deadline = time.monotonic() + timeout_secs
    last_info: dict[str, Any] = {"ok": False, "reason": "timeout"}

    while time.monotonic() < deadline:
        # Click EmulatorJS "Start Game" button if it appears
        if kind == "rom":
            try:
                start_btn = page.locator(".ejs_start_button, button:has-text('Start Game')")
                if start_btn.count() > 0 and start_btn.first.is_visible():
                    start_btn.first.click(force=True)
            except Exception:
                pass
        else:
            # For web preview with power/cartridge/unbox controls, click through real UI buttons to boot
            clicked = False
            try:
                unbox_btn = page.locator("#unbox-primary-btn")
                if unbox_btn.count() > 0 and unbox_btn.first.is_visible():
                    unbox_btn.first.click(force=True)
                    page.wait_for_timeout(600)
                    clicked = True
                if not clicked:
                    pulled = page.locator("#unbox-pulled-hero")
                    if pulled.count() > 0 and pulled.first.is_visible():
                        # Unboxed cart is waiting to be dragged; press Escape to store it so #btn-cart inserts it
                        page.keyboard.press("Escape")
                        page.wait_for_timeout(450)
                        clicked = True
                if not clicked:
                    blow_prompt = page.locator("#btn-blow-cart")
                    if blow_prompt.count() > 0 and blow_prompt.first.is_visible():
                        blow_prompt.first.click(force=True)
                        page.wait_for_timeout(1500)
                        clicked = True
                if not clicked:
                    blow_do = page.locator("#blow-do-btn")
                    if blow_do.count() > 0 and blow_do.first.is_visible():
                        blow_do.first.click(force=True)
                        page.wait_for_timeout(550)
                        if blow_do.count() == 0 or not blow_do.first.is_visible():
                            page.wait_for_timeout(1200)
                        clicked = True
                if not clicked:
                    cart_btn = page.locator("#btn-cart")
                    if cart_btn.count() > 0 and cart_btn.first.is_visible():
                        cart_txt = (cart_btn.first.text_content() or "").upper()
                        if "INSERT" in cart_txt:
                            cart_btn.first.click(force=True)
                            page.wait_for_timeout(600)
                            clicked = True
                if not clicked:
                    pwr = page.locator("#btn-power")
                    if pwr.count() > 0 and pwr.first.is_visible():
                        pwr_txt = (pwr.first.text_content() or "").upper()
                        if "OFF" in pwr_txt:
                            pwr.first.click(force=True)
                            page.wait_for_timeout(600)
                            clicked = True
            except Exception:
                pass
            if clicked:
                continue

        # Resume any suspended Web AudioContext
        try:
            page.evaluate(
                """() => {
                  const p = window.__VECTRUNE_AUDIO_PROBE__;
                  if (p) p.contexts.forEach(c => { if (c.state === "suspended") c.resume().catch(() => {}); });
                }"""
            )
        except Exception:
            pass

        info = page.evaluate(ANALYZE_CANVAS_JS, selector)
        last_info = info
        if info.get("ok") and info.get("uniqueColors", 0) >= 2:
            return info
        page.wait_for_timeout(250)

    return last_info


def press_button(page: Page, kind: str, target: str, btn: str, hold_ms: int = 120) -> None:
    mapped = map_button_for_target(btn, target)
    if kind == "web":
        loc = page.locator(f"[data-btn='{mapped}']")
        if loc.count() > 0:
            loc.first.dispatch_event("pointerdown")
            page.wait_for_timeout(hold_ms)
            loc.first.dispatch_event("pointerup")
            return
    if kind == "rom" and mapped in LIBRETRO_BUTTON_IDS:
        btn_id = LIBRETRO_BUTTON_IDS[mapped]
        ok = page.evaluate(
            """(id) => {
              const gm = window.EJS_emulator && window.EJS_emulator.gameManager;
              if (gm && typeof gm.simulateInput === "function") {
                gm.simulateInput(0, id, 1);
                return true;
              }
              return false;
            }""",
            btn_id,
        )
        if ok:
            page.wait_for_timeout(hold_ms)
            page.evaluate(
                """(id) => {
                  const gm = window.EJS_emulator && window.EJS_emulator.gameManager;
                  if (gm && typeof gm.simulateInput === "function") gm.simulateInput(0, id, 0);
                }""",
                btn_id,
            )
            return
    key = EMUJS_KEYS.get(mapped, "x")
    page.keyboard.down(key)
    page.wait_for_timeout(hold_ms)
    page.keyboard.up(key)


def run_target(
    page: Page,
    base_url: str,
    target_plan: dict[str, Any],
    steps: list[dict[str, Any]],
    artifacts_dir: Path,
    timeout_secs: float,
) -> dict[str, Any]:
    target = target_plan["target"]
    kind = target_plan["kind"]
    selector = "#screen" if kind == "web" else "#game canvas"
    out_dir = artifacts_dir / target
    out_dir.mkdir(parents=True, exist_ok=True)

    url = f"{base_url}/{target_plan['html_file']}"
    page.goto(url, wait_until="domcontentloaded", timeout=int(timeout_secs * 1000))
    boot_info = wait_for_boot(page, kind, timeout_secs)
    if not boot_info.get("ok") or boot_info.get("uniqueColors", 0) < 2:
        # Capture failure screenshot for debugging
        fail_shot = out_dir / "boot_failure.png"
        try:
            page.screenshot(path=str(fail_shot))
        except Exception:
            pass
        return {
            "target": target,
            "passed": False,
            "error": f"Boot failed or blank screen ({boot_info})",
            "steps": [],
        }

    # Click canvas once to ensure focus + audio unlock
    try:
        page.locator(selector).first.click(force=True)
    except Exception:
        pass

    prev_sample: list[int] | None = boot_info.get("sample")
    prev_img = None
    step_results = []
    all_passed = True

    for step in steps:
        sname = step["name"]
        page.evaluate("() => { window.__VECTRUNE_AUDIO_PROBE__.resetWindow(); window.__VECTRUNE_FPS_PROBE__.reset(); }")

        for b in step.get("press") or []:
            press_button(page, kind, target, b, hold_ms=110)
            page.wait_for_timeout(120)

        hold = step.get("hold")
        if hold:
            h_btn, h_frames = hold[0], int(hold[1])
            press_button(page, kind, target, h_btn, hold_ms=max(100, int(h_frames * 16.7)))

        wait_frames = int(step.get("wait_frames") or 0)
        wait_ms = max(250, int(wait_frames * 16.7)) if wait_frames >= 10 else max(30, int(wait_frames * 16.7))
        page.wait_for_timeout(wait_ms)

        frame = page.evaluate(ANALYZE_CANVAS_JS, selector)
        audio = page.evaluate("() => window.__VECTRUNE_AUDIO_PROBE__.summary()")
        fps = float(page.evaluate("() => window.__VECTRUNE_FPS_PROBE__.fps()"))
        diff_ratio = sample_diff_ratio(prev_sample, frame.get("sample") or [])
        # Prefer a real element screenshot diff (full compositor output) over the 64x48 canvas readback.
        cur_img = capture_screen_sample(page, selector)
        if cur_img is not None:
            diff_ratio = image_diff_ratio(prev_img, cur_img)
            prev_img = cur_img

        failures: list[str] = []
        if not frame.get("ok"):
            failures.append(f"canvas readback failed: {frame.get('reason')}")
        else:
            if step.get("expect_screen") == "non_blank" and frame.get("uniqueColors", 0) < 2:
                failures.append(f"screen is blank (uniqueColors={frame.get('uniqueColors')})")
            min_colors = step.get("expect_min_colors")
            if min_colors is not None and frame.get("uniqueColors", 0) < int(min_colors):
                failures.append(f"expected >= {min_colors} colors, got {frame.get('uniqueColors')}")
            min_diff = step.get("min_diff")
            min_diff = float(min_diff) if min_diff is not None else 0.003
            if step.get("expect_screen_changed") and diff_ratio < min_diff:
                failures.append(f"screen did not change (diff={diff_ratio:.3%}, need >= {min_diff:.3%})")

        exp_audio = step.get("expect_audio")
        if exp_audio in ("active", "melody"):
            if audio.get("peakRms", 0.0) < 0.002 or audio.get("activeFrames", 0) < 2:
                failures.append(
                    f"expected {exp_audio} audio, got peakRms={audio.get('peakRms', 0.0):.4f} activeFrames={audio.get('activeFrames', 0)}"
                )
            elif exp_audio == "melody" and audio.get("spectralStdDev", 0.0) < 0.5:
                failures.append(
                    f"expected dynamic melody, got flat tone (spectralStdDev={audio.get('spectralStdDev', 0.0):.2f})"
                )

        min_fps = step.get("expect_min_fps")
        if min_fps is not None and fps < float(min_fps):
            failures.append(f"expected >= {min_fps} FPS, got {fps:.1f}")

        shot_path = None
        if step.get("screenshot"):
            shot_file = out_dir / step["screenshot"]
            try:
                page.locator(selector).first.screenshot(path=str(shot_file))
                shot_path = str(shot_file)
            except Exception:
                page.screenshot(path=str(shot_file))
                shot_path = str(shot_file)

        passed = len(failures) == 0
        if not passed:
            all_passed = False

        status_tag = "PASS" if passed else "FAIL"
        print(
            f"    [{status_tag}] {target:6} / {sname:18} "
            f"colors={frame.get('uniqueColors', 0):<3} diff={diff_ratio*100:5.1f}% "
            f"audio_rms={audio.get('peakRms', 0.0):.3f} fps={fps:4.1f}"
            + (f"  -> {shot_path}" if shot_path else "")
        )
        for f in failures:
            print(f"           ! {f}")

        step_results.append(
            {
                "name": sname,
                "passed": passed,
                "failures": failures,
                "uniqueColors": frame.get("uniqueColors", 0),
                "diffRatio": diff_ratio,
                "audio": audio,
                "fps": fps,
                "screenshot": shot_path,
            }
        )
        if frame.get("ok"):
            prev_sample = frame.get("sample")

    return {
        "target": target,
        "passed": all_passed,
        "steps": step_results,
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--manifest", required=True)
    parser.add_argument("--serve-dir", required=True)
    parser.add_argument("--emu-data-dir", default=None)
    args = parser.parse_args()

    manifest = json.loads(Path(args.manifest).read_text(encoding="utf-8"))
    serve_dir = Path(args.serve_dir)
    emu_data_dir = Path(args.emu_data_dir) if args.emu_data_dir else None
    artifacts_dir = Path(manifest["artifacts_dir"])
    artifacts_dir.mkdir(parents=True, exist_ok=True)

    httpd, port = start_http_server(serve_dir, emu_data_dir)
    base_url = f"http://127.0.0.1:{port}"
    results = []
    overall_ok = True

    try:
        with sync_playwright() as p:
            launch_args = [
                "--autoplay-policy=no-user-gesture-required",
                "--use-gl=angle",
                "--use-angle=swiftshader",
                "--enable-webgl",
            ]
            browser = None
            last_err = None
            for channel in (None, "chrome", "msedge"):
                try:
                    kwargs = {"headless": True, "args": launch_args}
                    if channel:
                        kwargs["channel"] = channel
                    browser = p.chromium.launch(**kwargs)
                    break
                except Exception as exc:
                    last_err = exc
            if browser is None:
                raise last_err  # type: ignore[misc]
            for tplan in manifest["targets"]:
                print(f"  Running target: {tplan['target']} ({tplan['kind']})...")
                context = browser.new_context(viewport={"width": 960, "height": 760})
                context.add_init_script(INIT_PROBE_JS)
                page = context.new_page()
                res = run_target(
                    page,
                    base_url,
                    tplan,
                    manifest["steps"],
                    artifacts_dir,
                    float(manifest.get("timeout_secs", 45)),
                )
                results.append(res)
                if not res["passed"]:
                    overall_ok = False
                context.close()
            browser.close()
    finally:
        httpd.shutdown()

    report_path = artifacts_dir / "report.json"
    report_path.write_text(
        json.dumps({"suite": manifest["suite_name"], "passed": overall_ok, "results": results}, indent=2),
        encoding="utf-8",
    )
    print(f"\nReport written to {report_path}")
    return 0 if overall_ok else 1


if __name__ == "__main__":
    sys.exit(main())

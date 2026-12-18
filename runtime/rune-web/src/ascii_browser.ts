type Sprite = { frames: string[][]; fps: number; masks: boolean[][][] | null; delays: number[] | null };
type Config = {
  width: number; height: number; fps: number; keys: Record<string, string>; canvas: string;
  sprites: Record<string, Sprite>; logicUrl: string | null; logic: string; program: string;
};
type Color = keyof typeof palette;
type Point = { x: number; y: number; color?: Color };
type Drawing = Point & (
  { type: 'text'; text: string } |
  { type: 'box'; width: number; height: number; fill?: boolean } |
  { type: 'line'; x2: number; y2: number; glyph: string } |
  { type: 'sprite'; name: string; frame?: number } |
  { type: 'plot'; width: number; height: number; values: number[]; min: number; max: number }
);
type Frame = { drawings: Drawing[]; ticks: number };
const palette = {
  white: '#eef6ee', gray: '#93a5aa', red: '#ff837d', green: '#92e595',
  yellow: '#ffe68a', blue: '#8db5ff', magenta: '#f3a3ff', cyan: '#8ce6e9',
};

function coordinate(n: number): number {
  if (!Number.isFinite(n) || Math.abs(n) > 4096) throw Error('Invalid ASCII drawing coordinate');
  return Math.floor(n);
}

function size(n: number, max: number): number {
  if (!Number.isInteger(n) || n < 1 || n > max) throw Error('Invalid ASCII drawing size');
  return n;
}

function printable(text: string, max: number): string {
  if (typeof text !== 'string' || text.length > max || /[^ -~]/.test(text)) {
    throw Error('Drawing text must contain printable ASCII only');
  }
  return text;
}

export function renderer(config: Config, canvas: HTMLCanvasElement) {
  const { width, height, sprites, fps } = config;
  const cellWidth = 12;
  const cellHeight = 20;
  canvas.width = width * cellWidth;
  canvas.height = height * cellHeight;
  const ctx = canvas.getContext('2d');
  if (!ctx) throw Error('Canvas rendering is unavailable');
  ctx.font = '20px monospace';
  const cells = Array(width * height).fill(' ');
  const colors = Array<Color>(cells.length).fill('white');

  function draw({ drawings, ticks }: Frame) {
    if (!Array.isArray(drawings) || drawings.length > 1024) throw Error('Invalid ASCII canvas');
    cells.fill(' ');
    colors.fill('white');
    for (const command of drawings) {
      const { type } = command;
      const color = command.color ?? 'white';
      if (!Object.hasOwnProperty.call(palette, color)) throw Error('Invalid ASCII color');
      const x = coordinate(command.x);
      const y = coordinate(command.y);
      function put(col: number, row: number, glyph: string) {
        if (col < 0 || col >= width || row < 0 || row >= height) return;
        const index = row * width + col;
        cells[index] = glyph;
        colors[index] = color;
      }
      function line(col: number, row: number, x2: number, y2: number, glyph: string) {
        const dx = Math.abs(x2 - col), sx = col < x2 ? 1 : -1;
        const dy = -Math.abs(y2 - row), sy = row < y2 ? 1 : -1;
        let error = dx + dy;
        while (true) {
          put(col, row, glyph);
          if (col === x2 && row === y2) return;
          const twice = 2 * error;
          if (twice >= dy) { error += dy; col += sx; }
          if (twice <= dx) { error += dx; row += sy; }
        }
      }

      switch (type) {
        case 'text':
          [...printable(command.text, 4096)].forEach((glyph, col) => put(x + col, y, glyph));
          break;
        case 'line': {
          const glyph = printable(command.glyph, 1);
          if (!glyph) throw Error('Invalid line glyph');
          line(x, y, coordinate(command.x2), coordinate(command.y2), glyph);
          break;
        }
        case 'box': {
          const w = size(command.width, 240), h = size(command.height, 80);
          for (let row = 0; row < h; row++) {
            for (let col = 0; col < w; col++) {
              const horizontal = row === 0 || row === h - 1;
              const vertical = col === 0 || col === w - 1;
              if (horizontal || vertical || command.fill) {
                put(x + col, y + row, horizontal ? (vertical ? '+' : '-') : (vertical ? '|' : ' '));
              }
            }
          }
          break;
        }
        case 'sprite': {
          const sprite = Object.hasOwnProperty.call(sprites, command.name) && sprites[command.name];
          if (!sprite) throw Error('Unknown ASCII sprite');
          let index = command.frame ?? Math.floor(ticks * sprite.fps / fps) % sprite.frames.length;
          if (command.frame == null && sprite.delays) {
            const cycle = sprite.delays.reduce((a, b) => a + b, 0);
            let elapsed = Math.floor(ticks * 1000 / fps) % cycle;
            index = sprite.delays.findIndex(delay => (elapsed -= delay) < 0);
          }
          const rows = sprite.frames[index];
          if (!rows) throw Error('ASCII sprite frame is out of range');
          rows.forEach((text, row) => [...text].forEach((glyph, col) => {
            if (sprite.masks?.[index][row][col] ?? glyph !== ' ') put(x + col, y + row, glyph);
          }));
          break;
        }
        case 'plot': {
          const w = size(command.width, 240), h = size(command.height, 80);
          const { values, min, max } = command;
          if (!Number.isFinite(max - min) || max <= min || values.length > 4096 || !values.every(Number.isFinite)) {
            throw Error('Invalid ASCII plot');
          }
          const samples = values.slice(-w);
          let previous: [number, number] | undefined;
          samples.forEach((value, index) => {
            const col = x + (samples.length > 1 ? Math.floor(index * (w - 1) / (samples.length - 1)) : 0);
            const level = Math.round((Math.min(max, Math.max(min, value)) - min) / (max - min) * (h - 1));
            const row = y + h - 1 - level;
            if (previous) line(...previous, col, row, '*');
            else put(col, row, '*');
            previous = [col, row];
          });
          break;
        }
        default: throw Error('Unsupported ASCII drawing command');
      }
    }
    ctx!.clearRect(0, 0, canvas.width, canvas.height);
    cells.forEach((glyph, i) => {
      if (glyph === ' ') return;
      ctx!.fillStyle = palette[colors[i]];
      ctx!.fillText(glyph, (i % width) * cellWidth, (Math.floor(i / width) + 0.8) * cellHeight);
    });
    canvas.dataset.tick = String(ticks);
  }
  return draw;
}

export function mount(config: Config): void {
  const canvas = document.querySelector('canvas')!;
  const play = document.querySelector<HTMLButtonElement>('#ascii-play')!;
  const reset = document.querySelector<HTMLButtonElement>('#ascii-reset')!;
  const status = document.querySelector('#ascii-status')!;
  const draw = renderer(config, canvas);
  const code = config.logicUrl
    ? `importScripts(${JSON.stringify(new URL(config.logicUrl, location.href).href)});`
    : config.logic;
  // The terminal runner's host installs its own timer and browser API stubs.
  // Keep that host and the application logic inside a fresh worker per reset.
  const source = `${code}
    ${config.program}
    let ticks = 0;
    onmessage = ({ data: action }) => {
      try {
        __RuneWeb.invoke(action, []);
        if (action === 'tick') ticks++;
        const { state } = JSON.parse(__RuneWeb.snapshot());
        postMessage({ drawings: state[${JSON.stringify(config.canvas)}], ticks });
      } catch (error) { postMessage({ error: String(error) }); }
    };`;

  let worker: Worker | null = null;
  let pending = false;
  let queuedAction: string | null = null;
  let playing = false;
  let timer = 0;
  let deadline = 0;
  let nextTick = 0;
  function setPlaying(value: boolean) {
    playing = value;
    nextTick = performance.now();
    play.textContent = value ? 'Pause' : 'Play';
    schedule();
  }
  function fail(message: string) {
    worker?.terminate();
    worker = null;
    pending = false;
    window.clearTimeout(deadline);
    setPlaying(false);
    play.disabled = true;
    status.textContent = message;
  }
  function send(action: string) {
    if (!worker) return;
    if (pending) {
      if (action !== 'tick') queuedAction = action;
      return;
    }
    pending = true;
    deadline = window.setTimeout(() => fail('The animation timed out. Reset to try again.'), 2000);
    worker.postMessage(action);
  }
  function schedule() {
    window.clearTimeout(timer);
    if (playing && !pending && !document.hidden) {
      timer = window.setTimeout(() => {
        const interval = 1000 / config.fps;
        nextTick = Math.max(nextTick + interval, performance.now());
        send('tick');
      }, Math.max(0, nextTick - performance.now()));
    }
  }
  function start() {
    if (worker) worker.terminate();
    window.clearTimeout(deadline);
    pending = false;
    queuedAction = null;
    const url = URL.createObjectURL(new Blob([source], { type: 'text/javascript' }));
    try { worker = new Worker(url); }
    catch { fail('The animation could not start.'); return; }
    finally { URL.revokeObjectURL(url); }
    const current = worker;
    current.onerror = event => { if (worker === current) fail(event.message || 'The animation could not start.'); };
    current.onmessage = ({ data }) => {
      if (worker !== current) return;
      window.clearTimeout(deadline);
      pending = false;
      if (data.error) { fail(data.error); return; }
      try { draw(data); }
      catch (error) { fail(String(error)); return; }
      if (queuedAction) {
        const action = queuedAction;
        queuedAction = null;
        send(action);
        return;
      }
      schedule();
    };
    play.disabled = false;
    status.textContent = '';
    setPlaying(false);
    send('initialize');
  }

  play.addEventListener('click', () => {
    setPlaying(!playing);
    if (playing) canvas.focus();
  });
  reset.addEventListener('click', start);
  const labels: Record<string, string> = {
    ArrowUp: '↑ Up', ArrowDown: '↓ Down', ArrowLeft: '← Left', ArrowRight: '→ Right',
    Space: 'Space', Enter: 'Enter',
  };
  for (const [key, action] of Object.entries(config.keys).sort()) {
    const button = document.createElement('button');
    button.type = 'button';
    button.textContent = labels[key] ?? key.replace(/^(Key|Digit)/, '');
    button.addEventListener('click', () => send(action));
    play.parentElement!.append(button);
  }
  canvas.addEventListener('keydown', event => {
    if (event.ctrlKey || event.metaKey || event.altKey || !Object.hasOwnProperty.call(config.keys, event.code)) return;
    event.preventDefault();
    send(config.keys[event.code]);
  });
  document.addEventListener('visibilitychange', () => {
    nextTick = performance.now();
    schedule();
  });
  start();
}

// Compile off the teaching site's UI thread. The worker never runs the game.
self.onmessage = async ({ data: { moduleUrl, source, engine, runtimePrefix } }) => {
  try {
    const response = await fetch(moduleUrl);
    if (!response.ok) throw new Error(`Could not load the Rune compiler (${response.status})`);
    const { instance } = await WebAssembly.instantiate(await response.arrayBuffer());
    self.postMessage({ phase: 'compiling' });
    const { memory, reserve_input, compile_preview, preview_output } = instance.exports;
    const input = new TextEncoder().encode(JSON.stringify({ source, engine, runtimePrefix }));
    const pointer = reserve_input(input.length);
    if (!pointer) throw new Error('Rune source is too large for the browser compiler');
    new Uint8Array(memory.buffer, pointer, input.length).set(input);
    const length = compile_preview();
    const output = new Uint8Array(memory.buffer, preview_output(), length);
    self.postMessage(JSON.parse(new TextDecoder().decode(output)));
  } catch (error) {
    self.postMessage({ error: error.message });
  }
};

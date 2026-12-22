// Host-independent lifecycle. Hosts supply a monotonic millisecond clock.
globalThis.GuppieLifecycle = Object.freeze({
  create({ tickRate, keys, commands, initialize, tick, command, render }) {
    if (!Number.isInteger(tickRate) || tickRate < 1 || tickRate > 120) {
      throw new RangeError('Guppie tickRate must be an integer from 1 to 120');
    }
    for (const [name, value] of Object.entries({ keys, commands })) {
      if (!value || typeof value !== 'object' || Array.isArray(value)) {
        throw new TypeError(`Guppie ${name} must be a key mapping`);
      }
      for (const [code, target] of Object.entries(value)) {
        if (!code || typeof target !== 'string' || !/^[A-Za-z_][A-Za-z0-9_]*$/.test(target)) {
          throw new TypeError(`Invalid Guppie ${name} binding: ${code}`);
        }
      }
    }
    for (const [name, callback] of Object.entries({ initialize, tick, command, render })) {
      if (typeof callback !== 'function') throw new TypeError(`Guppie ${name} must be a function`);
    }
    for (const code of Object.keys(keys)) {
      if (Object.hasOwn(commands, code)) throw new Error(`Conflicting Guppie key binding: ${code}`);
    }

    keys = Object.freeze({ ...keys });
    commands = Object.freeze({ ...commands });
    const held = new Set();
    const pending = new Set();
    let external = Object.create(null);
    const externalPending = new Set();
    const inputs = new Set(Object.values(keys));
    const step = 1000 / tickRate;
    let previous = null;
    let accumulated = 0;
    let started = false;

    function start() {
      if (started) throw new Error('Guppie lifecycle already started');
      initialize();
      started = true;
    }
    function requireStarted() {
      if (!started) throw new Error('Guppie lifecycle has not started');
    }
    return Object.freeze({
      start,
      setControls(nextKeys, nextCommands) {
        requireStarted();
        for (const [name, value] of Object.entries({ keys: nextKeys, commands: nextCommands })) {
          if (!value || typeof value !== 'object' || Array.isArray(value)) throw new TypeError(`Guppie ${name} must be a key mapping`);
          for (const [code, target] of Object.entries(value)) {
            if (!code || typeof target !== 'string' || !/^[A-Za-z_][A-Za-z0-9_]*$/.test(target)) throw new TypeError(`Invalid Guppie ${name} binding: ${code}`);
          }
        }
        for (const code of Object.keys(nextKeys)) {
          if (Object.hasOwn(nextCommands, code)) throw new Error(`Conflicting Guppie key binding: ${code}`);
        }
        keys = Object.freeze({ ...nextKeys });
        commands = Object.freeze({ ...nextCommands });
        for (const input of Object.values(keys)) inputs.add(input);
        held.clear();
        pending.clear();
        external = Object.create(null);
        externalPending.clear();
      },
      setExternalInputs(values) {
        requireStarted();
        if (!values || typeof values !== 'object' || Array.isArray(values)) throw new TypeError('Invalid Guppie inputs');
        const next = Object.create(null);
        for (const [name, value] of Object.entries(values)) {
          if (!inputs.has(name) || typeof value !== 'boolean') throw new TypeError(`Invalid Guppie input: ${name}`);
          if (value && !external[name]) externalPending.add(name);
          next[name] = value;
        }
        external = next;
      },
      runCommand(name) {
        requireStarted();
        command(name);
      },
      keyDown(code, repeat = false) {
        requireStarted();
        if (held.has(code) || repeat) return;
        if (Object.hasOwn(keys, code) || Object.hasOwn(commands, code)) held.add(code);
        if (Object.hasOwn(keys, code)) pending.add(keys[code]);
        if (Object.hasOwn(commands, code)) command(commands[code]);
      },
      keyUp(code) {
        requireStarted();
        held.delete(code);
      },
      suspend() {
        requireStarted();
        held.clear();
        pending.clear();
        external = Object.create(null);
        externalPending.clear();
        previous = null;
        accumulated = 0;
      },
      advance(now) {
        requireStarted();
        if (typeof now !== 'number' || !Number.isFinite(now) || now < 0) {
          throw new RangeError('Guppie clock must be a non-negative finite millisecond value');
        }
        if (previous !== null && now < previous) throw new RangeError('Guppie clock moved backwards');
        if (previous !== null) accumulated += now - previous;
        previous = now;
        let steps = 0;
        while (accumulated + 1e-9 >= step && steps < 5) {
          const input = Object.fromEntries([...inputs].map(name => [name, false]));
          for (const code of held) if (Object.hasOwn(keys, code)) input[keys[code]] = true;
          for (const name of pending) input[name] = true;
          pending.clear();
          for (const [name, value] of Object.entries(external)) input[name] ||= value;
          for (const name of externalPending) input[name] = true;
          externalPending.clear();
          tick(input);
          accumulated -= step;
          steps += 1;
        }
        if (steps === 5 && accumulated >= step) accumulated %= step;
        render();
        return steps;
      },
    });
  },
});

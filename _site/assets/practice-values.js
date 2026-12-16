// The preview accepts only the typed values named in its build-time manifest.
(() => {
  function parseValue(field, literal) {
    if (field.kind === 'color') {
      return /^"#[0-9a-fA-F]{6}"$/.test(literal) ? literal.slice(1, -1) : undefined;
    }
    if (!/^-?(?:0|[1-9]\d*)(?:\.\d+)?$/.test(literal)) return undefined;
    const value = Number(literal);
    if (value < field.min || value > field.max) return undefined;
    if (field.kind === 'integer' && !Number.isInteger(value)) return undefined;
    return value;
  }

  const manifest = document.getElementById('practice-settings');
  const fields = manifest ? JSON.parse(manifest.textContent).fields : [];
  const search = new URLSearchParams(location.search);

  function apply(kind, payload) {
    for (const field of fields) {
      if (field.payload !== kind) continue;
      const literal = search.get('edit.' + field.name);
      if (literal === null) continue;
      const value = parseValue(field, literal);
      if (value === undefined) continue;
      const path = field.path;
      let parent = payload;
      for (const part of path.slice(0, -1)) {
        parent = parent && Object.hasOwn(parent, part) ? parent[part] : null;
      }
      const key = path[path.length - 1];
      if (parent && Object.hasOwn(parent, key)) parent[key] = value;
    }
    return payload;
  }

  globalThis.__RunePractice = {
    parseValue,
    apply,
    ascii(config, before, state, after) {
      // This string is part of the trusted compiled worker. The edit becomes
      // JSON data only; it never supplies instructions or executable source.
      config.program = before + JSON.stringify(apply('state', state)) + after;
      return config;
    },
  };
})();

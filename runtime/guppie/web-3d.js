// Encode the native scene plan into the same GPU buffers as the native host.
function encodeScene3d(state, plan) {
  const number = (obj, key, fallback) => {
    const value = obj[key] === undefined ? fallback : obj[key];
    if (typeof value !== 'number' || !Number.isFinite(value)) throw new Error(`Invalid 3D ${key}`);
    return value;
  };
  const camera = stateValue(state, plan.camera);
  if (camera.height !== undefined && camera.z !== undefined) throw new Error('3D camera cannot declare both height and z');
  const cv = [number(camera, 'x'), number(camera, 'y'), number(camera, 'height', number(camera, 'z', 0.5)),
    number(camera, 'angle'), number(camera, 'pitch', 0)];
  if (cv.some(n => Math.abs(n) > 1e6) || cv[2] <= 0 || Math.abs(cv[4]) > 85) throw new Error('Invalid 3D camera');
  const world = plan.voxel_world ? stateValue(state, plan.voxel_world) : null;
  let sky = 0;
  if (plan.sky) {
    const [initial, ids, dynamic] = plan.sky;
    sky = dynamic ? ids[stateValue(state, 'level_map')] : initial;
    if (sky === undefined) throw new Error('Unknown sky map');
  } else if (world) sky = world.width;
  const objects = [];
  const meshDraws = [];
  let meshTotalVerts = 0;
  let parts = 0;
  const append = (item, path, fixed) => {
    const objSlot = objects.length / 12;
    if (objSlot >= 1024) throw new Error('3D scene exceeds 1024 instances');
    if (item === null || (item.visible === false && fixed !== true)) {
      objects.push(...Array(12).fill(0));
      return;
    }
    if (!item || typeof item !== 'object' || Array.isArray(item)) throw new Error(`Invalid 3D model ${path}`);
    if (item.visible !== undefined && typeof item.visible !== 'boolean') throw new Error('Invalid 3D visibility');
    const model = item.model;
    if (!Object.hasOwn(plan.model_ids, model)) throw new Error(`Unknown model ${model}`);
    const transform = [number(item, 'x'), number(item, 'y'), number(item, 'z', 0),
      number(item, 'angle', 0), number(item, 'pitch', 0), number(item, 'scale', 1)];
    if (transform.some(n => Math.abs(n) > 1e6) || transform[5] <= 0 || Math.fround(transform[5]) === 0) throw new Error(`Invalid ${path} transform`);
    const dissolve = number(item, 'dissolve', 0);
    if (dissolve < 0 || dissolve > 1) throw new Error(`Invalid ${path} dissolve`);
    parts += plan.model_parts[model];
    if (parts > 8192) throw new Error('3D scene exceeds 8192 model blocks');
    if (item.visible !== false && plan.game_model_ranges && Object.hasOwn(plan.game_model_ranges, model)) {
      const [vStart, vCount] = plan.game_model_ranges[model];
      if (vCount > 0) {
        meshTotalVerts += vCount;
        meshDraws.push(objSlot, vStart, meshTotalVerts, 0);
      }
    }
    objects.push(...transform, item.visible === false ? 0 : 1, plan.model_ids[model],
      dissolve, plan.model_shadows[model] || 0, 0, 0);
  };
  for (const [kind, index] of plan.order) {
    if (kind === 2) append(stateValue(state, plan.singles[index]), plan.singles[index], false);
    else if (kind === 1) {
      const path = plan.dynamic[index], items = stateValue(state, path);
      if (!Array.isArray(items)) throw new Error(`Invalid 3D model array ${path}`);
      for (const item of items) append(item, path, true);
    } else {
      const instance = plan.instances[index], item = stateValue(state, instance.path);
      if (item.model !== instance.model) throw new Error(`${instance.path}.model cannot change`);
      append(item, instance.path, true);
    }
  }
  const count = objects.length / 12;
  const writes = [['camera', new Float32Array([...cv, sky, world?.height || 0, count])],
    ['objects', new Float32Array(objects)]];
  if (plan.lights) {
    const lights = stateValue(state, plan.lights[0]);
    if (!Array.isArray(lights) || lights.length > 8) throw new Error('Invalid 3D lights');
    const packed = new Float32Array(64);
    lights.forEach((light, index) => {
      const values = ['x', 'y', 'z', 'radius', 'intensity'].map(key => number(light, key));
      let color = light.color;
      if (plan.lights[1] === 'String') {
        if (typeof color !== 'string' || !/^#[0-9a-f]{6}$/i.test(color)) throw new Error('Invalid 3D light color');
        color = parseInt(color.slice(1), 16);
      }
      if (!Number.isInteger(color) || color < 0 || color > 0xffffff ||
          values.slice(0, 3).some(n => !Number.isFinite(Math.fround(n))) ||
          values[3] <= 0 || values[3] > 64 || Math.fround(values[3]) === 0 || values[4] < 0 || values[4] > 1) throw new Error('Invalid 3D light');
      packed.set([...values.slice(0, 4), (color >> 16) & 255, (color >> 8) & 255, color & 255, values[4]], index * 8);
    });
    writes.push(['lights', packed]);
  }
  if (plan.voxel_world) writes.push(['terrain_data', encodeVoxel3d(world, plan.texture_ids, count)]);
  if (plan.game_model_ranges) {
    const drawBuf = new Float32Array(4 + meshDraws.length);
    drawBuf[0] = meshDraws.length / 4;
    drawBuf[1] = meshTotalVerts;
    drawBuf.set(meshDraws, 4);
    writes.push(['game_meshes', drawBuf]);
  }
  return { writes, count, meshTotalVerts };
}

function encodeVoxel3d(world, textures, count) {
  if (!world) return new Uint32Array([0, 0, 0, 0, 0, count, 0, 0]);
  const dims = [world.width, world.height, world.depth];
  if (dims.some((n, i) => !Number.isInteger(n) || n < 1 || n > (i === 2 ? 256 : 4096)) ||
      dims[0] * dims[1] * dims[2] > 2147483647 || !Array.isArray(world.materials) ||
      world.materials.length < 1 || world.materials.length > 256) throw new Error('Invalid voxel world');
  const cd = dims.map(n => Math.ceil(n / 4));
  const chunks = new Map();
  if (world.chunks && typeof world.chunks === 'object' && !Array.isArray(world.chunks)) {
    for (const [key, cells] of Object.entries(world.chunks)) {
      const id = Number(key);
      if (!/^(0|[1-9]\d*)$/.test(key) || !Number.isSafeInteger(id) || id >= cd[0] * cd[1] * cd[2] || !Array.isArray(cells) || cells.length !== 64) throw new Error('Invalid voxel chunk');
      chunks.set(id, cells);
    }
  } else if (Array.isArray(world.cells) && world.cells.length === dims[0] * dims[1] * dims[2]) {
    world.cells.forEach((block, i) => {
      if (!Number.isInteger(block) || block < 0 || block > world.materials.length) throw new Error('Invalid voxel block');
      if (!block) return;
      const x = i % dims[0], y = Math.floor(i / dims[0]) % dims[1], z = Math.floor(i / (dims[0] * dims[1]));
      const id = (Math.floor(z / 4) * cd[1] + Math.floor(y / 4)) * cd[0] + Math.floor(x / 4);
      if (!chunks.has(id)) chunks.set(id, Array(64).fill(0));
      chunks.get(id)[(z % 4) * 16 + (y % 4) * 4 + x % 4] = block;
    });
  } else throw new Error('Invalid voxel storage');
  if (chunks.size > 16384) throw new Error('Voxel world exceeds chunk budget');
  const records = [];
  for (const [id, cells] of [...chunks].sort((a, b) => a[0] - b[0])) {
    const base = [(id % cd[0]) * 4, (Math.floor(id / cd[0]) % cd[1]) * 4, Math.floor(id / (cd[0] * cd[1])) * 4];
    cells.forEach((block, i) => {
      if (!Number.isInteger(block) || block < 0 || block > world.materials.length ||
          (block && (base[0] + i % 4 >= dims[0] || base[1] + Math.floor(i / 4) % 4 >= dims[1] || base[2] + Math.floor(i / 16) >= dims[2]))) throw new Error('Invalid voxel block');
    });
    if (!cells.some(Boolean)) continue;
    records.push(id, 0, 0, 0);
    for (let i = 0; i < 64; i += 2) records.push((cells[i] | (cells[i + 1] << 16)) >>> 0);
  }
  const materials = world.materials.flatMap(name => {
    if (!Object.hasOwn(textures, name)) throw new Error(`Unknown voxel material ${name}`);
    return [textures[name], 0, 0, 0];
  });
  const result = new Uint32Array(8 + records.length + materials.length);
  result.set([...dims, records.length / 36, materials.length / 4, count, 0, 0]);
  result.set(records, 8);
  result.set(materials, 8 + records.length);
  return result;
}

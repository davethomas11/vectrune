import { readFileSync, readdirSync } from 'node:fs';
import { expect, it, vi } from 'vitest';
import { sideLevel } from '../src/pixel3d/sidemap';

const fixture = JSON.parse(readFileSync(new URL('../../../tests/fixtures/guppie_sidemap.json', import.meta.url), 'utf8'));
const expected = JSON.parse(readFileSync(new URL('../../../tests/fixtures/guppie_sidemap_expected.json', import.meta.url), 'utf8'));

it('matches the native SideMap fixture for terrain and every returned collection', () => {
  vi.stubGlobal('__RuneSideMaps', { fg: fixture.foreground, bg: fixture.background });
  try {
    const { world, ...level } = sideLevel('fg', 'bg', fixture.options) as any;
    const chunks = Object.fromEntries(Object.entries(world.chunks).map(([id, cells]) => [
      id, (cells as number[]).flatMap((value, index) => value ? [[index, value]] : []),
    ]));
    expect({ ...level, chunks }).toEqual(expected);
  } finally {
    vi.unstubAllGlobals();
  }
});

it('matches native terrain and record counts for all Neon Circuit stages', () => {
  const directory = new URL('../../../examples/games/pixel-3d/neon_circuit/levels/', import.meta.url);
  const expected = JSON.parse(readFileSync(new URL('../../../tests/fixtures/guppie_neon_sidemap_metrics.json', import.meta.url), 'utf8'));
  const files = readdirSync(directory).filter(name => /^\d\d_.*\.rune$/.test(name)).sort();
  expect(files).toHaveLength(12);
  for (const file of files) {
    const source = readFileSync(new URL(file, directory), 'utf8');
    const maps: Record<string, unknown> = {};
    for (const block of source.split(/(?=^@SideMap\/)/m).filter(part => part.startsWith('@SideMap/'))) {
      const name = block.match(/^@SideMap\/(\S+)/)![1];
      const legend = JSON.parse(block.match(/legend\s*=\s*(\{[\s\S]*?\})\s*\ngrid:/)![1]);
      const rows = [...block.slice(block.indexOf('grid:') + 5).matchAll(/^\s*(".*")\s*$/gm)].map(match => JSON.parse(match[1]));
      const plane = block.match(/^plane_y\s*=\s*([0-9.]+)/m);
      const depth = block.match(/^depth_y\s*=\s*([0-9.]+)/m);
      const materials = block.match(/^materials\s*=\s*(\[.*\])/m);
      maps[name] = { width: rows[0].length, height: rows.length, rows, legend,
        ...(plane ? { planeY: Number(plane[1]) } : {}),
        ...(depth ? { depthY: Number(depth[1]) } : {}),
        ...(materials ? { materials: JSON.parse(materials[1]) } : {}) };
    }
    vi.stubGlobal('__RuneSideMaps', maps);
    try {
      const id = file.slice(0, 2);
      const level = sideLevel(`lvl_${id}_fg`, `lvl_${id}_bg`, { margin_z: 24 }) as any;
      const totals = Array(level.world.materials.length + 1).fill(0);
      for (const cells of Object.values(level.world.chunks) as number[][]) {
        for (const block of cells) if (block) totals[block]++;
      }
      expect({
        counts: [level.scenery.length, level.entities.length, level.barriers.length, level.hazards.length,
          level.ladders.length, level.boss_doors.length, level.checkpoints.length, level.pickups.length],
        chunks: Object.keys(level.world.chunks).length, totals, spawn_z: level.spawn.z,
        boss: level.boss.model, hp: level.boss.hp,
      }, file).toEqual(expected[id]);
    } finally {
      vi.unstubAllGlobals();
    }
  }
});

import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { validateWorld, voxelFill, voxelGet, voxelMove, voxelWorld } from '../src/pixel3d/voxel';

const expected = JSON.parse(readFileSync(new URL('../../../tests/fixtures/guppie_voxel_movement.json', import.meta.url), 'utf8'));

describe('native voxel movement fixture', () => {
  it('uses the same chunk order and edge-cell layout as the native host', () => {
    const world = voxelWorld(5, 5, 5, ['stone', 'wall']);
    voxelFill(world, [3, 3, 3], [2, 2, 2], 2);
    const chunks = Object.entries(world.chunks!).map(([id, cells]) =>
      [Number(id), cells.findIndex(block => block !== 0)]);
    expect(chunks).toEqual([[0, 63], [1, 60], [2, 51], [3, 48], [4, 15], [5, 12], [6, 3], [7, 0]]);
    const restored = validateWorld(JSON.parse(JSON.stringify(world)));
    voxelFill(restored, [3, 3, 3], [1, 1, 1], 0);
    expect(voxelGet(restored, 3, 3, 3)).toBe(0);
    expect(voxelGet(world, 3, 3, 3)).toBe(2);
  });

  it('matches Rune-Web jumping, stepping and blocked movement', () => {
    const world = voxelWorld(20, 20, 10, ['stone', 'wall']);
    voxelFill(world, [2, 4, 2], [5, 4, 1], 1);
    voxelFill(world, [9, 4, 3], [5, 4, 1], 1);
    const tuning = { jumpSpeed: 0.44, gravity: 0.035, autoStep: false };
    let player = { x: 6.3, y: 5.5, z: 3, angle: 0, pitch: 0, vz: 0 };
    for (let tick = 0; tick < 30; tick++) {
      player = voxelMove(world, player, tick < 25 ? 0.18 : 0, 0, tick === 0, tuning);
    }
    expect(player).toEqual(expected.jump);
    voxelFill(world, [10, 4, 4], [1, 4, 1], 2);
    player = { x: 9.5, y: 5.5, z: 4, angle: 0, pitch: 0, vz: 0 };
    expect(voxelMove(world, player, 0.5, 0)).toEqual(expected.step);
    expect(voxelMove(world, player, 0.5, 0, false, tuning)).toEqual(expected.blocked);
  });
});

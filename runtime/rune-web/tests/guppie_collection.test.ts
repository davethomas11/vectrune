import { describe, expect, it } from 'vitest';
import { guardGuppieCollections, guardGuppieFixedArrays, GuppieCollectionError } from '../src/guppie_collection';

describe('shared Guppie model collections', () => {
  it('keeps implicit arrays absent until assigned and does not apply scene defaults', () => {
    const state: Record<string, unknown> = { scene: [] };
    guardGuppieCollections(state, ['scene', 'pending'], [], ['scene', 'pending'], ['pending']);
    expect(JSON.stringify(state)).toBe('{"scene":[]}');
    state.pending = [];
    const item = { x: 1, y: 2, model: 'cube' };
    (state.pending as object[]).push(item);
    expect(item).not.toHaveProperty('z');
    (state.scene as object[]).push(item);
    expect(item).toHaveProperty('z', 0);
    const old = state.pending;
    state.pending = [];
    expect((old as object[])[0]).toBe(item);
    expect(() => { state.pending = null; }).toThrow('invalid collection pending');
  });
  it('preserves object identity while applying model defaults', () => {
    const state: { first: Array<{ x: number; y: number; model: string }>; second: Array<{ x: number; y: number; model: string }> } = { first: [], second: [] };
    guardGuppieCollections(state, ['first', 'second'], [], ['first', 'second']);
    const item = { x: 1, y: 2, model: 'cube' };
    state.first.push(item);
    state.second.push(state.first[0]);
    expect(state.second[0]).toBe(item);
    state.second[0].x = 5;
    expect(state.first[0].x).toBe(5);
    expect(state.first[0]).toMatchObject({ z: 0, angle: 0, pitch: 0, scale: 1, visible: true, dissolve: 0 });
    state.first = [];
    expect(state.second[0].x).toBe(5);
  });

  it('fills defaults in place when replacing a model collection', () => {
    const state: { models: Array<{ x: number; y: number; model: string }> } = { models: [] };
    guardGuppieCollections(state, ['models']);
    const item = { x: 1, y: 2, model: 'cube' };
    state.models = [item];
    expect(state.models[0]).toBe(item);
    expect(item).toMatchObject({ pitch: 0, dissolve: 0 });
  });
});

describe('fixed Guppie array replacements', () => {
  it('keeps checked access after a same-length replacement', () => {
    const state = { values: [1, 2] };
    guardGuppieFixedArrays(state, ['values']);
    state.values = [3, 4];
    expect(state.values[0]).toBe(3);
    state.values[1] = 5;
    expect(state.values[1]).toBe(5);
    expect(() => state.values[2]).toThrow(GuppieCollectionError);
    expect(() => { state.values[2] = 9; }).toThrow(GuppieCollectionError);
  });

  it('rejects length changes without replacing the original array', () => {
    const state = { values: [1, 2] };
    guardGuppieFixedArrays(state, ['values']);
    expect(() => { state.values = []; }).toThrow('requires 2 elements');
    expect(() => { state.values = [1, 2, 3]; }).toThrow('requires 2 elements');
    expect(state.values).toEqual([1, 2]);
  });
});

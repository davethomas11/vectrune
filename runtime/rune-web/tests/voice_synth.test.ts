import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { install } from '../src/pixel/native_audio';
import { playModeledVoice, validateVoice } from '../src/voice_synth';
import type { VoiceDefinition } from '../src/types';

type Envelope = { initial:number; events:Array<{time:number; value:number; ramp:string}> };
type Command = {
  kind:string; wave:string; start:number; end:number; frequency:Envelope;
  gains:Array<{envelope:Envelope}>; filters:Array<{frequency:Envelope}>;
  modulations:Array<{start:number; rate:number; depth:Envelope}>;
};
let commands: Command[];
function model(): VoiceDefinition {
  return {
    volume:.2,envelope:{attack:.1,decay:.2,sustain:.8,release:.5},
    envelopes:{breath:{attack:.01,decay:.1,sustain:.2,release:.1}},
    filter:{type:'lowpass',start:500,cutoff:3200,q:.7,attack:.2},
    vibrato:{rate:5,depth:8,delay:.12,attack:.24},
    layers:[
      {kind:'oscillator',wave:'sine',ratio:1,detune:-6,level:.6},
      {kind:'oscillator',wave:'sine',ratio:2,detune:6,level:.3},
      {kind:'noise',ratio:1,detune:0,level:.1,envelope:'breath',
        filter:{type:'bandpass',cutoff:1600,q:.7,attack:0}},
    ],
  };
}
beforeEach(() => {
  commands = [];
  for (const key of ['window','AudioContext','setInterval','clearInterval','requestAnimationFrame','cancelAnimationFrame'])
    vi.stubGlobal(key, Reflect.get(globalThis,key));
  vi.stubGlobal('__runeAudioNow', () => 0);
  vi.stubGlobal('__runeAudioRate',48000);
  vi.stubGlobal('__runeAudioSend',(json:string) => commands.push(JSON.parse(json)));
  install();
});
afterEach(() => { vi.restoreAllMocks(); vi.unstubAllGlobals(); });

describe('portable modeled voice synthesis', () => {
  it('normalizes layers, preserves detuning/filter sweeps and shares delayed vibrato without an audible LFO', () => {
    const ctx = new AudioContext(), voice = model();
    validateVoice(voice);
    playModeledVoice(ctx,voice,220,.2,1,ctx.destination,.5);
    expect(commands).toHaveLength(3);
    expect(commands.map(c => c.wave)).toEqual(['sine','sine','noise']);
    expect(commands[0].frequency.events[0].value).toBeCloseTo(220 * 2 ** (-6/1200));
    expect(commands[1].frequency.events[0].value).toBeCloseTo(440 * 2 ** (6/1200));
    expect(commands[0].gains[0].envelope.events[0].value).toBeCloseTo(.6);
    expect(commands[0].gains[1].envelope.events[1].value).toBeCloseTo(.1);
    expect(commands.every(c => Math.abs(c.end - 1.705) < 1e-10)).toBe(true);
    expect(commands[0].modulations).toEqual(commands[1].modulations);
    expect(commands[0].modulations[0].depth.events).toEqual([
      {time:.2,value:0,ramp:'set'},{time:.32,value:0,ramp:'set'},
      {time:.56,value:8,ramp:'linear'},
    ]);
    expect(commands[2].modulations).toEqual([]);
    expect(commands[2].filters).toHaveLength(2);
    expect(commands[0].filters[0].frequency.events.at(-1)?.value).toBe(3200);
  });
  it('fits short-note envelopes to their gates, excludes ultrasonic partials and cleans nodes after release', () => {
    const ctx = new AudioContext(), voice = model();
    const oscillators = vi.spyOn(ctx,'createOscillator'), noise = vi.spyOn(ctx,'createBufferSource');
    const gains = vi.spyOn(ctx,'createGain');
    playModeledVoice(ctx,voice,15000,.2,.05,ctx.destination);
    expect(commands).toHaveLength(2);
    expect(commands[0].modulations).toEqual([]);
    const events = commands[0].gains.at(-1)!.envelope.events;
    expect(events.map(e => e.time)).toEqual([...events.map(e => e.time)].sort((a,b) => a-b));
    const disconnects = gains.mock.results.map(result => vi.spyOn(result.value,'disconnect'));
    for (const result of [...oscillators.mock.results,...noise.mock.results])
      result.value.onended?.call(result.value,new Event('ended'));
    expect(disconnects.every(disconnect => disconnect.mock.calls.length === 1)).toBe(true);
  });
  it('reuses noise buffers and rejects invalid voice parameters', () => {
    const ctx = new AudioContext(), buffers = vi.spyOn(ctx,'createBuffer');
    playModeledVoice(ctx,model(),220,.2,1,ctx.destination);
    playModeledVoice(ctx,model(),330,1.4,1,ctx.destination);
    expect(buffers).toHaveBeenCalledOnce();
    const invalid = model(); invalid.layers[0].ratio = NaN;
    expect(() => validateVoice(invalid)).toThrow('ratio');
    invalid.layers[0].ratio = 1; invalid.layers[2].envelope = 'missing';
    expect(() => validateVoice(invalid)).toThrow('Unknown voice envelope');
  });
});

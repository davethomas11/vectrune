import { describe, expect, it } from 'vitest';
import { pasteScoreNotes, scoreTrackMeasures, scoreTrackPatterns } from '../src/score_editing';

describe('score note paste', () => {
  it('keeps source notes and preserves the copied chord, offsets, and lengths', () => {
    const result = pasteScoreNotes('A4:8 |', 16, 2, 16, [
      { offset: 0, pitch: 'E4', ticks: 4 },
      { offset: 0, pitch: 'G4', ticks: 2 },
      { offset: 3, pitch: 'F4', ticks: 1 },
    ]);
    expect(result).toHaveProperty('score');
    if ('score' in result) {
      expect(scoreTrackPatterns(result.score, 16, 2)).toEqual([
        'A4:8 -:2 -:4 -:8 | E4:4 -:2 -:4',
        '-:1 | G4:8 -:16 F4:16 -:2 -:4',
      ]);
    }
  });

  it('rejects the whole paste if a later note reaches across a bar line', () => {
    expect(pasteScoreNotes('', 16, 2, 13, [
      { offset: 0, pitch: 'E4', ticks: 1 },
      { offset: 2, pitch: 'G4', ticks: 4 },
    ])).toEqual({ error: 'bars' });
  });

  it('treats enharmonic pitches as the same note for overlap checks', () => {
    expect(pasteScoreNotes('Bb4:4', 16, 1, 0, [
      { offset: 0, pitch: 'C4', ticks: 2 },
      { offset: 1, pitch: 'A#4', ticks: 2 },
    ])).toEqual({ error: 'overlap' });
  });
});

describe('score measure views', () => {
  it('retains raw notes across an explicit bar line and clips only the playback patterns', () => {
    const score = '[C4,E4]:2 G4:2 | F4:4 # second measure';
    expect(scoreTrackMeasures(score, 12)).toEqual([
      ['C4:2 G4:2', 'F4:4'],
      ['E4:2', ''],
    ]);
    expect(scoreTrackPatterns(score, 12, 2)).toEqual([
      'C4:2 G4:4 | F4:4 -:2',
      'E4:2 -:4 | -:2 -:4',
    ]);
  });
});

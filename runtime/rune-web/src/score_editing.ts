// Fixed-measure score editing in sixteenth-note ticks.
const TICKS_PER_WHOLE = 16;

export function scoreTokenTicks(token: string, barTicks: number): number {
  const denominator = Number(token.match(/:([\d.]+)$/)?.[1]) || 8;
  return denominator === 1 ? barTicks : Math.max(1, Math.round(TICKS_PER_WHOLE / denominator));
}

function withTicks(token: string, ticks: number): string {
  return token.replace(/:[\d.]+$/, '') + ':' + TICKS_PER_WHOLE / ticks;
}

export function isScoreRest(token: string): boolean {
  return /^(?:-|rest|r|_)(?::|$)/i.test(token);
}

// Explicit separators anchor a measure even if an older score overfills it.
// Older continuous scores acquire measure boundaries from their note onsets.
function scoreMeasures(score: string, barTicks: number): string[][] {
  const clean = score.replace(/^\s*#.*$/gm, '').replace(/\s+#.*$/gm, '');
  const tokens = (part: string) => part.trim().match(/\[[^\]]*\](?::[^\s]+)?|\S+/g) ?? [];
  if (clean.includes('|')) return clean.split('|').map(tokens);

  const measures: string[][] = [[]];
  let tick = 0;
  for (const token of tokens(clean)) {
    if (tick >= barTicks) {
      measures.push([]);
      tick = 0;
    }
    measures[measures.length - 1].push(token);
    tick += scoreTokenTicks(token, barTicks);
  }
  return measures;
}

interface ScoreSpan {
  token: string;
  tick: number;
  ticks: number;
}

function measureSpans(tokens: string[], barTicks: number, clip: boolean): ScoreSpan[] {
  const spans: ScoreSpan[] = [];
  let tick = 0;
  for (const token of tokens) {
    if (clip && tick >= barTicks) break;
    const duration = scoreTokenTicks(token, barTicks);
    const ticks = clip ? Math.min(duration, barTicks - tick) : duration;
    if (!isScoreRest(token)) spans.push({ token, tick, ticks });
    tick += ticks;
  }
  return spans;
}

function appendRests(tokens: string[], ticks: number): void {
  for (const length of [16, 8, 4, 2, 1]) {
    while (ticks >= length) {
      tokens.push(withTicks('-', length));
      ticks -= length;
    }
  }
}

function serializeMeasure(spans: ScoreSpan[], barTicks: number, pad: boolean): string {
  const tokens: string[] = [];
  let tick = 0;
  for (const span of spans) {
    appendRests(tokens, span.tick - tick);
    tokens.push(withTicks(span.token.replace(/\s+/g, ''), span.ticks));
    tick = span.tick + span.ticks;
  }
  if (pad) appendRests(tokens, barTicks - tick);
  return tokens.join(' ');
}

export function scoreTrackPattern(score: string, barTicks: number, bars: number): string {
  const measures = scoreMeasures(score, barTicks);
  return Array.from({ length: bars }, (_, index) =>
    serializeMeasure(measureSpans(measures[index] ?? [], barTicks, true), barTicks, true),
  ).join(' | ');
}

function tokenPitches(token: string): string[] {
  return token.replace(/:[\d.]+$/, '').replace(/[\[\]]/g, '').split(/[,+]/);
}

export function scoreLanes(score: string, barTicks: number): string[] {
  return score.split('\n').flatMap(line => {
    if (!/[\[+,]/.test(line)) return [line];
    const measures = scoreMeasures(line, barTicks).map(tokens => measureSpans(tokens, barTicks, false));
    const count = Math.max(1, ...measures.flatMap(spans => spans.map(span => tokenPitches(span.token).length)));
    return Array.from({ length: count }, (_, index) => measures.map(spans => {
      const part = [];
      for (const span of spans) {
        const pitch = tokenPitches(span.token)[index];
        if (pitch) part.push({ ...span, token: pitch });
      }
      return serializeMeasure(part, barTicks, false);
    }).join(' | '));
  });
}

/** Return unpadded measure text for each monophonic lane. */
export function scoreTrackMeasures(score: string, barTicks: number): string[][] {
  return scoreLanes(score, barTicks).map(lane =>
    scoreMeasures(lane, barTicks).map(tokens => tokens.join(' ')),
  );
}

export function scoreTrackPatterns(score: string, barTicks: number, bars: number): string[] {
  return scoreLanes(score, barTicks).map(lane => scoreTrackPattern(lane, barTicks, bars));
}

function pitchKey(pitch: string): string {
  const match = /^([A-G])([#b]?)(\d+)$/i.exec(pitch);
  if (!match) return pitch.toLowerCase();
  const semitones: Record<string, number> = { C: 0, D: 2, E: 4, F: 5, G: 7, A: 9, B: 11 };
  const accidental = match[2] === '#' ? 1 : match[2] ? -1 : 0;
  return String(Number(match[3]) * 12 + semitones[match[1].toUpperCase()] + accidental);
}

export interface ScoreNotePlacement {
  bar: number;
  tick: number;
  pitch: string;
  ticks?: number;
  source?: { bar: number; tick: number; lane: number };
  resizeBy?: number;
}

export function placeScoreNote(score: string, barTicks: number, bars: number, edit: ScoreNotePlacement) {
  const { bar, tick, source, resizeBy } = edit;
  if (bar < 1 || bar > bars || tick < 0 || tick >= barTicks) return;
  const lanes = scoreLanes(score, barTicks).map(lane => scoreMeasures(lane, barTicks));
  for (const lane of lanes) while (lane.length < bars) lane.push([]);
  const sourceSpans = source ? measureSpans(lanes[source.lane]?.[source.bar - 1] ?? [], barTicks, false) : undefined;
  const original = sourceSpans?.find(span => span.tick === source?.tick);
  if (source && !original) return;
  const originalTicks = original && source ? Math.min(original.ticks, barTicks - source.tick) : 0;
  const targetSpans = lanes.map((lane, index) => {
    const spans = measureSpans(lane[bar - 1] ?? [], barTicks, false);
    return source?.bar === bar && source.lane === index ? spans.filter(span => span.tick !== source.tick) : spans;
  });
  const samePitch = targetSpans.flat().filter(span => pitchKey(tokenPitches(span.token)[0]) === pitchKey(edit.pitch));
  const next = Math.min(barTicks, ...samePitch.filter(span => span.tick > tick).map(span => span.tick));
  const requested = source ? originalTicks + (resizeBy ?? 0) : edit.ticks ?? 1;
  const ticks = !source || resizeBy !== undefined ? Math.max(1, Math.min(next - tick, requested)) : requested;
  const overlaps = (span: ScoreSpan) => tick < span.tick + span.ticks && span.tick < tick + ticks;

  if (tick + ticks > barTicks || samePitch.some(overlaps)) return { ticks, valid: false };
  if (source && source.bar === bar && source.tick === tick && original && tokenPitches(original.token)[0] === edit.pitch &&
      ticks === originalTicks) return { ticks, valid: true, lane: source.lane };

  const preferred = source?.lane ?? 0;
  let lane = targetSpans[preferred] && !targetSpans[preferred].some(overlaps)
    ? preferred
    : targetSpans.findIndex(spans => !spans.some(overlaps));
  if (lane === -1) {
    lane = lanes.length;
    lanes.push(Array.from({ length: bars }, () => []));
    targetSpans.push([]);
  }
  if (source && sourceSpans) {
    const remaining = sourceSpans.filter(span => span.tick !== source.tick);
    lanes[source.lane][source.bar - 1] = [serializeMeasure(remaining, barTicks, false)];
  }
  const target = targetSpans[lane];
  target.push({ token: edit.pitch, tick, ticks });
  target.sort((a, b) => a.tick - b.tick);
  lanes[lane][bar - 1] = [serializeMeasure(target, barTicks, false)];

  const joined = lanes.map(measures => Array.from(measures, tokens => tokens?.join(' ') || '').join(' | ').trim());
  while (joined.length > 1 && !/[^|\s]/.test(joined[joined.length - 1])) joined.pop();
  return { ticks, valid: true, lane, score: joined.join('\n') };
}

/** Remove a note from one lane of a fixed-measure score. */
export function removeScoreNote(score: string, barTicks: number, bars: number, bar: number, tick: number, lane: number) {
  const lanes = scoreLanes(score, barTicks);
  if (bar < 1 || bar > bars || lanes[lane] === undefined) return;
  const measures = scoreMeasures(lanes[lane], barTicks);
  const spans = measureSpans(measures[bar - 1] ?? [], barTicks, false);
  const remaining = spans.filter(span => span.tick !== tick);
  if (remaining.length === spans.length) return;
  while (measures.length < bars) measures.push([]);
  measures[bar - 1] = [serializeMeasure(remaining, barTicks, false)];
  lanes[lane] = measures.map(tokens => tokens.join(' ')).join(' | ').trim();
  while (lanes.length > 1 && !/[^|\s]/.test(lanes[lanes.length - 1])) lanes.pop();
  return lanes.join('\n');
}

export interface ScoreCopiedNote {
  offset: number;
  pitch: string;
  ticks: number;
}

/** Build the entire paste before committing, keeping every original note in place. */
export function pasteScoreNotes(
  score: string,
  barTicks: number,
  bars: number,
  start: number,
  notes: ScoreCopiedNote[],
): { score: string } | { error: 'bars' | 'overlap' } {
  const lanes = scoreLanes(score, barTicks).map(lane => scoreMeasures(lane, barTicks));
  const measures = new Map<number, ScoreSpan[][]>();
  for (const note of notes) {
    const column = start + note.offset;
    const bar = Math.floor(column / barTicks);
    const tick = column % barTicks;
    if (bar < 0 || bar >= bars || tick + note.ticks > barTicks) return { error: 'bars' };

    let spans = measures.get(bar);
    if (!spans) {
      spans = lanes.map(lane => measureSpans(lane[bar] ?? [], barTicks, false));
      measures.set(bar, spans);
    }
    const pitch = pitchKey(note.pitch);
    const overlaps = (span: ScoreSpan) => tick < span.tick + span.ticks && span.tick < tick + note.ticks;
    if (spans.some(lane => lane.some(span => overlaps(span) && pitchKey(tokenPitches(span.token)[0]) === pitch))) {
      return { error: 'overlap' };
    }

    let lane = spans.findIndex(part => !part.some(overlaps));
    if (lane === -1) {
      lane = spans.length;
      lanes.push([]);
      for (const measure of measures.values()) measure.push([]);
    }
    spans[lane].push({ token: note.pitch, tick, ticks: note.ticks });
  }

  for (const [bar, spans] of measures) {
    for (const [index, lane] of spans.entries()) {
      lane.sort((a, b) => a.tick - b.tick);
      lanes[index][bar] = [serializeMeasure(lane, barTicks, false)];
    }
  }
  for (const lane of lanes) while (lane.length < bars) lane.push([]);
  return { score: lanes.map(lane => Array.from(lane, tokens => tokens?.join(' ') ?? '').join(' | ').trim()).join('\n') };
}

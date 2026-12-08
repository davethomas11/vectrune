interface TempoMark {
  beat: number;
  time: number;
  bpm: number;
}

/** Beat/time mapping shared by the scheduler and the audible playhead. */
export class MusicClock {
  private readonly marks: TempoMark[];

  constructor(time: number, bpm: number, beat = 0) {
    this.marks = [{ time, bpm, beat }];
  }

  private at(position: number, key: 'beat' | 'time'): TempoMark {
    let i = this.marks.length - 1;
    while (i > 0 && this.marks[i][key] > position) i--;
    return this.marks[i];
  }

  beatAt(time: number): number {
    const mark = this.at(time, 'time');
    return mark.beat + (time - mark.time) / (60 / mark.bpm);
  }

  timeAt(beat: number): number {
    const mark = this.at(beat, 'beat');
    return mark.time + (beat - mark.beat) * (60 / mark.bpm);
  }

  tempoAt(time: number): number {
    return this.at(time, 'time').bpm;
  }

  pendingTempoChanges(after: number): TempoMark[] {
    return this.marks.filter(mark => mark.time > after);
  }

  changeAfter(bpm: number, scheduledUntil: number): TempoMark | undefined {
    // Already submitted voices keep their timestamps. Replace any change
    // beyond lookahead and place the new tempo on the next whole beat.
    while (this.marks.length > 1 && this.marks[this.marks.length - 1].time > scheduledUntil) {
      this.marks.pop();
    }
    if (this.tempoAt(scheduledUntil) === bpm) return;
    const beat = Math.max(Math.floor(this.beatAt(scheduledUntil)) + 1, this.marks[0].beat);
    const mark = { beat, time: this.timeAt(beat), bpm };
    this.marks.push(mark);
    return mark;
  }
}

export function audioPresentationTime(audio: AudioContext): number {
  const marker = audio.getOutputTimestamp?.();
  if (marker?.performanceTime && marker.contextTime !== undefined) {
    return Math.min(audio.currentTime, marker.contextTime + (performance.now() - marker.performanceTime) / 1000);
  }
  return audio.currentTime - (audio.baseLatency || 0) - (audio.outputLatency || 0);
}

# Modeled music voices

`@Voice/<name>` defines a reusable additive/subtractive instrument for `@Music`
and `@AsciiMusic`. Select it explicitly in `instruments` with `"voice:<name>"`.
Names are case-insensitive; imports can contain voice declarations. Only models
used by a score are embedded in its payload. Existing builtin instruments,
note strings, tempos, arrangements and effects remain unchanged.

```rune
@Voice/flute
volume = 0.28
envelope = {"attack":0.04,"decay":0.12,"sustain":0.8,"release":0.16}
envelopes = {
    "breath": {"attack":0.015,"decay":0.18,"sustain":0.18,"release":0.1}
}
filter = {"type":"lowpass","cutoff":6500,"q":0.7}
vibrato = {"rate":5.2,"depth":8,"delay":0.12,"attack":0.24}
layers:
    oscillator sine ratio=1 level=0.82
    oscillator sine ratio=2 level=0.12
    oscillator sine ratio=3 level=0.03
    noise level=0.035 envelope=breath filter=bandpass cutoff=1600 q=0.9

@Music/theme
tempo = 100
bars = 1
instruments = {"lead":"voice:flute"}
lead:
    D4:4 F4:4 A4:4 D5:4
```

## Primitives and units

`layers:` is an ordered list of compact instructions, analogous to sprite
`shapes:`. Each line is `oscillator <waveform> key=value ...` or `noise key=value ...`.
Waveforms are `sine`, `triangle`, `sawtooth` and `square`. Attributes are:

| Attribute | Meaning | Default / bounds |
|---|---|---|
| `ratio` | Multiple of the played note's frequency; oscillator only | 1 / 0.125-16 |
| `detune` | Static pitch offset in cents; oscillator only | 0 / -100-100 |
| `level` | Relative layer amplitude | 0.5 / 0-1 |
| `envelope` | Name from the root `envelopes` object | None |
| `filter` | `lowpass`, `highpass` or `bandpass` | None |
| `cutoff` | Layer filter frequency in Hz; requires `filter` | 2000 / 20-20000 |
| `q` | Layer filter resonance; requires `filter` | 0.7 / 0.1-10 |

Root `volume` defaults to 0.22 and accepts 0-0.5. Layer levels are divided by
their sum; existing chord headroom is applied separately. Silent layers are
skipped, and oscillator partials beyond the safe Nyquist range are omitted.

Root `envelope` and named `envelopes` use attack, decay and release in seconds
(0-5), and sustain as a fraction (0-1). Defaults are 0.01, 0.08, 0.12 and 0.75
respectively. Named envelopes multiply the root envelope. Short notes compress
attack/decay to fit their unchanged gate; release follows the gate. One-shot
songs keep modeled release tails connected before stopping.

Root `filter` requires `type` and `cutoff`; `q` defaults to 0.7. Optional `start`
and `attack` sweep from an initial cutoff to `cutoff` in up to 5 seconds,
limited to the note gate. Filter frequencies use the bounds above and are
capped below the host's Nyquist limit.

Root `vibrato` requires `rate` in Hz (0.1-12) and `depth` in cents (0-50).
Optional `delay` (0-10 seconds) and `attack` (0-5 seconds) defer and fade in
the modulation. Vibrato affects oscillators, not noise.

## Portability and limits

Browser Web Audio and native PCM hosts share the voice model, envelopes,
detuning, filters and delayed sine vibrato. Native pitch modulation uses a
bounded control rate; its existing mixer limit is 128 simultaneous carrier
voices. Browser song effects still use Web Audio; this feature does not add
native reverb, delay or chorus DSP.

Up to 64 voices, eight layers per voice and eight named envelopes are allowed.
A model needs at least one positive layer level. Unknown references, properties,
waveforms, envelopes, invalid numbers and duplicate voice/layer attribute
declarations fail explicitly. Noise does not accept `ratio` or `detune`.

This is timbre modeling, not physical simulation of a flute or bowed instrument.
There is no FM graph, sample library or voice inheritance in this version.
`vectrune fmt --line-width 100` wraps JSON properties while preserving compact
layer lines; it does not split a primitive instruction.

Evergreen's [voice presets](../../examples/games/evergreen/voices.rune) provide
a harmonic flute with breath noise and a detuned sawtooth/triangle string
ensemble with bow noise, soft onset and a brightness sweep. A warm bass combines
sine/triangle layers with a short pluck envelope and a darkening lowpass sweep.
A bell combines inharmonic sine partials with a brief strike and faster-decaying
upper overtones above a ringing fundamental. Neither bass nor bell uses vibrato.
Nine Evergreen scores use modeled bass throughout; bass stays dry. The village retains its
flute/string/bell palette. The sixteen-bar outdoor score uses a brighter reed
lead, quicker string ensemble and plucked harp accents, preserving its notes
and tempo. The Crown's eight-bar score layers bell, strings, bass and flute at
76 BPM. Additional modeled presets provide a filtered detuned horn, soft
harmonic choir, marimba with short mallet overtones/noise, and inharmonic glass.
New valley/highland/marsh arrangements use different combinations; ordinary
dungeons use glass/choir and guardians horn/quicker strings. These are example
presets using existing voice primitives, not new language syntax. See
the [adventure guide](../examples/evergreen.md).

Sources: `src/apps/rune_web/voices.rs`, `src/apps/ascii_animator/music.rs`,
`runtime/rune-web/src/voice_synth.ts`, `runtime/rune-web/src/audio.ts`,
`runtime/rune-web/src/pixel/native_audio.ts`, `src/apps/pixel/native_audio.rs`.
Regressions: `tests/music_voices.rs`, `runtime/rune-web/tests/voice_synth.test.ts`.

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

## Voice Modeler

Open **Tools → Voice Modeler** on the teaching site, or run
`vectrune examples/rune-web/tools/voice_modeler/voice_modeler.rune`. Start with a preset
and drag the rotary controls vertically, or focus a control and use the arrow
keys. The rack has up to eight oscillator or noise layers with individual
levels, optional envelopes and filters, plus shared amplitude, cutoff sweep,
vibrato, two-operator FM and volume controls. Choose **FM Bell** for a starting
patch, or turn on **Enable FM** and adjust **Mod ratio**, **Mod depth** and the
modulator envelope. Enabling FM opens the module and shows the envelope shape
beside the knobs on wide screens and below them on narrow screens.

Try **Tine Keys** for FM electric piano, **Bowed Glass** for a slow shimmering
swell, or **Vowel Choir** for resonant vocal tones. **Acid Pulse** sweeps a
resonant bass filter, **Wire Pluck** adds a brief pick sound, and **Dust Snare**
layers filtered noise with a short pitched body.

Hold **A W S E D F T G Y H U J K** or press the on-screen piano keys to play
C4–C5. Click cells to edit the 16-step loop and use Play to audition it at the
selected tempo. Adjustments apply to the next triggered note. Open **Rune source**
to copy or download the `@Voice` block, then select `voice:<name>` in a score.
To reopen a patch, paste Rune source or choose a `.rune` file and use
**Import @Voice**. If the file contains several voices, select one from the
list. Layers that reference the same named envelope share its settings.
Import reads declarations locally, and the piano roll auditions the selected
voice.

### Use a modeled voice in Rune Studio

In Voice Modeler, open **Rune source** and choose **Send to Rune Studio**.
Open Studio on the same site, or use **Import @Voice → Get from Voice Modeler**
in a Studio tab you already have open. For a local build or a file from someone
else, paste the Rune source or choose a Rune file in the same import panel.

Choose Lead, Bass, or Chords, select a patch if the file contains more than one,
and apply it to the track. The custom voice is available to the other pitched
tracks in that song. Audition it from Studio's keys or play the arrangement.
Save keeps imported patches with the song. Export includes the `@Voice`
declarations used by its tracks and parallel layers. A `@Music` section or
effects rack in the imported file stays with the original score.

Open **Glass Circuit · Custom voice** from Studio's song list to hear the
Glass Keys FM patch on Lead. Its export includes the patch and the full
arrangement.

### Effects rack

Open **Effects rack** to audition the browser score effects on live keys and
the piano roll. Each module has its own switch. The rack includes output
filter, bitcrush and drive, chorus, delay, and reverb. Turn on **Filter LFO**
to sweep the output cutoff with the selected waveform, rate, and depth.
**Tempo sync** swaps the Hz control for a beat division. The display shows one
cycle of the waveform and the current phase while auditioning. The BPM control
sets the preview tempo and the tempo written to the exported score.

The **Dubstep** preset group loads **Wobble Sub** (eighth-note triangle sweep),
**Razor Growl** (FM and a sixteenth-note saw sweep), or **Halfstep Stab** (a
quarter-note triplet square sweep). These presets load their own effects at
140 BPM.

With an effect enabled, **Rune source** shows the voice, a named
`@AudioEffects` block, and a one-bar `@Music` example that references it.
Use **Copy Rune source** or
**Download browser score** to save the complete example. Reimport it to restore
the voice and the effects. Use **Download @Voice .rune** for a portable voice
patch for browser and native scores.

#### Reusable audio effects

```rune
@AudioEffects/stage/sweep
filter = {
  "type": "lowpass",
  "cutoff": 900,
  "q": 1.2,
  "lfo": {"division": "1/8", "depth": 2, "wave": "triangle"}
}
reverb = {"decay": 1.2, "wet": 0.15}

@Music/theme
tempo = 140
effects = "stage/sweep"
lead:
    C4:4 E4:4 G4:4 A4:4
```

Scores can share a rack from the same file or an import, using a
case-insensitive name. Rack properties are `filter`, `reverb`, `delay`,
`crush` (or `drive`), `chorus`, and optionally `tracks` for per-track
sends. A score can replace a named rack's effect with a top-level property
and replace its sends with `track_effects`. Inline `effects = { ... }` and
top-level shorthand still work. With an inline object, its properties take
priority over shorthand.

#### Route the rack by channel

Set `channels` to the named channels that should receive the rack. Omit the
list to apply it to every channel. An individual effect can specify its
own `channels` list, also accepted as `tracks`. Use an empty list to bypass
an effect everywhere until a channel opts in.

```rune
@AudioEffects/verse
channels = ["lead", "harmony"]
filter = {"cutoff":900,"lfo":{"division":"1/8","depth":2}}
delay = {"time":0.25,"wet":0.2,"channels":["harmony"]}

@Music/theme
effects = "verse"
track_effects = {"lead":{"filter":0},"harmony":{"delay":0.35}}
lead = C4:4 E4:4 G4:4 A4:4
bass = C2:2 G2:2
harmony = E3:2 B3:2
```

`track_effects` overrides the rack's send map for that score. An explicit
channel value overrides the channel list. Use values from 0–1 for delay,
reverb, and chorus sends. For the filter and bitcrush/drive inserts, 0
bypasses the insert and a positive value enables it. The channel's dry
signal remains routed through its enabled inserts. Browser playback supports the full rack. Native PCM supports filter routing
(including the filter LFO) as well as master hall reverb, damped delay, chorus,
and bitcrush/drive effects.

#### Process the combined song

In `@Music`, set `master_effects` to a named `@AudioEffects` rack or an inline
effect object. This stage receives the combined track output, including
its effect returns. Configure channel routing through `effects` and
`track_effects`. The master rack processes the entire mix.

```rune
@AudioEffects/master_filter
filter = {"type":"lowpass","cutoff":10800,"q":0.7}

@Music/theme
master_effects = "master_filter"
lead = C4:4 E4:4 G4:4 A4:4
```

Rune Studio's **Mixer** exposes these layers as **Master** and the four
track channels. Its saved songs and exports preserve the two racks.

#### Put filter modulation in a voice

In Voice Modeler, enable the output filter and set **Apply filter to → Voice
patch** to keep the filter settings in the exported `@Voice`. This filter
travels with the instrument into Rune Studio or any score that uses it.
Choose **Song mix** to export it as a score effect.

```rune
@AudioEffects/reed-motion
filter = {"type":"lowpass","cutoff":900,"lfo":{"division":"1/8T","depth":2,"wave":"triangle"}}

@Voice/reed
effects = "reed-motion"
layers:
    oscillator sawtooth level=0.6

@Music/theme
tempo = 120
instruments = {"lead":"voice:reed"}
lead = E4:2 G4:2
bass = C2:1
```

A voice accepts an inline `effects = {"filter":{...}}` object or a named
filter-only rack. Each note starts its own modulation cycle, using the
score tempo for beat divisions. This works in browser and native PCM,
including voices used by `@AsciiMusic`.

`filter.lfo.rate` sets a free-running speed in Hz (0.05–20, default 1).
Use `division` for a tempo-linked cycle instead of `rate`. Straight divisions
are `1/1`, `1/2`, `1/4`, `1/8`, `1/16`, and `1/32`. Triplet divisions are
`1/4T`, `1/8T`, and `1/16T`; dotted divisions are `1/4D` and `1/8D`. One
cycle of `1/8` at 140 BPM takes half a quarter-note beat (about 4.67 Hz).
The depth is cutoff excursion in octaves on either side of center
(0–4, default 1).
`wave` accepts `sine` (default), `triangle`, `square`, or `sawtooth`.
The score LFO runs on the routed filter in browser and native PCM game
playback. Browser tempo changes update the LFO at the scheduler's tempo
boundary. Native notes use the tempo changes known when they are scheduled.
`@AsciiMusic` supports portable voice filters.

Use **Voice name** and **Save preset** to store the current patch, effects, and
tempo under **My presets** in this browser. Saving the same name updates the preset.

### Percussion tab

The **Percussion** tab starts with kick, snare, hi-hat, clap, and tom. Add a
named pad from any template, start from **Blank Oscillator** or **Blank Noise**,
or use **Duplicate pad** to make an independent variant. **Pad name** renames
the selected pad in the kit and sequencer.

Click a pad or press **1–9** to audition the first nine pads. Use the quick
knobs for pitch, decay, tone, snap, and level. **Advanced pad sound** opens the
full voice editor with oscillator and noise layers, envelopes, filters, vibrato,
and FM. After the first advanced edit, the full editor controls the sound and
the pitch knob still sets the note in `@Kit`.

Toggle hits in the 16-step sequencer and play the loop at the selected BPM.
Use **Mute** to silence a pad or **Solo** to hear only the selected solo pads.
The **M** and **S** buttons beside the sequencer lanes mirror the pad rack
buttons. Mute takes priority when both are on. These controls apply to live
audition and playback, and the export includes every pad and programmed hit.

**Download kit .rune** writes the pad voices and a reusable `@Kit` mapping,
then a `@Percussion` pattern and a `@Music` score that references it. Open
**Drum kit Rune source** to paste the source or choose a Rune file and
**Import kit**. This loads pad names, pitches, voices, steps, and score tempo
as the current kit. Select a kit and pattern when the file contains several.
The sequencer imports a single 16-step bar in 4/4. Older exports use the
`@Kit` pad keys for custom names.

### Kits and percussion notation

```rune
@Voice/kick_body
envelope = {"attack":0.001,"decay":0.018,"sustain":0.38,"release":0.17}
layers:
    oscillator sine level=1

@Voice/snare_noise
envelope = {"attack":0.001,"decay":0.02,"sustain":0.25,"release":0.15}
layers:
    noise filter=bandpass cutoff=1750

@Kit/warehouse
kick  = {"voice":"kick_body","note":"A1"}
snare = {"voice":"snare_noise","note":"D3"}

@Percussion/break
kit   = "warehouse"
kick  = "x... ..x. x... ...."
snare = ".... x... .... x..."

@Music/beat
tempo = 112
percussion = "pattern:break"
```

A pad maps a `@Voice` name to a note from octaves 0–8. The default note is
`C4`. Pads can share a voice at different pitches. Kit and pattern names
are case-insensitive and can refer to declarations in imported files.

A row is one pad lane. `x` marks a hit, `.` an empty step, and spaces group
steps for readability. Use `|` between bars or put each bar on its own line
under a `pad:` block. Each bar has 16 sixteenth-note steps in 4/4. For 3/4,
set `meter = 3/4` in both the pattern and the score and use 12 steps per bar.
Authored lanes in a pattern have the same number of bars. Omit unused lanes.

Set `percussion = "pattern:break"` on a score or use
`"percussion":"pattern:break"` in one of its `sections`. Use the arrangement's
`repeat` field to repeat a section. A pattern that is shorter than its
section leaves the remaining beats empty. Existing `drums:` tracks with
`kick:4 snare:4` still work and can play alongside a kit pattern.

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

## Two-operator FM

Set `fm = true` to add a sine modulator to the first audible oscillator layer.
That oscillator acts as the carrier. Subsequent layers retain their own
waveforms, filters and envelopes. The modulator changes the carrier’s frequency
at audio rate and has its own ADSR, which shapes the modulation depth over the
note. Modulation ends with the carrier's amplitude release.

```rune
@Voice/fm_bell
volume = 0.24
envelope = {"attack":0.004,"decay":0.28,"sustain":0.42,"release":0.8}
fm = true
modulator = {
    "ratio": 2.73,
    "depth": 2.8,
    "envelope": {"attack":0.002,"decay":0.26,"sustain":0.08,"release":0.35}
}
layers:
    oscillator sine level=1

@Music/chimes
tempo = 100
instruments = {"lead":"voice:fm_bell"}
lead:
    A4:4 E5:4 C5:4 A4:4
```

The optional `modulator` object requires `fm = true`. It accepts a frequency
`ratio` of 0.125–16 relative to the carrier, a dimensionless modulation
index `depth` of 0–8, and an `envelope` in the same units as root ADSR. Peak
frequency deviation is the product of modulator frequency and depth, bounded
by the host sample rate. Defaults are ratio 2, depth 2, and ADSR
0.01/0.24/0.25/0.18. FM is off by default. FM requires at least one oscillator
layer with a positive level. A modulator outside the host's safe frequency
range is skipped for that note.

## Portability and limits

Browser Web Audio and native PCM hosts share the voice model, envelopes,
detuning, filters, delayed sine vibrato and two-operator FM. Native FM updates
each sample and vibrato updates at a bounded control rate. The native mixer
supports 128 simultaneous carrier voices. Browser song effects use Web Audio.

Up to 64 voices, eight layers per voice and eight named envelopes are allowed.
A model needs at least one positive layer level. Unknown references, properties,
waveforms, envelopes, invalid numbers and duplicate voice/layer attribute
declarations fail explicitly. Noise does not accept `ratio` or `detune`.

This is timbre modeling, not physical simulation of a flute or bowed instrument.
FM uses a single carrier and modulator pair.
`vectrune fmt --line-width 100` wraps JSON properties while preserving compact
layer lines; it does not split a primitive instruction.

Evergreen's [voice presets](../../examples/games/sprite2d/evergreen/voices.rune) provide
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

Sources: `src/apps/rune_web/voices.rs`, `src/apps/rune_web/sampled_voices.rs`, `src/apps/ascii_animator/music.rs`,
`runtime/rune-web/src/voice_synth.ts`, `runtime/rune-web/src/sampled_voice.ts`, `runtime/rune-web/src/audio.ts`,
`runtime/rune-web/src/pixel/native_audio.ts`, `src/apps/pixel/native_audio.rs`.
Regressions: `tests/music_voices.rs`, `runtime/rune-web/tests/voice_synth.test.ts`.

## Sampled & physical-modeling voices (`@SampledVoice`)

`@SampledVoice/<name>` defines a sampler instrument for `@Music` and `@AsciiMusic`.
Select it in `instruments` with `"sample:<name>"`. Both browser Web Audio and native
PCM hosts support pitch-shifted playback, optional loop regions (`loop_start` / `loop_end`),
ADSR envelopes, filters, vibrato, and filter LFOs.

A `@SampledVoice` supports three source modes:

1. **Compressed MP3 or WAV file (`source`)**:
   ```rune
   @SampledVoice/lute_sample
   source = "./samples/lute_d4.mp3"
   root = "D4"
   volume = 0.32
   envelope = {"attack":0.005,"decay":0.14,"sustain":0.8,"release":0.25}
   ```
   MP3 files stay compressed in web payloads (decoded via `AudioContext.decodeAudioData`)
   and decode in Rust via Symphonia on native hosts. WAV files support 8/16/24-bit PCM and
   32-bit float.

2. **Multi-sample keyzones (`zones:`)**:
   ```rune
   @SampledVoice/grand_lute
   volume = 0.32
   zones:
       zone source="./samples/lute_c3.mp3" root=C3 low=C2 high=F#3
       zone source="./samples/lute_c4.mp3" root=C4 low=G3 high=C6
   ```

3. **Declarative `@PCM/<name>` synthesis recipes (`pcm`)**:
   Author custom acoustic PCM buffers directly in `.rune` using portable DSP steps
   (`harmonics`, `pluck`, `chiff`, `air`, `formant`, `body`, `filter`, `normalize`) and
   reference them from `@SampledVoice` with `pcm = "<name>"`:
   ```rune
   @PCM/medieval_lute
   root = "D4"
   duration = 1.5
   steps:
       pluck brightness=0.68 damping=0.24 pick=0.22 level=1.0
       body freq=210 q=2.2 mix=0.38
       body freq=460 q=2.5 mix=0.24
       filter lowpass cutoff=4800 q=0.7
       normalize peak=0.85

   @SampledVoice/lute
   pcm = "medieval_lute"
   volume = 0.34
   ```
   See `examples/games/guppie/highland_hunt/music.rune` for complete `@PCM` recipes for
   highland bagpipes, Celtic flute, medieval lute, fiddle, and hunting horn.

4. **Built-in physical-modeling presets (`model`)**:
   Shorthand presets (`plucked_string`, `wind_reed`, `bagpipe`, `bowed_string`, `horn`)
   configurable with `root`, `duration`, `brightness`, `damping`, `breath`, `body`,
   `drone`, `loop_start`, and `loop_end`.

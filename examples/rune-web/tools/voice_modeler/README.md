# Voice Modeler

A Rune-Web synth rack for creating and auditioning modeled `@Voice` instruments.
Run `vectrune examples/rune-web/tools/voice_modeler/voice_modeler.rune` from the repository root,
or generate a standalone page with `-o html`.

Drag the knobs vertically or use the arrow keys while a knob is focused. Use the
piano keys with a pointer or play C4–C5 with **A W S E D F T G Y H U J K**.
Toggle cells in the 16-step roll to sequence a loop. Switch on **Enable FM** or
load the **FM Bell** preset to use the modulator ratio, depth and ADSR knobs.

Open **Rune source** to copy or download an `@Voice` patch. Choose
**Send to Rune Studio** to stage the patch for a track in a Studio tab on
the same site. Either tool can import pasted Rune source or a downloaded
`.rune` voice file. In a browser or native score, reference the patch as
`voice:<name>`.

Open **Effects rack** to try output filter, bitcrush and drive, chorus, delay,
and reverb. Use **Filter LFO** for cutoff sweeps and **Tempo sync** for beat
divisions. The Dubstep presets load synced sweeps at 140 BPM. Enabled effects
appear in an `@AudioEffects` block referenced by the generated `@Music` example. Copy
the generated source or use **Download browser score** to save it. Reopen that
file to restore the rack.

Use **Voice name** and **Save preset** to add the current sound, effects, and
tempo to **My presets** in this browser. Saving the same name updates the preset.

Switch to **Percussion** to tune the starter kit and sequence a 16-step beat.
Name a new pad, choose a template or start from a blank oscillator or noise
source, and use **Advanced pad sound** to edit its layers, envelopes, filters,
vibrato, and FM. **Duplicate pad** copies a sound so you can make variations.
Use **Mute** and **Solo** on the pads or **M** and **S** in the sequencer.
The export includes all pad voices and programmed hits in a `@Kit` mapping,
an `@Percussion` pattern, and a `@Music` score that references the pattern.
Reopen a saved kit from a file or pasted source using **Import kit** under
**Drum kit Rune source**.

Open **AI sound designer** (on the Voice tab) or **AI drum designer** (on the
Percussion tab) to generate synth patches, rack effects, single drum pads,
16-step beats, or full drum kits from text prompts. Models run locally on your
GPU via WebLLM (`@WebLLM`) and download only when you opt in.

Click **Bring your own MIDI** in the top-right header to connect a USB or
virtual MIDI keyboard or drum pad via Web MIDI (`@MidiController`). MIDI keys
play across octaves on the Voice tab (with CC 74 cutoff, CC 71 resonance, CC 1
vibrato, and CC 7 volume) and trigger pads on the Percussion tab.

The rack’s state, views, preset library, and score editing and codecs are
implemented in Rune. The shared Rune-Web audio preview API supplies synthesis,
timed playback, and the live waveform. Run the headless app workflows with
`vectrune test examples/rune-web/tools/voice_modeler --type logic`.

This standalone tool is distributed under the [Vectrune tool license](../../../../tools/LICENSE.txt).
WebLLM is distributed under the Apache-2.0 license; optional downloadable models
retain their respective licenses (Qwen2.5 models are Apache-2.0; Llama 3.2 uses
the Llama 3.2 Community License).

# MidiController

Reusable, opt-in Web MIDI device button and monitor for Rune-Web pages.
Uses the browser's built-in Web MIDI API (`navigator.requestMIDIAccess()`) with
zero external dependencies.

```rune
import "path/to/lib/midi_controller/midi_controller.rune"

@MidiController
channel = all

@Logic/app
modules = {"midi": "MidiController"}
state:
    last_midi_seq = 0
action startApp:
    call midi.init
watch midi:
    if midi.event_seq > last_midi_seq:
        last_midi_seq = midi.event_seq
        call handleMidi

@Page/home
on_mount = startApp
view:
    MidiControlButton midi="{midi}" module="midi"
```

This standalone tool component is distributed under the
[Vectrune tool license](../../../../tools/LICENSE.txt).

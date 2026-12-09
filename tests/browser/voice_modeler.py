"""Exercise the compiled Rune-Web Voice Modeler and recompile a downloaded patch.

Run with Playwright Chromium installed: python3 tests/browser/voice_modeler.py
"""
from pathlib import Path
import json
import re
import subprocess
import tempfile

from playwright.sync_api import expect, sync_playwright

ROOT = Path(__file__).resolve().parents[2]
BINARY = ROOT / 'target/debug/vectrune'
APP = ROOT / 'examples/rune-web/tools/voice_modeler/voice_modeler.rune'


def check_rack(page, output):
    page.add_init_script("""
        window.previewAnalysers = [];
        window.fmConnections = [];
        const createOscillator = AudioContext.prototype.createOscillator;
        AudioContext.prototype.createOscillator = function () {
            const oscillator = createOscillator.call(this);
            window.fmConnections.push(oscillator.frequency);
            return oscillator;
        };
        const connect = GainNode.prototype.connect;
        GainNode.prototype.connect = function (target, ...args) {
            if (window.fmConnections.includes(target)) window.fmConnected = true;
            return connect.call(this, target, ...args);
        };
        const makeAnalyser = AudioContext.prototype.createAnalyser;
        AudioContext.prototype.createAnalyser = function () {
            const node = makeAnalyser.call(this);
            window.previewAnalysers.push(node);
            return node;
        };
    """)
    errors = []
    page.on('pageerror', lambda error: errors.append(str(error)))
    page.goto(output.as_uri())
    expect(page.get_by_role('heading', name='Voice Modeler')).to_be_visible()
    editor = page.locator('#voice-panel [data-voice-patch-editor]')
    level = editor.locator('[data-setting="layer.level"]')
    expect(level).to_have_value('0.66')
    box = level.bounding_box()
    page.mouse.move(box['x'] + box['width'] / 2, box['y'] + box['height'] / 2)
    page.mouse.down()
    page.mouse.move(box['x'] + box['width'] / 2, box['y'] + box['height'] / 2 - 21, steps=5)
    page.mouse.up()
    expect(level).to_have_value('0.81')
    level.press('ArrowRight')
    expect(level).to_have_value('0.82')
    page.evaluate('window.runeWebApp.render()')
    expect(level).to_have_value('0.82')

    page.keyboard.down('KeyA')
    key = page.get_by_role('button', name='Play C4', exact=True)
    expect(key).to_have_class('piano-key is-playing')
    page.wait_for_function("""() => window.previewAnalysers.some(node => {
        const values = new Float32Array(node.fftSize);
        node.getFloatTimeDomainData(values);
        return values.some(value => Math.abs(value) > 0.005);
    })""")
    page.keyboard.up('KeyA')
    expect(key).to_have_class('piano-key')
    page.wait_for_function("""() => window.previewAnalysers.every(node => {
        const values = new Float32Array(node.fftSize);
        node.getFloatTimeDomainData(values);
        return values.every(value => Math.abs(value) < 0.001);
    })""")
    key.hover()
    page.mouse.down()
    expect(key).to_have_class('piano-key is-playing')
    page.mouse.up()
    expect(key).to_have_class('piano-key')

    page.get_by_role('button', name='Clear').click()
    cell = page.get_by_role('button', name='C4, step 1', exact=True)
    expect(cell).to_have_attribute('aria-pressed', 'false')
    cell.click()
    expect(cell).to_have_attribute('aria-pressed', 'true')
    cell.press('ArrowRight')
    expect(page.get_by_role('button', name='C4, step 2', exact=True)).to_be_focused()
    page.get_by_role('button', name='▶ Play').click()
    expect(page.locator('#piano-grid .sequence-playhead')).to_have_css('opacity', '1')
    page.get_by_role('button', name='■ Stop').click()
    expect(page.locator('#piano-grid .sequence-playhead')).to_have_css('opacity', '0')
    page.get_by_role('button', name='Demo').click()
    expect(page.get_by_role('button', name='E4, step 1', exact=True)).to_have_attribute('aria-pressed', 'true')

    page.get_by_label('Preset').select_option('breath_flute')
    page.get_by_role('button', name='Layer 3: Noise').click()
    expect(editor.locator('[data-setting="layer.ratio"]')).to_be_disabled()
    editor.get_by_text('Layer envelope & filter').click()
    expect(editor.locator('[data-setting="layer.envelope"]')).to_be_checked()
    expect(editor.locator('[data-setting="layer.filter.type"]')).to_have_value('bandpass')
    page.get_by_role('button', name='Add layer', exact=True).click()
    expect(page.get_by_role('button', name='Layer 4: Sine')).to_have_attribute('aria-pressed', 'true')
    page.get_by_role('button', name='Remove selected layer').click()
    expect(page.get_by_role('button', name='Layer 3: Noise')).to_have_attribute('aria-pressed', 'true')

    page.get_by_label('Voice name').fill('Rack Flute')
    page.get_by_text('Rune source', exact=True).click()
    export = page.get_by_role('textbox', name='Generated Rune source')
    expect(export).to_have_value(re.compile(r'^@Voice/'))
    fm = page.get_by_role('switch', name='Enable FM')
    ratio = page.get_by_role('slider', name='Mod ratio')
    fm_controls = page.locator('#fm-controls')
    fm_plot = editor.locator('[data-fm-envelope-view]')
    expect(fm).not_to_be_checked()
    expect(fm_controls).to_be_hidden()
    baseline = export.input_value()
    assert baseline.startswith('@Voice/rack_flute\n')
    assert 'noise level=0.045 envelope=layer_3 filter=bandpass' in baseline
    assert 'fm = true' not in baseline
    fm.check()
    expect(fm_controls).to_be_visible()
    expect(ratio).to_be_enabled()
    expect(fm_plot).to_be_visible()
    assert fm_plot.bounding_box()['x'] > ratio.bounding_box()['x']
    envelope_before = fm_plot.locator('polyline').get_attribute('points')
    ratio.press('ArrowRight')
    editor.locator('[data-setting="fm.envelope.attack"]').press('ArrowRight')
    expect(fm_plot.locator('polyline')).not_to_have_attribute('points', envelope_before)
    source = export.input_value()
    modulator = json.loads(next(line.removeprefix('modulator = ') for line in source.splitlines() if line.startswith('modulator = ')))
    assert 'fm = true' in source
    assert modulator['ratio'] == 2.001
    assert modulator['envelope']['attack'] == 0.011
    page.keyboard.press('KeyA')
    page.wait_for_function('window.fmConnected === true')
    fm.uncheck()
    expect(fm_controls).to_be_hidden()
    assert export.input_value() == baseline

    imported = page.get_by_role('textbox', name='Paste Rune source')
    imported.fill(source + '\n@Voice/other\nlayers:\n    oscillator square\n')
    page.get_by_label('Voice to import').select_option(label='rack_flute')
    page.get_by_role('button', name='Import @Voice').click()
    expect(fm).to_be_checked()
    expect(ratio).to_have_value('2.001')
    expect(export).to_have_value(source)
    imported.fill(source.replace('"depth":2', '"depth":99'))
    page.get_by_role('button', name='Import @Voice').click()
    expect(page.locator('[data-import-status]')).to_contain_text('modulator depth')
    expect(export).to_have_value(source)

    with page.expect_download() as received:
        page.get_by_role('button', name='Download @Voice .rune').click()
    download = received.value
    assert download.suggested_filename == 'rack_flute.rune'
    assert Path(download.path()).read_text() == source
    fm.uncheck()
    page.locator('[data-voice-file]').set_input_files(download.path())
    expect(imported).to_have_value(source)
    page.get_by_role('button', name='Import @Voice').click()
    expect(export).to_have_value(source)
    expect(fm).to_be_checked()
    fixture = output.with_name('score.rune')
    fixture.write_text(APP.read_text().split('import "parts"', 1)[0] + """
@App
type = REST
@Frontend
type = rune-web
path = %ROOT%
page = home
@Page/home
logic = home
view:
    button click="audition()" "Play score"
@Logic/home
action audition:
    music.play("theme")
""" + source + """
@Music/theme
instruments = {"lead":"voice:rack_flute"}
lead:
    C4:1
""")
    html = subprocess.check_output([str(BINARY), str(fixture), '-o', 'html'], text=True)
    assert '"voice:rack_flute"' in html
    assert '"fm":{"ratio":2.001,"depth":2.0' in html
    preview = output.with_name('score.html')
    preview.write_text(html)
    page.goto(preview.as_uri())
    page.get_by_role('button', name='Play score').click()
    page.wait_for_function('window.fmConnected === true')
    assert not errors, errors


def check_mobile(page, output):
    page.goto(output.as_uri())
    expect(page.locator('#voice-panel .step-cell')).to_have_count(208)
    assert page.evaluate('document.documentElement.scrollWidth === window.innerWidth')
    assert page.locator('#voice-panel .roll-scroll').evaluate('(el) => el.scrollWidth > el.clientWidth')
    page.get_by_role('switch', name='Enable FM').check()
    fm_preview = page.locator('#voice-panel [data-fm-envelope-view]')
    expect(fm_preview).to_be_visible()
    plot = fm_preview.bounding_box()
    knob = page.get_by_role('slider', name='Mod ratio').bounding_box()
    assert plot['y'] > knob['y'] + knob['height']
    page.get_by_text('Effects rack', exact=True).click()
    assert page.evaluate('document.documentElement.scrollWidth === window.innerWidth')
    assert page.locator('.lfo-display').bounding_box()['y'] > page.locator('.lfo-controls').bounding_box()['y']
    page.get_by_role('tab', name='Percussion').click()
    drum_roll = page.locator('#percussion-panel .roll-scroll')
    expect(drum_roll).to_be_visible()
    assert page.evaluate('document.documentElement.scrollWidth === window.innerWidth')
    assert drum_roll.evaluate('(el) => el.scrollWidth > el.clientWidth')
    page.get_by_text('Advanced pad sound').click()
    assert page.evaluate('document.documentElement.scrollWidth === window.innerWidth')


def check_presets(page, output):
    page.add_init_script("""
        const createAnalyser = AudioContext.prototype.createAnalyser;
        AudioContext.prototype.createAnalyser = function () {
            return window.presetAnalyser = createAnalyser.call(this);
        };
    """)
    page.goto(output.as_uri())
    page.get_by_label('Preset').select_option('aurora_pad')
    page.get_by_text('Rune source', exact=True).click()
    preset = page.get_by_label('Preset')
    export = page.get_by_label('Generated Rune source')
    expect(export).to_have_value(re.compile(r'^@Voice/'))
    key = page.get_by_role('button', name='Play G4', exact=True)
    fm = page.get_by_role('switch', name='Enable FM')
    patches = {}
    for name, has_fm in [
        ('tine_keys', True),
        ('bowed_glass', True),
        ('vowel_choir', False),
        ('acid_pulse', False),
        ('wire_pluck', False),
        ('dust_snare', False),
        ('wobble_sub', False),
        ('razor_growl', True),
        ('halfstep_stab', False),
    ]:
        preset.select_option(name)
        expect(page.get_by_label('Voice name')).to_have_value(name)
        if has_fm:
            expect(fm).to_be_checked()
        else:
            expect(fm).not_to_be_checked()
        source = export.input_value()
        assert source.startswith(f'@Voice/{name}\n')
        patches[name] = source.split('\n@AudioEffects/', 1)[0].rstrip() + '\n'
        if name in ('wobble_sub', 'razor_growl', 'halfstep_stab'):
            assert 'tempo = 140' in source and '"division":' in source

        key.hover()
        page.mouse.down()
        page.wait_for_function("""() => {
            const node = window.presetAnalyser;
            if (!node) return false;
            const signal = new Float32Array(node.fftSize);
            node.getFloatTimeDomainData(signal);
            return signal.some(sample => Math.abs(sample) > 0.002);
        }""")
        page.mouse.up()
        page.wait_for_function("""() => {
            const node = window.presetAnalyser;
            const signal = new Float32Array(node.fftSize);
            node.getFloatTimeDomainData(signal);
            return signal.every(sample => Math.abs(sample) < 0.001);
        }""")

    assert len({patch.split('\n', 1)[1] for patch in patches.values()}) == len(patches)
    fixture = output.with_name('preset-scores.rune')
    fixture.write_text("""
@App
type = REST
@Frontend
type = rune-web
path = %ROOT%
page = home
@Page/home
view:
    p "Preset score test"
""" + '\n'.join(patches.values()) + '\n' + '\n'.join(
        f'@Music/demo_{name}\ninstruments = {json.dumps({"lead": f"voice:{name}"})}\nlead:\n    G4:1\n'
        for name in patches
    ))
    html = subprocess.check_output([str(BINARY), str(fixture), '-o', 'html'], text=True)
    for name in patches:
        assert f'"voice:{name}"' in html


def check_effects(page, output):
    page.add_init_script("""
        window.fxNodes = {};
        Object.defineProperty(navigator, 'clipboard', {
            value: { async writeText(text) { window.copiedRune = text; } },
        });
        const createBiquad = AudioContext.prototype.createBiquadFilter;
        const detunes = new Set();
        AudioContext.prototype.createBiquadFilter = function () {
            const filter = createBiquad.call(this);
            detunes.add(filter.detune);
            return filter;
        };
        const connect = GainNode.prototype.connect;
        GainNode.prototype.connect = function (target, ...args) {
            if (detunes.has(target)) window.filterLfoConnected = true;
            return connect.call(this, target, ...args);
        };
        for (const method of ['createDelay', 'createConvolver', 'createWaveShaper']) {
            const create = AudioContext.prototype[method];
            AudioContext.prototype[method] = function (...args) {
                window.fxNodes[method] = (window.fxNodes[method] || 0) + 1;
                return create.call(this, ...args);
            };
        }
    """)
    errors = []
    page.on('pageerror', lambda error: errors.append(str(error)))
    page.goto(output.as_uri())
    page.get_by_label('Preset').select_option('aurora_pad')
    page.get_by_text('Rune source', exact=True).click()
    generated = page.get_by_label('Generated Rune source')
    expect(generated).to_have_value(re.compile(r'^@Voice/'))
    plain = generated.input_value()
    assert 'effects =' not in plain
    page.get_by_text('Effects rack', exact=True).click()
    switches = [page.get_by_role('switch', name=f'Enable {label}', exact=True) for label in (
        'Output filter', 'Bitcrush & Drive', 'Chorus', 'Delay', 'Reverb',
    )]
    delay = page.locator('[data-setting="effects.delay.time"]')
    lfo = page.get_by_role('switch', name='Filter LFO')
    lfo_rate = page.get_by_role('slider', name='LFO rate')
    expect(lfo).to_be_disabled()
    expect(delay).to_be_disabled()
    for toggle in switches:
        expect(toggle).not_to_be_checked()
        toggle.check()
    expect(delay).to_be_enabled()
    delay.press('ArrowRight')
    page.locator('[data-setting="effects.filter.type"]').select_option('notch')
    expect(lfo_rate).to_be_disabled()
    lfo.check()
    page.get_by_label('LFO waveform').select_option('triangle')
    lfo_rate.press('ArrowRight')
    delay.focus()
    page.keyboard.press('KeyA')
    page.wait_for_function('window.fxNodes.createDelay >= 2 && window.fxNodes.createConvolver && window.fxNodes.createWaveShaper')
    page.wait_for_function('window.filterLfoConnected === true')

    displayed = generated.input_value()
    assert '@Music/aurora_pad_preview\n' in displayed
    assert '\n@AudioEffects/aurora_pad_fx\n' in displayed
    assert '\neffects = "aurora_pad_fx"\n' in displayed
    page.get_by_role('button', name='Copy Rune source').click()
    assert page.evaluate('window.copiedRune') == displayed
    with page.expect_download() as dry_download:
        page.get_by_role('button', name='Download @Voice .rune').click()
    assert Path(dry_download.value.path()).read_text() == plain
    with page.expect_download() as received:
        page.get_by_role('button', name='Download browser score').click()
    download = received.value
    assert download.suggested_filename == 'aurora_pad-score.rune'
    combined = Path(download.path()).read_text()
    assert combined == displayed
    rack = combined.split('@AudioEffects/aurora_pad_fx\n', 1)[1].split('\n@Music/', 1)[0]
    effects = {name: json.loads(value) for name, value in re.findall(r'^(\w+) = ({[\s\S]*?^})$', rack, re.M)}
    assert set(effects) == {'filter', 'crush', 'chorus', 'delay', 'reverb'}
    assert effects['delay']['time'] == 0.26
    assert effects['filter']['type'] == 'notch'
    assert effects['filter']['lfo'] == {'rate': 1.05, 'depth': 1, 'wave': 'triangle'}
    for toggle in switches:
        toggle.uncheck()
    expect(generated).to_have_value(plain)
    page.get_by_label('Paste Rune source').fill(combined)
    page.get_by_role('button', name='Import @Voice').click()
    expect(switches[3]).to_be_checked()
    expect(delay).to_have_value('0.26')
    expect(lfo).to_be_checked()
    expect(lfo_rate).to_have_value('1.05')
    expect(generated).to_have_value(combined)
    inline = plain + '\n@Music/legacy\ninstruments = {"lead":"voice:aurora_pad"}\n' + f'effects = {json.dumps(effects)}\n'
    page.get_by_label('Paste Rune source').fill(inline)
    page.get_by_role('button', name='Import @Voice').click()
    expect(generated).to_have_value(combined)

    fixture = output.with_name('rack-score.rune')
    fixture.write_text("""
@App
type = REST
@Frontend
type = rune-web
path = %ROOT%
page = home
@Page/home
logic = score
view:
    button click="audition()" "Play score"
@Logic/score
action audition:
    music.play("aurora_pad_preview")
""" + combined)
    html = subprocess.check_output([str(BINARY), str(fixture), '-o', 'html'], text=True)
    preview = output.with_name('rack-score.html')
    preview.write_text(html)
    page.goto(preview.as_uri())
    page.get_by_role('button', name='Play score').click()
    page.wait_for_function('window.fxNodes.createDelay >= 2 && window.fxNodes.createConvolver && window.fxNodes.createWaveShaper')
    page.wait_for_function('window.filterLfoConnected === true')
    assert not errors, errors


def check_percussion(page, output):
    page.add_init_script("""
        window.drumStarts = 0;
        const start = AudioScheduledSourceNode.prototype.start;
        AudioScheduledSourceNode.prototype.start = function (...args) {
            window.drumStarts++;
            return start.call(this, ...args);
        };
    """)
    errors = []
    page.on('pageerror', lambda error: errors.append(str(error)))
    page.goto(output.as_uri())
    voice = page.get_by_role('tab', name='Voice', exact=True)
    percussion = page.get_by_role('tab', name='Percussion', exact=True)
    expect(voice).to_have_attribute('aria-selected', 'true')
    page.get_by_label('Voice name').fill('Saved Voice')
    voice.press('ArrowRight')
    expect(percussion).to_have_attribute('aria-selected', 'true')
    expect(percussion).to_be_focused()
    expect(page.get_by_role('heading', name='Drum kit')).to_be_visible()
    expect(page.get_by_role('heading', name='Piano roll')).to_be_hidden()
    expect(page.locator('.drum-step')).to_have_count(80)
    page.keyboard.press('Digit3')
    expect(page.locator('[data-drum-label]')).to_have_text('Hi-hat')
    page.wait_for_function('window.drumStarts > 0')
    page.get_by_role('button', name='Play Kick', exact=True).click()
    expect(page.locator('[data-drum-label]')).to_have_text('Kick')
    pitch = page.get_by_role('slider', name='Pitch', exact=True)
    pitch.press('ArrowRight')
    expect(pitch).to_have_attribute('aria-valuetext', 'A#1')

    page.get_by_label('Pad type').select_option('open_hat')
    page.get_by_role('button', name='Add pad').click()
    expect(page.locator('[data-drum-label]')).to_have_text('Open Hat')
    expect(page.locator('[data-rack-range]')).to_have_text('6 PADS / 16 STEPS')
    expect(page.locator('.drum-step')).to_have_count(96)
    page.get_by_label('Pad type').select_option('kick')
    page.get_by_role('button', name='Add pad').click()
    expect(page.locator('[data-drum-label]')).to_have_text('Kick 2')
    expect(page.locator('.drum-step')).to_have_count(112)
    page.get_by_role('button', name='Remove pad').click()
    expect(page.locator('.drum-step')).to_have_count(96)

    page.get_by_label('Pad type').select_option('oscillator')
    page.get_by_label('New pad name').fill('Sub Kick')
    page.get_by_role('button', name='Add pad').click()
    pad_name = page.get_by_label('Pad name', exact=True)
    expect(pad_name).to_have_value('Sub Kick')
    page.get_by_text('Advanced pad sound').click()
    advanced = page.locator('[data-drum-advanced]')
    shape = advanced.get_by_label('Source')
    expect(shape).to_have_value('sine')
    shape.select_option('triangle')
    expect(page.locator('[data-drum-quick] [data-setting="tone"]')).to_be_visible()
    page.get_by_role('button', name='Duplicate pad').click()
    expect(pad_name).to_have_value('Sub Kick 2')
    expect(shape).to_have_value('triangle')
    pad_name.fill('Metal Kick')
    pad_name.press('Enter')
    shape.select_option('square')
    page.get_by_text('Drum kit Rune source', exact=True).click()
    generated = page.get_by_label('Generated drum kit Rune source')
    expect(generated).to_have_value(re.compile(r'^@Voice/'))
    variations = generated.input_value()
    assert re.search(r'@Voice/machine_kit/sub_kick\n[^@]+oscillator triangle', variations)
    assert re.search(r'@Voice/machine_kit/metal_kick\n[^@]+oscillator square', variations)
    page.get_by_role('button', name='Remove pad').click()
    page.get_by_role('button', name='Remove pad').click()
    page.get_by_role('button', name='Play Open Hat', exact=True).click()
    shape.select_option('triangle')
    advanced.get_by_role('button', name='Add layer').click()
    advanced.get_by_role('switch', name='Enable FM').check()

    page.get_by_role('button', name='Clear beat').click()
    expect(page.locator('.drum-step[aria-pressed="true"]')).to_have_count(0)
    page.get_by_role('button', name='Kick, step 1', exact=True).click()
    page.get_by_role('button', name='Hi-hat, step 3', exact=True).click()
    page.get_by_role('button', name='Open Hat, step 7', exact=True).click()
    page.get_by_role('button', name='Play beat').click()
    expect(page.locator('#drum-grid .sequence-playhead')).to_have_css('opacity', '1')
    voice.click()
    expect(page.get_by_label('Voice name')).to_have_value('Saved Voice')
    percussion.click()
    expect(page.get_by_role('button', name='Play beat')).to_have_attribute('aria-pressed', 'false')
    expect(page.locator('.drum-step[aria-pressed="true"]')).to_have_count(3)
    page.get_by_label('Kit name').fill('Tin Kit')
    page.get_by_label('Drum tempo in BPM').fill('137')
    page.get_by_role('button', name='Play Open Hat', exact=True).click()
    pad_name.fill('METAL Hat + Splash')
    pad_name.press('Enter')
    before_monitoring = generated.input_value()
    rack = page.get_by_role('group', name='Drum pads')
    sequencer = page.get_by_role('group', name='Drum step sequencer')
    mute = rack.get_by_role('button', name='Mute Kick', exact=True)
    solo = sequencer.get_by_role('button', name='Solo Kick', exact=True)
    short_mute = sequencer.get_by_role('button', name='Mute Kick', exact=True)
    rack_solo = rack.get_by_role('button', name='Solo Kick', exact=True)
    expect(short_mute).to_have_text('M')
    expect(solo).to_have_text('S')
    assert short_mute.bounding_box()['width'] == 18
    expect(short_mute).to_have_css('background-color', 'rgb(67, 45, 49)')
    expect(solo).to_have_css('background-color', 'rgb(39, 61, 53)')
    mute.click()
    solo.click()
    expect(short_mute).to_have_attribute('aria-pressed', 'true')
    expect(rack_solo).to_have_attribute('aria-pressed', 'true')
    expect(short_mute).to_have_css('background-color', 'rgb(255, 119, 134)')
    expect(solo).to_have_css('background-color', 'rgb(115, 232, 178)')
    starts = page.evaluate('window.drumStarts')
    page.get_by_role('button', name='Play Kick', exact=True).click()
    page.keyboard.press('Digit3')
    assert page.evaluate('window.drumStarts') == starts
    page.get_by_role('button', name='Play beat').click()
    expect(page.locator('#drum-grid .sequence-playhead')).to_have_css('opacity', '1')
    assert page.evaluate('window.drumStarts') == starts
    short_mute.click()
    expect(mute).to_have_attribute('aria-pressed', 'false')
    page.wait_for_function('(starts) => window.drumStarts > starts', arg=starts)
    page.get_by_role('button', name='Stop beat').click()
    rack_solo.click()
    expect(solo).to_have_attribute('aria-pressed', 'false')
    expect(generated).to_have_value(before_monitoring)
    with page.expect_download() as received:
        page.get_by_role('button', name='Download kit .rune').click()
    download = received.value
    assert download.suggested_filename == 'tin_kit.rune'
    source = Path(download.path()).read_text()
    assert source.count('@Voice/tin_kit/') == 6
    assert '@Music/tin_kit\n' in source
    assert '@AsciiMusic/' not in source
    assert '@Kit/tin_kit\n' in source and '@Percussion/tin_kit\n' in source
    assert 'percussion = "pattern:tin_kit"' in source
    assert 'kick = {"voice":"tin_kit/kick","note":"A#1"}' in source
    assert 'kick = "x... .... .... ...."' in source
    assert 'hat = "..x. .... .... ...."' in source
    assert 'metal_hat_splash = ".... ..x. .... ...."' in source
    assert re.search(r'@Voice/tin_kit/metal_hat_splash\n[^@]+fm = true', source)
    assert 'R:16' not in source

    page.reload()
    percussion.click()
    page.get_by_text('Drum kit Rune source', exact=True).click()
    page.get_by_label('Choose drum kit Rune file').set_input_files(download.path())
    pasted = page.get_by_label('Paste drum kit Rune source')
    expect(pasted).to_have_value(source)
    page.get_by_role('button', name='Import kit').click()
    expect(page.locator('[data-kit-import-status]')).to_have_text('Imported @Kit/tin_kit with 6 pads')
    expect(generated).to_have_value(source)
    expect(page.get_by_label('Drum tempo in BPM')).to_have_value('137')
    hat_step = sequencer.get_by_role('button', name='METAL Hat + Splash, step 7', exact=True)
    expect(hat_step).to_have_attribute('aria-pressed', 'true')
    sequencer.get_by_role('button', name='Play METAL Hat + Splash', exact=True).click()
    expect(pad_name).to_have_value('METAL Hat + Splash')
    page.get_by_text('Advanced pad sound').click()
    expect(shape).to_have_value('triangle')
    expect(advanced.get_by_role('switch', name='Enable FM')).to_be_checked()
    hat_step.click()
    edited = generated.input_value()
    assert 'metal_hat_splash = ".... ..x. .... ...."' not in edited

    pasted.fill(source.replace('x... .... .... ....', 'x...'))
    page.get_by_role('button', name='Import kit').click()
    expect(page.locator('[data-kit-import-status]')).to_contain_text('needs one bar of 16 steps')
    expect(generated).to_have_value(edited)

    pasted.fill(source + '\n@Percussion/alternate\nkit = tin_kit\nkick:\n    .... .... .... ...x\n')
    page.get_by_label('Kit and pattern to import').select_option(label='tin_kit / alternate')
    page.get_by_role('button', name='Import kit').click()
    expect(sequencer.get_by_role('button', name='Kick, step 16', exact=True)).to_have_attribute('aria-pressed', 'true')
    assert '@Percussion/alternate\n' in generated.input_value()

    older_source = re.sub(r'^# Voice Modeler pad names .+\n', '', source, flags=re.MULTILINE)
    pasted.fill(older_source)
    page.get_by_role('button', name='Import kit').click()
    expect(sequencer.get_by_role('button', name='metal_hat_splash, step 7', exact=True)).to_have_attribute('aria-pressed', 'true')

    web = output.with_name('percussion-web.rune')
    web.write_text("""
@App
type = REST
@Frontend
type = rune-web
path = %ROOT%
page = home
@Page/home
logic = score
view:
    button click="audition()" "Play drum score"
    button click="auditionArrangement()" "Play drum arrangement"
@Logic/score
action audition:
    music.play("tin_kit")
action auditionArrangement:
    music.play("tin_arranged")
""" + source + """
@Music/tin_arranged
tempo = 112
sections = {"beat":{"bars":1,"percussion":"pattern:tin_kit"}}
arrangement = [{"section":"beat","repeat":2}]
""")
    html = subprocess.check_output([str(BINARY), str(web), '-o', 'html'], text=True)
    preview = output.with_name('percussion-web.html')
    preview.write_text(html)
    page.goto(preview.as_uri())
    page.get_by_role('button', name='Play drum score').click()
    page.wait_for_function('window.drumStarts > 0')
    previous_starts = page.evaluate('window.drumStarts')
    page.get_by_role('button', name='Play drum arrangement').click()
    page.wait_for_function('(previous) => window.drumStarts > previous', arg=previous_starts)

    assert not errors, errors


def check_tempo_sync(page, output):
    page.add_init_script("""
        window.oscillatorRates = [];
        const create = AudioContext.prototype.createOscillator;
        AudioContext.prototype.createOscillator = function () {
            const oscillator = create.call(this);
            const param = oscillator.frequency;
            const set = param.setValueAtTime.bind(param);
            param.setValueAtTime = (rate, at) => {
                window.oscillatorRates.push(rate);
                return set(rate, at);
            };
            return oscillator;
        };
    """)
    errors = []
    page.on('pageerror', lambda error: errors.append(str(error)))
    page.goto(output.as_uri())
    page.get_by_label('Preset').select_option('wobble_sub')
    page.get_by_text('Effects rack', exact=True).click()
    sync = page.get_by_role('switch', name='Tempo sync')
    division = page.get_by_label('Beat division')
    tempo = page.get_by_label('Tempo in BPM', exact=True)
    readout = page.locator('[data-lfo-readout]')
    plot = page.locator('[data-lfo-view]')
    expect(sync).to_be_checked()
    expect(division).to_have_value('1/8')
    expect(tempo).to_have_value('140')
    expect(readout).to_contain_text('4.67 Hz')
    expect(page.get_by_role('slider', name='LFO rate')).to_be_hidden()
    division.select_option('1/8T')
    tempo.fill('120')
    tempo.press('Tab')
    expect(readout).to_contain_text('1/8T · 120 BPM · 6 Hz')
    expect(plot).to_be_visible()
    static = plot.inner_html()
    page.get_by_role('button', name='Play C4', exact=True).focus()
    page.keyboard.press('KeyA')
    page.wait_for_function('window.oscillatorRates.includes(6)')
    page.wait_for_function(
        '(before) => document.querySelector("[data-lfo-view]").innerHTML !== before',
        arg=static,
    )

    page.get_by_text('Rune source', exact=True).click()
    generated = page.get_by_label('Generated Rune source')
    expect(generated).to_have_value(re.compile(r'^@Voice/'))
    source = generated.input_value()
    assert 'tempo = 120' in source and '"division": "1/8T"' in source
    assert '"rate":' not in source
    sync.uncheck()
    expect(page.get_by_role('slider', name='LFO rate')).to_be_visible()
    assert '"rate":' in generated.input_value()
    tempo.fill('90')
    page.get_by_label('Paste Rune source').fill(source)
    page.get_by_role('button', name='Import @Voice').click()
    expect(tempo).to_have_value('120')
    expect(sync).to_be_checked()
    expect(division).to_have_value('1/8T')
    expect(generated).to_have_value(source)

    fixture = output.with_name('tempo-sync.rune')
    fixture.write_text("""
@App
type = REST
@Frontend
type = rune-web
page = home
@Page/home
view:
    p "Tempo sync"
""" + source)
    html = subprocess.check_output([str(BINARY), str(fixture), '-o', 'html'], text=True)
    assert '"division":"1/8T"' in html

    scope = page.get_by_label('Apply filter to')
    scope.select_option('voice')
    expect(generated).to_have_value(re.compile(r'^@Voice/'))
    patch = generated.input_value().split('\n@', 1)[0]
    assert 'effects = {"filter":' in patch and '"division":"1/8T"' in patch
    assert '"division"' not in generated.input_value()[len(patch):]
    page.evaluate('window.oscillatorRates = []')
    page.get_by_role('button', name='Play C4', exact=True).focus()
    page.keyboard.press('KeyA')
    page.wait_for_function('window.oscillatorRates.includes(6)')

    scope.select_option('score')
    page.get_by_label('Paste Rune source').fill(patch)
    page.get_by_role('button', name='Import @Voice').click()
    expect(scope).to_have_value('voice')
    expect(division).to_have_value('1/8T')
    assert 'effects = {"filter":' in generated.input_value()
    assert not errors, errors


def check_clock_during_drag(page, output):
    page.add_init_script("""
        window.previewStarts = [];
        const start = OscillatorNode.prototype.start;
        OscillatorNode.prototype.start = function (when) {
            window.previewStarts.push([when, this.context.currentTime]);
            return start.call(this, when);
        };
    """)
    page.goto(output.as_uri())
    page.get_by_role('button', name='Clear', exact=True).click()
    tempo = page.get_by_label('Tempo in BPM', exact=True)
    tempo.fill('240')
    tempo.press('Tab')
    page.evaluate("""() => {
        for (let step = 0; step < 16; step++) {
            document.getElementById('piano-step-0-' + step).click();
        }
    }""")
    page.get_by_role('button', name='▶ Play').click()
    head = page.locator('#piano-grid .sequence-playhead')
    expect(head).to_have_css('opacity', '1')
    level = page.locator('#voice-panel [data-setting="layer.level"]')
    box = level.bounding_box()
    x, y = box['x'] + box['width'] / 2, box['y'] + box['height'] / 2
    page.mouse.move(x, y)
    page.mouse.down()
    page.mouse.move(x, y - 14, steps=8)
    page.mouse.up()
    expect(level).to_have_value('0.76')
    page.wait_for_function('new Set(window.previewStarts.map(([time]) => time)).size >= 16')
    starts = page.evaluate('window.previewStarts')
    times = sorted({round(when, 5) for when, _ in starts})
    assert all(abs(b - a - .0625) < .0001 for a, b in zip(times[:16], times[1:16])), times
    assert all(when >= queued_at for when, queued_at in starts)
    alignment = head.evaluate("""head => {
        const step = getComputedStyle(document.documentElement).getPropertyValue('--audio-preview-step').trim();
        return head.getBoundingClientRect().left - document.getElementById('piano-step-0-' + step).getBoundingClientRect().left;
    }""")
    assert abs(alignment) < 1, alignment
    page.get_by_role('button', name='■ Stop').click()
    expect(head).to_have_css('opacity', '0')


def check_saved_presets(page, output):
    page.goto(output.as_uri())
    preset = page.get_by_label('Preset', exact=True)
    voice_name = page.get_by_label('Voice name', exact=True)
    tempo = page.get_by_label('Tempo in BPM', exact=True)
    preset.select_option('wobble_sub')
    page.get_by_role('switch', name='Enable FM').check()
    voice_name.fill('Midnight Pulse')
    tempo.fill('133')
    page.get_by_role('button', name='Save preset').click()
    expect(page.locator('[data-rack-status]')).to_have_text('Saved preset “Midnight Pulse”')
    page.get_by_text('Rune source', exact=True).click()
    generated = page.get_by_label('Generated Rune source')
    expect(generated).to_have_value(re.compile(r'^@Voice/'))
    source = generated.input_value()
    assert 'tempo = 133' in source and '@AudioEffects/' in source and 'fm = true' in source

    page.reload()
    preset.select_option(label='Midnight Pulse')
    expect(voice_name).to_have_value('Midnight Pulse')
    expect(tempo).to_have_value('133')
    expect(page.get_by_role('switch', name='Enable FM')).to_be_checked()
    page.get_by_text('Rune source', exact=True).click()
    expect(generated).to_have_value(source)


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(prefix='voice-modeler-') as directory, sync_playwright() as playwright:
        output = Path(directory, 'index.html')
        output.write_bytes(subprocess.check_output([str(BINARY), str(APP), '-o', 'html']))
        browser = playwright.chromium.launch()
        check_rack(browser.new_page(viewport={'width': 1140, 'height': 760}), output)
        check_clock_during_drag(browser.new_page(viewport={'width': 1140, 'height': 760}), output)
        check_presets(browser.new_page(viewport={'width': 1140, 'height': 760}), output)
        check_saved_presets(browser.new_page(viewport={'width': 1140, 'height': 760}), output)
        check_effects(browser.new_page(viewport={'width': 1140, 'height': 760}), output)
        check_tempo_sync(browser.new_page(viewport={'width': 1140, 'height': 760}), output)
        check_percussion(browser.new_page(viewport={'width': 1140, 'height': 760}), output)
        check_mobile(browser.new_page(viewport={'width': 390, 'height': 800}, has_touch=True), output)
        browser.close()
    print('Voice Modeler browser checks passed')

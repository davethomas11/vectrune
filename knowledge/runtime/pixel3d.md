# Pixel 3D environments and Rune Crypt

`@App type = pixel-3d` uses shared Rune game logic with a browser raycaster or
the optional native desktop rasterizer. Vect Breach remains a separate example.

For the fixed-eye desktop rasterizer, camera-angle quantization, odd-sized
sprite and wall projection, and default gameplay HUD colors follow the shared
renderer. [`tests/pixel3d_parity.rs`](../../tests/pixel3d_parity.rs) compares
complete RGBA frames from both paths for a small Vect Breach gameplay fixture
at several angles. This is not a guarantee of parity for every scene: voxel
worlds, pitched cameras and other unsupported cases continue to use the shared
JavaScript renderer on desktop.

Experimental native terrain, sky, pitched model, and standard point-light
primitives are compared with the shared renderer in the same parity suite.
The experimental dense terrain renderer builds per-frame chunk occupancy and
skips empty chunks in sparse worlds; dense worlds use the original fine
traversal. It also conservatively projects occupied chunk bounds to skip
screen tiles that cannot contain terrain, falling back when bounds cross the
camera's near plane. The fine traversal still resolves voxel hits and boundary
ties.
The experimental enhanced-lighting tests also compare tiled glass and haze,
including Glowtide's four panes, and model emission capture with bloom
compositing in synthetic voxel scenes. The latter covers all four model shapes,
overlap, dissolve and occlusion. Experimental contact shadows match selected
voxel-floor and glass-support scenes with point lights, as well as an aquarium
state whose casters have no supporting surface. A combined lighting entry point
orders the passes and leaves the input frame unchanged on errors. A parity
fixture composes the actual aquarium's voxel terrain, sky, visible models,
point lights, glass and bloom at four viewpoints and two simulation states,
comparing world color and depth exactly with the shared renderer. The native
enhanced voxel-model primitive also covers distant skyline model haze when no
side backdrop is used. An experimental compositor can place the existing shared
JavaScript HUD overlay over a native frame; tests cover aquarium buttons, menu,
profile and keyboard layouts, and initial aquarium frames with the menu open
and closed. It does not implement native HUD drawing, input routing or a host
bridge, and does not establish full game parity. Callers must supply shadow
casters and glass panes. The experimental `voxel_scene` API composes the
supported enhanced world frame from dense terrain and explicitly supplied model
instances; it is not connected to the desktop or TV runtime. The caller must
detect unsupported scene features before using this narrow contract.
They are not yet a complete scene renderer and do not replace the desktop
voxel fallback or provide Apple TV support. Enhanced lighting, HUD and
interaction parity remain open; see the
[Apple TV discovery](../../documents/feature/apple_tv/discovery.md).

### `@TV` profile

A scene may opt in to Apple TV remote behavior with `tv = name` and a matching
`@TV/name` section (see `examples/games/pixel-3d/idle_aquarium/idle_aquarium.rune`).
Fields: `initial_focus` (a HUD action), `wrap`, `hide_after` (optional idle
timeout in seconds, 1–60), `master_volume` (optional TV output multiplier, 0–4,
default 1), `volume_control` (optional remote HUD control, default false), `summary` (up to three
`{path, label}` state readouts) and `modes` (up to two). An `action` mode sends
`-1`/`+1` to its action on left/right and may outline `bounds`; a `cycle` mode
steps through objects with `x`, `y`, `z` from state arrays named in `groups`
and calls its action with the chosen index. Actions and state paths are
validated at compile time. The native TV runtime reads this profile, music
effects and assets from the compiled game, so no game-specific code is needed.
Optional `resolution = [720,405]` renders a 16:9 Apple TV framebuffer; the
default is `[640,400]` (16:10). These are the two supported TV sizes. The
setting does not change browser or desktop resolution; the larger framebuffer
may reduce performance.
When `hide_after` is set, the TV HUD starts hidden; the first remote press
reveals it without activating a control, subsequent presses operate it, and
it hides again after the specified idle time. Browser and desktop HUDs are
unaffected.
TV master volume applies to the complete native mix after effects and is bounded
to the audio output range; higher settings can clip loud material. For example:

```rune
@TV/yule
resolution = [720,405]
master_volume = 3
volume_control = true
```

Select **Volume** on the remote HUD, then use left/right to adjust in increments
of 0.25 (25%); Back returns to the HUD. The adjustment lasts for the running
session and does not change the separate mute setting. `audio_gain` remains
an alias for the initial multiplier; do not specify both names. Browser and
desktop audio are unaffected.

Pixel-3D `tick(input, audio)` can optionally receive a second argument with
`audio.track` (the active music name, or `null`) and `audio.playing` (whether
playback has started). These fields reflect the shared audio clock; a browser's
pending autoplay remains stopped until a user gesture. A non-looping song sets
them to `null` and `false` after its final beat. For example, an idler can
remember when a track started and advance its playlist only after playback finishes.

The opt-in `@Scene world` in v0.3.6 adds solid voxel terrain, elevation, mining,
seeded biome generation and cave geometry. See [Voxel worlds and Rune Miners](voxel-worlds.md)
for APIs, authoring, gameplay and the current shared-JavaScript desktop renderer.
The grid-map semantics below remain unchanged.

## Yule Log prototype

An early standalone [Yule Log prototype](../../examples/games/pixel-3d/yule_log/yule_log.rune)
uses the same Pixel 3D scene, synth music and browser fullscreen
building blocks. It cycles from a decorated room with flickering model flames
and sparks, to a snowy snowman scene with moving children and dogs, to a North
Pole workshop where elves wrap gifts, to a moonlit snowball fight, then back
to the room. Select **Santa Holiday** in the browser controls or Apple TV HUD
to visit a separate sunny Bahamas beach party. Santa dances in his
underwear with a banana while monkeys hop beside palm trees and a beach ball.
An original looping, faster synth beach-party track plays in this scene; leaving
it returns to the selected Christmas track. The workshop has
a beveled roof and flickering candles; Santa periodically walks past the elves,
pauses for a belly-bobbing laugh with an animated speech bubble and synthesized
chuckle, and Rudolph visits the hay, scattering flecks as he eats, with a
glowing red nose that lights his surroundings.
Their visits advance while the workshop is shown. At the creek, two snowmen
face each other in different hats and scarves, take turns winding up and
throwing arcing snowballs across the water, and duck as the snowballs land
beside a snowy bridge. Impacts scatter snow, and an owl occasionally flies to a
branch. Ice floes drift down the creek beneath the arched bridge, occasionally
carrying Buddy the elf. Cool moonlight illuminates the scene. The fight,
snowfall, owl visit, and ice drift advance while it is shown. Creek snow updates
in five batches at the same fall speed; the other scenes' animation poses
catch up to the shared clock when leaving the creek.
Scene choice is saved along with the selected track.
Scenes rotate every five minutes by default. The auto-scenes control in the
browser and Apple TV HUD turns rotation on or off; its setting is saved. Santa
Holiday is excluded from rotation and stays on until a manual scene change.
Manual scene changes and toggling rotation restart the five-minute interval.
The room includes snowy windows, a wreath and a toy train circling a taller
tree with a clear path around its base and present. A sky-tinted upper wall
and wooden molding with a softly changing green highlight ease the transition
to the northern lights. Two gently varying,
small-radius lights illuminate its branches; the hearth remains the stronger
light, flickering irregularly across the floor and nearby furniture. A small
dachshund naps on the chair and occasionally lifts its head. A cat bats a
rolling ball of yarn, then makes quick, visibly posed jumps via the table and
mantel to watch the window. About every four minutes, the dog chases the cat
outside the train's orbit; the cat escapes to the mantel and knocks down a
stocking. The dog wags its tail and returns to the chair, and a tiny fairy
appears to restore the stocking with magic before dissolving into drifting
sparkles. The dog jumps down from and back up onto the chair; the pets face
their direction of travel on a route inside the back wall and around the train.
The cat's leaps are brief, arcing jumps. Softly varied tree lights reach
the upper branches, alongside the brighter intermittent twinkles.
Switching scenes briefly brings out a moon and stronger snowfall, or livelier
sparks on returning to the fire. The snowman scene looks back toward a cabin
with glowing windows, with layered drifting snow, a child and dog, and two
sledders on a distant hill. A scarf stirs, chimney smoke occasionally puffs
larger, and the snowman glances toward the camera just before the workshop
appears. Santa and his sleigh occasionally fly past outside; indoors the sleigh
crosses behind both window frames and the intervening wall. Glowing, gently
moving sky clouds suggest northern lights without extra scene geometry.
Snowflakes update in three batches outdoors and pause while either indoor scene
is shown, reducing idle simulation work without changing their fall speeds.
The in-scene HUD shows the scene and track, with controls for changing either
and muting; the same controls are navigable with the Apple TV remote. The
five synth tracks include an original winter theme and instrumental
arrangements of Jingle Bells, Silent Night, Deck the Halls and O Christmas
Tree. Each track plays through its arrangement before the next starts; the
playlist wraps around. Browser audio starts after a user gesture. The Apple TV
mix uses `master_volume = 3` to make the quiet arrangements easier to hear and
offers the remote volume control. On Apple TV,
the HUD is hidden until a remote press and hides after six seconds of inactivity.
These effects use existing model instances and game logic, not a new fire or
weather API.
It is not yet a published showcase or a finished TV experience.

## Glowtide Aquarium

The [Glowtide Aquarium showcase](../../teaching_website/parts/pages/glowtide-aquarium.rune)
offers a playable embedded game, a standalone view, and its Rune source. Both
views use the same site URL and browser storage, so saves are shared across
views and site languages. The game interface is currently English; its
standalone shell includes a collapsible guide to controls, care and saves.

The aquarium shares fish/critter care through
[`@Module/AquariumCare` and composed `@Type/AquariumLife`](../../examples/games/pixel-3d/idle_aquarium/care.rune).
These [language features](../language/logic-modules.md) use the shared Rune-Web
runtime, not a Pixel-3D-only extension. Old saves migrate without losing names,
ages or hunger; nested care records retain stable IDs across rebuilds and reloads.
Legacy care fields remain compatible mirrors. No care timing or lighting changes
are introduced by this refactor.

Source builds batch idle saves every 150 simulation ticks (five running seconds)
and use `save_revision` as an explicit dirty marker. Purchases, renames, net
retrieval and reset still save immediately; pause, hidden/blurred pages, page
disposal and normal native shutdown flush pending progression. An abrupt process
kill can lose the last five running seconds. The save key/format is unchanged.

Fish/critter movement, eating and lighting still run at 30 Hz; life/income run
once per second. HUD/care counts refresh at the existing half-second checkpoints
only when their inputs change, and user actions refresh immediately. The combined
render/picking resident list is rebuilt only after membership or cosmetic changes; its records
continue moving in place. Corpse searches are skipped when there are no dead fish.
These changes do not slow feeding, scurrying, care timers or moving connectors.

`python3 tests/browser/idle_aquarium_performance.py` measures starter and
30-fish/12-critter/12-floral feeding tanks on the CPU renderer, asserts one save
serialization per 150 ticks and verifies resident-list reuse. Optional
`--baseline /path/to/older-generated.html` compares exact Standard/Enhanced
framebuffer and depth hashes. Timing results are machine/load-dependent; this
CPU stage does not promise a frame-rate gain. The subsequent opt-in GPU lighting
stage is described under browser presentation below; adaptive quality remains pending.

[Glowtide Aquarium](../../examples/games/pixel-3d/idle_aquarium/idle_aquarium.rune)
is a relaxed, model-based idle aquarium. Eight animated fish varieties earn
pearls while the simulation runs. The starter tank is physically compact
(scale 0.75); expansions grow it to 1.0 and 1.25 without moving the camera
farther away. Reef, lights, bubbles and resident swimming bounds follow the
tank size. Four glass panels replace the opaque walls, using Enhanced glass
tint on CPU or GPU; Standard retains the open view and solid corner posts.
Glass rotates around local Y before the instance's Z angle: the wide walls
use `glass=[8,18]`, `pitch=90`, `angle=90`; the side walls use `[8,9]`
and `pitch=90`. This aligns their height and horizontal span with the frame.
Glass tint ignores surfaces within `1e-5` world-depth units of the pane on
both CPU and GPU, avoiding precision-dependent tint on coplanar frame edges.
Mouse/finger drags orbit freely through 360 degrees with eased movement.
Small taps still select residents; menus, keyboards and pause block rotation.
Left/right controls ease toward the same orbit target.

Browser canvases can opt into horizontal drag actions with
`data-pixel-drag-action=drag_orbit` and CSS `touch-action: none`. The action
receives signed degrees (180 per canvas-width of horizontal drag). A movement
over 8 CSS pixels starts dragging and suppresses resident/HUD click activation;
HUD pointers retain priority. The host validates the action at mount time.
This opt-in attribute leaves existing canvases unchanged.
See `tests/browser/idle_aquarium_rotation.py` and
`runtime/rune-web/src/pixel3d/index.ts`.

Voxel rendering accepts finite cameras outside the world bounds, intersecting
the volume before traversal (as already done for hinged terrain). Rays facing
away produce sky rather than an error. Gameplay voxel movement/target bounds
are unchanged. This permits full aquarium orbits without stopping the browser
loop when the camera leaves the terrain volume. See
`runtime/rune-web/src/pixel3d/voxel.ts` and `runtime/rune-web/tests/voxel.test.ts`.

Start with 18 fish spaces, buy two tank
expansions for 600 and 2,400 pearls to reach 24 and 30 spaces, buy five reef upgrades,
and welcome a decorative moon jelly at reef level three. One sunset crab
starts on the sand; bottom critters do not earn pearls but need feeding and age.
Adoptions cycle through clownfish, blue tangs, royal grammas, puffers,
angelfish, butterflyfish, neon tetras and lionfish. New models have distinct
silhouettes, markings and fins; neon stripes emit a subtle glow in Enhanced.
Existing saved species IDs 0-3, names and lifespans remain unchanged.
New species reuse the existing 45-90-minute lifespan range; none changes income.

Feeding costs one pearl per living fish or critter, minimum one pearl.
Dead residents do not count. Price is recalculated at purchase; insufficient
pearls leave food, cooldown and feeding duration unchanged, with an explicit
notice. Successful feeding marks the save dirty. Buttons, quick HUD and menu
share the cost/affordability state.
It doubles living-fish income for 30 seconds, with a 40-second
cooldown before food upgrades. Feeding scatters pellets, flakes and algae across the upper tank,
independently of fish positions. They drift and sink at three different speeds,
then rest on the sand until the current feeding window ends. Fish notice
food at staggered times, reserve an available snack, swim toward it at
individual speeds, and visibly bob and nibble for 1.6-4.2 seconds while it
shrinks. Each finished snack earns two bonus pearls, once; fish take
2-6-second breaks between snacks. Uneaten food expires without penalties.
Collect an oyster gift every 20 seconds. The final 15 seconds of
each simulation minute are a triple-income glow festival; feeding stacks
with that multiplier.

Passive income is half the original example rate:
`living fish * (1 + reef level) * feeding multiplier * festival multiplier / 2`
pearls per running second. A starter tank earns 1.5 pearls/second; a saved
half-pearl remainder carries forward rather than being discarded; the persisted
`income_remainder` is an integer half-pearl unit (0 or 1) to match save restoration.
Snack and
oyster rewards are unchanged. The wallet caps at **100,000 pearls** for every
reward path; spending opens space again. Existing larger wallets clamp on
restore. Lifetime earnings remain cumulative and uncapped.

Tap a living fish, choose **UPGRADES**, then buy its **Style Kit** for 120
pearls: a rounded species-specific body, expressive eyes and animated fins.
**Candy** and **Moon stripes** cost 80 pearls each per fish and require its
Style Kit. Owned patterns and original colors switch free; Moon stripes glow
in Enhanced lighting. Ownership is per fish, not tank-wide. Applying a pattern
moves the picker highlight and marks it "Active on this fish"; owned switches
remain available even with an empty wallet. Cosmetic pieces select their owning fish and disappear
on death. Purchases do not reset age, hunger or care; dead fish cannot be upgraded.

The menu and browser shell offer **Tank care upgrades**, each capped at three levels:
- **Long-lasting food:** 150 / 350 / 700 pearls. Each level adds ten seconds
  to the next feeding window and cooldown, reaching 60 / 70 seconds.
  An already-running feeding keeps its original duration. Hunger relief
  and the per-resident feeding price do not change.
- **Longevity:** 200 / 500 / 1,000 pearls. Each level adds 10% of base lifespan
  to living and future fish/critters, up to +30%. Saved base lifespans prevent
  compounding on reload. Dead residents stay dead; starvation limits are unchanged.

Implementation: [`upgrades.rune`](../../examples/games/pixel-3d/idle_aquarium/upgrades.rune).
Purchase/cap guards are exercised by `upgrades.logic.test.rune`; real canvas
purchase targets, animated geometry and persistence by
`tests/browser/idle_aquarium_upgrades.py`.
The picker replaces the profile HUD rather than leaving a null callout;
browser regression coverage verifies simulation ticks continue in both upgrade shops.

Hunger increases once per running second: 600 seconds fills the hunger meter,
and 900 seconds without sufficient food causes starvation. Each completed snack
removes 300 hunger seconds; dropping food alone does not feed a fish.
Profiles show hunger, starvation time remaining, age and lifespan. Fish have
varied 45/60/75/90-minute lifespans and die at their lifespan even when fed.
Age and hunger stop while paused or closed; they never advance offline.
Glowtide shows a Paused overlay in the tank. Select Resume or press P to
continue in the browser, including in fullscreen.
Only living fish earn passive pearls. Dead fish occupy a space until removed.

Dead fish float belly-up to the surface. Tap/click one to retrieve it with a
brief net animation and free its space; replacements are purchased with pearls,
not automatically respawned. After 120 running seconds, unretrieved fish turn
green and gradually sink to the sand. Hungry living fish without a snack swim
over, nibble for 3-4 seconds per bite, and reduce their hunger by 180 seconds
per bite. Six bites consume the body and free its space; scavenging grants no
pearls. Names, species, hunger and ages of surviving fish remain unchanged.
An empty tank stays empty after reload, but oyster gifts still provide pearls
for adoption (18 pearls when empty).

**Reset tank** is available in the in-game menu and browser shell. An in-game
confirmation warns that the saved pearls, fish and upgrades will be erased.
Cancel or tap away preserves the tank. Confirm starts with 30 pearls, three
new fish, one crab, no purchased florals/cosmetics/care levels, no fractional
income remainder, and the original tank/reef/lighting configuration.

Bottom-left **flower** and **critter** quick buttons open themed in-game
variety pickers, also available from the browser shell. Choose a Sunburst bloom
(35 pearls), Violet sea fan (55), or Moon lily (75); up to 12 are planted in
automatically selected clear floor spots. Floral decorations stay rooted;
expanding the tank scales their placement. Critter choices are Sunset crab (45),
Hermit crab (65), Cherry shrimp (55), and Moon snail (40), with 12 total spaces
including the starter crab. Existing saved critter collections are preserved.
Unaffordable/full purchases are disabled;
failed landing/planting requests explain the lack of clear sand and spend nothing.
Successful purchases close the picker. Tap away or use Close to cancel;
Up/Down and Enter (or controller navigation) select a variety.

Crabs and shrimp scurry in eight cardinal/diagonal directions at constant
per-species speed, pause between bursts, and steer around reef plants,
purchased florals, the chest, tank walls, and other critters. Opposite foot
groups swing and lift alternately only while moving. Snails glide more slowly
without feet. Reef upgrades move any newly obstructed critter to clear sand;
decorations themselves never move to avoid animals.
Purchased varieties and floral planting slots survive reload, but critter
positions and walking phases restart. The reusable example logic is
[`critters.rune`](../../examples/games/pixel-3d/idle_aquarium/critters.rune).

Tap a living critter for its connected in-game profile, with editable name,
age, hunger and lifespan; Rename uses the same canvas keyboard as fish.
Critter hunger fills after 1,200 running seconds; starvation occurs at 1,800.
Lifespans are 90/120/150/180 running minutes for crab/hermit/shrimp/snail.
The shared Feed action (or profile Feed) scatters two sinking algae portions
per living critter. Critters reserve portions, approach using obstacle-aware
eight-way movement, and munch for four seconds; each finished portion removes
600 hunger seconds, without pearl rewards. Portions expire with the feeding
window. Death stops movement, feeding and foot animation; the body stays on
the sand until tapped for net retrieval, occupying a critter slot meanwhile.
Dead critters do not decay or become food. Names, ages, hunger, lifespan,
death and cause persist, without offline aging; existing saves gain care fields.
Retrieving the last critter leaves an empty bottom until a pearl-funded purchase
or confirmed reset. Fish and critters share the declared `residents` scene
array for visible-model picking; indices below `fish.length` are fish, followed
by critters and cosmetic pieces mapped to their owning fish.

The scene binds a voxel world and four gently pulsing point lights, with
emissive bubbles, tiny rim lamps and a pearl. Enhanced lighting is selected
by default; the shell also offers Standard and three color moods. Use the
Left/Right buttons, arrows or A/D to orbit the tank. Space feeds, 1 adopts,
2 grows coral, 3 expands the tank, C collects treasure, L changes the lighting mood,
P pauses, and F opens fullscreen. Tap/click the top-right hamburger
button or press Tab to open a right-side menu rendered in the game engine.
Care, upgrades, lighting, camera changes, and entering/exiting fullscreen
remain available inside the fullscreen surface, including on touchscreens.
Activating a menu action closes the menu; focus navigation does not.
Bottom-left snack and fish icon buttons provide quick feeding/adoption.
Unavailable quick actions are disabled. The hamburger, sound and quick-care
icons are drawn in the game HUD, not DOM overlays; external shell controls
remain available for accessible browser interaction.
The simulation keeps earning while the menu is open. The shell's buttons
remain available outside fullscreen.
The sea-glass menu uses the core HUD theme and sidebar sizing options:
large labels, rounded cards, a soft focus ring and quieter secondary text.
Tap outside it or use its close button to dismiss it. Up/Down moves focus
past unavailable actions, Enter/Space activates, and Backspace closes.
These keyboard mappings are suitable for browser-based remote prototypes;
this is not yet a packaged TV app.

The original **Moonlit Drift** soundtrack loops a 16-bar, 64-BPM score:
warm seventh/ninth string-pad chords, a gentle sine bass and sparse bells.
A low-pass bus, slow chorus, damped echoes and soft reverb keep it atmospheric
rather than beat-driven; it contains no drums. Browser music waits for the
first interaction. Sound buttons (including a speaker inside fullscreen)
or M mute without stopping idle earnings; pause quiets and parks the music.
Menus and feeding do not restart the loop.
Browser `data-pixel-mute` buttons expose the mute state through `aria-pressed`
and return focus to the canvas so keyboard shortcuts continue working.
The score is [music.rune](../../examples/games/pixel-3d/idle_aquarium/music.rune);
`python3 tests/browser/idle_aquarium_audio.py` checks real Web Audio output.

Tap/click a visible fish to open its top-left in-game profile bubble with species,
saved name, age, hunger and lifespan in the lagoon. Names accept 1-24 characters after trimming
edge whitespace. Starter fish have distinct default names; adopting a
new fish preserves existing names and ages. Age counts running simulation
seconds, stops when paused and survives reload; it is not a real-world birth
date and does not grow offline. Profiles continue the idle simulation and
can be dismissed by Close or tapping outside. A line connects the fixed
top-left bubble to the selected fish's current projected position and follows
its movement and camera orbit. Rename opens a canvas-rendered keyboard; there
are no DOM text fields inside the fullscreen game surface. The fish profile's
UPGRADES button opens its cosmetic picker; critter care upgrades are tank-wide.

Pearls, occupied fish count, per-fish names/species/ages/hunger/lifespans/death/decay,
tank size, reef level, floral slots, critter varieties/names/care, cosmetic ownership
and active patterns, base lifespans, food/longevity levels, fractional income,
lifetime earnings and lighting mood save
locally to the browser/origin under `glowtide-aquarium-v1`. Timers and
feeding bonuses restart on reload, but hunger and decay do not. Existing saves
gain the new care fields without replacing fish. There are no offline earnings or cloud
saves. This is a local example, not a published teaching-site game.

```sh
vectrune examples/games/pixel-3d/idle_aquarium/idle_aquarium.rune
# Open http://localhost:3036, or export a self-contained HTML file:
vectrune examples/games/pixel-3d/idle_aquarium/idle_aquarium.rune -o html > aquarium.html
vectrune test examples/games/pixel-3d/idle_aquarium --type logic
python3 tests/browser/idle_aquarium.py
```

## Neon Circuit

Available on the teaching site in v0.3.12 at
[/neon-circuit/](https://vectrune.com/neon-circuit/), with localized English,
Spanish and French guide pages. The game itself is English. Embedded and
standalone play use `/assets/games/neon-circuit/index.html` on the same origin,
so campaign saves survive switching locales or opening a new tab. Progress
is local to that browser/origin, not synchronized between devices.

On touch devices the title, stage selection and pause screens offer larger
HTML controls. On narrow screens the stage selector expands in the page,
highlights the selected stage and shows its status and requirements.
The directional pad moves, aims and climbs; FIRE and JUMP
can be held simultaneously with movement, WPN beside pause cycles unlocked
weapons, and DASH and first-person TURN controls appear when available.
The translucent button artwork leaves the full touch targets available. On
narrow touch screens, both games place their controls below the game view
outside fullscreen; fullscreen keeps them overlaid. Both
games offer Exit fullscreen in the pause menu and their title and selection
menus. Marble Run
retains its analog touch stick and adds an in-game touch pause button; its
level selector has scrollable course cards. These are game source changes,
not new engine or CLI APIs.

On the teaching site, rotating a visible Neon Circuit, Marble Run or Dog Walker preview
or site-exported standalone game from portrait to landscape expands the game
to the available browser area. On iPhone, a swipe prompt precedes expansion
to give Safari an opportunity to collapse its toolbar; Play now skips the
swipe. Safari controls may remain visible. Their narrow touch layouts group display and
other toolbar settings under Game options.
The fullscreen control remains available, and exiting stays in effect until
the next rotation. Browser chrome may remain visible, especially on iPhone.
This rotation behavior applies to the site exports, not all compiled games.
All game exports on the teaching site disable accidental text selection and
long-press callouts across the game document; text inputs and the site's source
viewer remain selectable. This is site-export styling, not a Rune runtime default.

Across `pixel`, `pixel3d`, and `sprite2d`, `@Controls` `touch` profiles also
support a compact translucent touch framework: set `"style": "compact"` and
`"opacity"` (0.1–1.0) on `touch`, use `"hit_size"` (44–240) for generous
transparent touch targets around smaller `"icon_size"` (18–120) translucent
visuals, and pick built-in SVG icons via `"icon"` (`fist`, `smash`, `sword`,
`fire`, `shield`, `bolt`, `star`, `jump`, `dash`, `use`, `pause`, `play`,
`fullscreen`, `weapon`, `left`, `right`, `up`, `down`, `cam_left`, `cam_right`,
`paw`, `skip`). Games can also define custom icons in `"icons"` on `touch` (or
inline on a button's `"icon"`) as SVG path strings (`"M..."`), objects with
`"path"` / `"paths"` (plus optional `"view_box"`, `"stroke_width"`, `"fill"`),
or custom image URLs / data URIs via `{"src": "..."}` — including overriding
built-in icon names. Joysticks also accept `"offset"`, `"hit_size"`, `"icon_size"`,
and `"opacity"`. Games that need no visible on-screen controls can bind
`"tap": {"input": "...", "hold": true}` (or `"command"`) directly on `touch`.

Dog Walker and Skybound 2 provide a touch pause control during play and an
Exit fullscreen option in the pause menu. Dog Walker also offers an exit from
its title and result screens; Skybound 2's atlas offers an exit so the
destination controls below the game remain accessible. Rune Crypt provides a
fullscreen exit outside gameplay and in its pause menu.
Glowtide Aquarium's in-canvas menu contains its fullscreen toggle, keeping
the tank's touch controls unobstructed.

[Neon Circuit](../../examples/games/pixel-3d/neon_circuit/neon_circuit.rune) starts as
a side-scrolling action platformer. Each sector has its own entrance and
route colors. Cyan marks checkpoints and warm red marks boss gates.
Four-tile-wide platforms have a two-tile center lane. Circuit markings,
frost, caution stripes, and other lane patterns help distinguish sector
families and exposed walls. The patterns stay on the original blocks as the
platforms rotate during the escape transition. The title scene uses blue
and pink light around Axel, with green and yellow on the skyline and floor.
The robot-select preview changes its accent light to match the selected sector.

The [Neon Power Grid](../../examples/games/pixel-3d/neon_circuit/levels/01_volt.rune)
is a 180 × 36 side map shared with Guppie. Climb the first two ladders to
cross the broken floor. Hold Down at the maintenance hatch to descend into
the generator tunnel. The power shaft doubles back to the left before the
upper crossing. A short ladder above the crossing leads to optional supplies.
The camera looks down during the descent to the reactor. Checkpoints mark
the tunnel entrance, shaft approach, upper crossing and boss airlock.
Axel can complete the route and escape using the starting equipment.

The cabinet's **Enhanced lighting** option keeps the chosen resolution.
Marked neon, cores, and bolts cast colored bloom. Glass gains a faint
tint that brightens at shallow viewing angles, and nearby actors and
capsules cast contact shadows. Haze separates the skyline and distant
corridor walls from the action. Enhanced lighting is the default. The
cabinet remembers your choice between Enhanced and Standard.

As the boss dissolves, upright panes rise behind it and frame the skyline.
The panes tilt into the glass deck while the old platforms turn into walls,
the camera moves overhead, and Axel somersaults onto the deck. Through the
glass, the original scenery keeps its side-on projection. Pits cost a life
in side view. During the escape, reinforced glass spans those gaps along
the return lane. A descending whoosh follows Axel's fall and a short impact
marks his landing. A short victory fanfare plays during the boss breakup.
The glass hum rises in pitch and volume as the panes lift. Axel's landing
begins a 450 ms crossfade from the fanfare's final chord to the escape
score. Red alarm
lights pulse during the escape, and the entrance capsule has a cyan light
to mark the destination. A clear bay at each entrance keeps the capsule
above the glass and away from the rotated walls. The escape score starts
at 132 BPM and climbs in one-BPM steps. Tempo changes take effect on a
whole beat beyond the Web Audio lookahead, so scheduled notes retain
their timing and the playhead stays continuous. The quiet alarm becomes
higher and more frequent in the last ten seconds. Retrying restarts both
the score and the alarm cycle.

The six Master Robots share a distinct boss theme in 3/4. It starts when
the fight engages and gives way to the victory fanfare on defeat.
In the side-view fights, bosses collide with platforms, land on raised
surfaces, and hit overhead cover. Losing a life plays a death cue, and the
sector music restarts when Axel finishes respawning. The stage’s enemies
reboot on the deck. Walkers and drones approach across both axes, turrets
shoot across the deck, and solid walls stop hostile projectiles in both
perspectives.

After an Intro Robot, the return stays overhead. Use WASD or arrows to move,
including diagonally, or use the stick to move at any angle. X or click fires
along the last movement direction. After a Master Robot, the same overhead
landing leads into a zoom and fade to Axel's first-person view. W and S move
forward and back, A and D strafe, and Left and Right turn. On gamepads the
left stick moves and the right stick turns. Touch adds two turn buttons.
Shots follow the view direction. Space jumps in both views. Hold Tab for
the weapon wheel to select an unlocked gun while the escape clock pauses.
The countdown starts after the fade and
retries return to the same perspective. Destroyed
enemies burst into pixel debris across the deck. Follow the deck back to the
entrance capsule to collect the core, unlock the boss weapon where applicable,
and save the sector clear. The return starts with 75 seconds and stops
counting while paused. The centered clock grows in the last
20 seconds and pulses red in the last ten. A combat death on the deck costs
a life and returns Axel to the boss room with the clock still running.
A timeout also costs a life. If lives remain, **Try Again** starts at the
boss room with a fresh clock, full health, and the deck enemies reset.
At zero lives, **Game Over** offers a fresh sector run or stage select.
Collected cores and weapons stay saved.

Volt Viper's return has three deck encounters. A drone rounds the
old platform to flank Axel while a walker holds the main lane.
Amber markings and a charge cue warn of a low turret shot that Axel
can jump or sidestep. A green launch pad feeds a charged boost rail.
Move left and dash from the pad to clear the live coil and save time.
The pad supplies a charge on the first clear before Volt Surge is
unlocked. The main lane stays open and the 75-second clock is unchanged.

Cryo Shade's overhead return has two alternating rows of frost vents.
Blue lights warn before each row erupts and slows Axel on the ground.
Jump over the frost or switch lanes. A coolant cache off the main path
restores two health and eight weapon energy once per attempt.

Storm Valkyrie's first-person return has fans that push Axel sideways.
An amber beacon and rising sound warn of the gust. Counter it by strafing
or shoot the glowing relay down the lane to shut the fans off for the
attempt.

Every sector has its own return encounter. The first six remain overhead.
All six Master Robot returns switch to first person after the deck flip.

| Sector | Return encounter |
| --- | --- |
| Mag Titan | Follow the direction arrows on the magnetic rail. Ride a westbound pulse or jump clear of an eastbound one. |
| Pyro Nova | Keep ahead of the thermal purge or jump over the advancing fire front. |
| Phase Phantom | Shoot past the flickering echoes and hit the steady cyan cache for up to four extra seconds. |
| Pulse Saw | Watch the crossing blades. Jump over them or run behind them as they move away. |
| Glacier Reactor | Keep moving past the glowing floor markers before the falling ice lands. |
| Ghost Protocol | Cross the listening zone without shooting to avoid triggering its tracking volley. |
| Iron Hydra | Time your run between the strokes of two assembly presses. |
| Prism Archon | Jump the low laser gates or run under the high beams. Each gate previews its next beam. |
| Omega Overlord | Collect three Aegis rings, including two in midair, to absorb the next hit. |

Each optional reward can be earned once per attempt. Timed retries reset
the encounters along with the regular deck enemies.

Press **G** or select **Master Gate** on the cabinet to inspect the
Citadel entrance at any point. The six Master cores recovered from sectors
07–12 light the gate's key slots. Existing campaign clears count as keys.
Finishing the last Master's victory sequence takes Axel to the open gate.
The cabinet's **Super Code** field accepts `SUPERCODE` to unlock all six
weapons, grant all six Master keys, and open the gate immediately. These
unlocks stay in the current save. Individual boss clears and the finale
clear still come from playing them.

The Master Level is a five-room finale. Platform across the Switchyard,
shift to a miniature route on the Backplane, navigate the overhead Prism
Grid, cross the Glass Tunnel in first person, and fight the Conductor,
a mechanical dragon with a six-joint neck. Its head comes into range as
it swoops and opens its jaws before firing.
Shoot each relay and cross the lit exit to advance. The weapon wheel works
in every room, and Axel can jump across the two glass routes. The
150 BPM techno score continues across the camera shifts. Local light
pulses follow its rate while each room uses its own colors. A lost life
restarts the current room. Defeating the Conductor and crossing the last
exit saves the campaign clear and starts a dawn credits roll with its own
theme and the credit “Game by Dave Thomas.” The finale stays available
for replays.

Neon Circuit's `refresh_pause_ui` caches the pause panel until its title,
weapon label, health, maximum health, lives, defeated count, or selection
changes. This avoids rebuilding its text and choices on every gameplay tick.

The shared CPU voxel renderer uses a flat render buffer for chunked worlds
up to 131,072 cells. For scenes with up to 1,024 occupied chunks, it can
project their solid bounds into screen tiles and skip rays in open space.
It falls back to full ray traversal when a visible chunk crosses the near
plane. Tilted terrain uses the same culling in its rotated pose. The
backdrop, depth ordering, and point lights keep their original projection.

To measure Neon Circuit at 576×360, export the same game with each engine
build and compare the CPU render times and sampled color and depth hashes.
The benchmark covers the entrance and mid-flip and checks frames throughout
the transition.

```sh
python3 tests/browser/neon_circuit_performance.py --html before.html --output before.json
python3 tests/browser/neon_circuit_performance.py --html after.html --output after.json --compare before.json
```

```sh
cargo build --bin vectrune
target/debug/vectrune examples/games/pixel-3d/neon_circuit/neon_circuit.rune -o html > neon-circuit.html
target/debug/vectrune test examples/games/pixel-3d/neon_circuit --type logic
```

### Side-map center materials

Set `center_voxel` on a solid foreground `@SideMap` legend entry to
paint its two center tiles across Y with a different material. Both material
IDs are 1-based indices into `materials`. A platform spanning `"depth": [5, 4]`
uses the regular material at Y 5 and 8 and the center material at Y 6 and 7.

```rune
materials = ["nc/deck", "nc/lane_grid"]
legend = {"#": {"voxel": 1, "depth": [5, 4], "center_voxel": 2}}
```

Omit the center field for uniform depth, and keep door, barrier, and hazard
materials on their own legend entries. The center tiles remain solid.

### Floating HUD countdown

Set `countdown` to remaining seconds in a floating HUD object. It accepts
fractional values from 0 to 3599. The browser and shared desktop renderer
round the visible MM:SS clock up and use the fractional value for the
final-ten-second pulse. Advance the number in game logic so the display
follows the same clock as gameplay.

### Point lights

Bind a scene’s `lights` to a list initialized in its logic state. The shared
JavaScript pixel-3D renderer supports point lights in browser and desktop
voxel scenes and cinematic title scenes. The title scene can bind its own
state list with `lights = title_lights`. Lit scenes use the CPU renderer.

```rune
@Scene/neon_circuit
world = world
lights = lights
```

```rune
state:
    lights = [
        {"x": 4, "y": 9.5, "z": 3, "color": "#20e9ff", "radius": 5, "intensity": 0.8}
    ]
```

Use up to eight lights. Positions are finite world coordinates. Colors are
`#RRGGBB` strings or RGB integers. Radius is in world units, greater than
zero and at most 64. Intensity is between 0 and 1. Move or dim a light by
updating its record in an action. Set the list to `[]` to remove all lights.
The additive falloff uses the distance to each visible voxel or model surface
and is unshadowed. Sky, the side-on backdrop, and the HUD keep their own colors.
See [Neon Circuit’s lighting actions](../../examples/games/pixel-3d/neon_circuit/lighting.rune).

## Signal Run

[Signal Run](../../examples/games/pixel-3d/signal_run/signal_run.rune) is a first-person
voxel shooter and spaceflight campaign. A courier and the shuttle AI Lumen follow
a falsified evacuation report from Cinder's mine to the archive on Glass and
the orbital relay on Tempest. Each chapter starts with a two-angle launch
from the cruiser. Pilot the shuttle through the lit gates in the asteroid
field, then use the final gate to begin landing. The camera follows the shuttle
from orbit into the atmosphere, cuts to a side view on approach, and shows
touchdown from beside the landing pad. The rear hatch opens and the ramp
extends. The pilot walks down before first-person control resumes at the foot
of the ramp. After the objective, press E near the rear of the shuttle. The
pilot walks up the ramp, the hatch closes, and the shuttle lifts off toward orbit.

Orbital drones patrol the routes. The shuttle takes hull damage on contact
with the cruiser or debris. If a flight fails, retry from the hangar. A failed
ground mission restarts on its current planet. P pauses during cutscenes too.
Press Enter or **Skip cutscene** to move to the same point as the end of the
sequence.

```sh
cargo build --bin vectrune
target/debug/vectrune examples/games/pixel-3d/signal_run/signal_run.rune -o html > signal-run.html
target/debug/vectrune test examples/games/pixel-3d/signal_run --type logic
```

Open `signal-run.html` and choose **Begin campaign**. WASD moves on foot or
controls thrust and strafe in flight. Mouse or arrows look in both axes,
click or X fires, and E interacts or lands the shuttle. Space jumps on foot or
climbs in flight, Ctrl descends in flight, and Shift sprints or boosts. P
pauses, M mutes, and F toggles fullscreen. Click the canvas to capture the
pointer. Esc releases capture. If capture is unavailable, mouse look works
over the focused canvas. On touch, use the movement stick, drag the game view
to look, and use **Fire**, **Use**, **Jump**, and in flight **Down**. On a
controller, the left stick moves, the right stick looks, the right trigger
fires, and the south, east, and west buttons jump or climb, descend, and
interact, respectively. View/Back advances and Start pauses.

The ground maps have a 38 × 25 tile footprint. Cross Cinder's trench bridge
and enter the smelting yard. On Glass, the upper archive gallery spans a
lower service passage with stairs to the gallery at either end. Climb the
Tempest causeway, cross the upper relay deck, and defeat the Warden to
broadcast the signal. The HUD points to the next objective and indicates when
it is above or below you. Return to the shuttle after each planet's objective.

Drones patrol, pursue the pilot and flash amber before shooting. Their bodies
check the volume around them for voxel collisions. When destroyed, they spin
and dissolve, with wrecks falling until they hit solid terrain on a planet.
Cyan pulses show the blaster's path, red bolts travel through the world and
the Warden fires a three-bolt spread. Solid cover stops shots. The pulse
blaster recharges when you stop firing and green packs restore suit charge.

The [planet layouts](../../examples/games/pixel-3d/signal_run/planets.rune) and
[flight routes](../../examples/games/pixel-3d/signal_run/flight.rune) swap voxel
volumes with `voxel_world` and `voxel_fill`. The map supplies the sky.
[Ground controls](../../examples/games/pixel-3d/signal_run/campaign.rune) use
`voxel_move` for gravity, jumping and stairs, while the flight controls apply
thrust without gravity and share voxel clearance checks with the
[enemy movement and combat](../../examples/games/pixel-3d/signal_run/combat.rune).
The [cutscene logic](../../examples/games/pixel-3d/signal_run/cinematics.rune) positions
a separate camera, shuttle, and exhaust effect in the same voxel worlds.
The scene switches from the orbital map to the ground map during reentry.
The [boarding animation](../../examples/games/pixel-3d/signal_run/boarding.rune) slides
the hatch panels, scales the ramp around its cabin-floor anchor, and alternates
pilot stride models while following the ramp's height. The HUD uses `ui.cinema`
to label shots and fade between the two maps.

## Starfall Protocol: side-scrolling space adventure (v0.3.6)

[Play Starfall Protocol](https://vectrune.com/starfall/) or explore its
[Rune source](../../examples/games/pixel-3d/starfall/starfall.rune). It is a space
metroidvania built on pixel-3d, with movement confined to one plane and a fixed
side-on camera. Explore Kepler Station, recover jump jets in the cargo bay,
enter the overgrown Hydroponics sector, unlock air dash, and restore its relay.
Return through the cargo shortcut, climb the western ledges with jump jets,
then air dash across the thirteen-tile gap to the plasma perch above the ship.
Jump jets alone cannot bridge this gap; a missed crossing lands on the lower
docking deck for another attempt. Plasma collection also requires the dash module.
With plasma, breach
the powered violet seal, restore the Gravity Foundry, defeat the Crypt Warden,
and carry its core to the ship. The station's 128 x 21 x 20 volume, the garden's
80 x 21 x 20 volume, and the Foundry's 96 x 21 x 20 volume use sparse terrain
chunks. The shared sparse factory supports up to 4,096 tiles on each horizontal
axis, subject to the logical-volume and resident-chunk budgets described below.

```sh
cargo build --bin vectrune
target/debug/vectrune examples/games/pixel-3d/starfall/starfall.rune -o html > starfall.html
target/debug/vectrune test examples/games/pixel-3d/starfall --type logic
cargo test --test starfall_app
python3 tests/browser/starfall.py
```

Open `starfall.html` and choose **Board station**. A/D or left/right arrows move;
Space jumps, left click or X fires (J remains an alternate), and W/Up aims vertically.
Hold S/Down to duck on the ground, move slowly and fire from a lower muzzle.
The crouched combat height is 0.85 tiles versus 1.6 standing: the Warden's leap
and high projectiles can pass overhead, while low bolts, grounded contact and
slam shockwaves still hit. Release or jump to stand; airborne ducking is disabled.
Controller right shoulder or left stick down ducks; on touch, push the movement
stick down to duck or up to aim.
Hold left click or X to charge plasma and release to fire; mouse firing does not
lock the cursor or change the side-on aiming direction. Jump jets unlock a second
press of jump in midair. P pauses and shows the map, V mutes, F toggles fullscreen, and Enter
starts an expedition. Controller left stick moves, A jumps, X fires, left shoulder
aims up, View/Back starts, and Start pauses. Touch supplies a movement stick,
Jump, Fire, and Pause. E uses nearby hatches; after collecting the air-dash module,
jump and press Shift/K for a brief horizontal burst. Dash is limited to once per
airborne trip and recharges on landing, with brief damage protection during the
burst. Controller B dashes and Y uses hatches; touch shows DASH after unlocking
it and USE only near an interaction.

### Exploration, optional upgrades and combat cues

The map appears only on the pause screen. P, controller Start/left trigger,
or the touch PAUSE button opens it. Gameplay freezes while paused; resume with
the same control. Cyan marks the pilot's room,
green marks explored rooms, red marks locked routes, and grey marks unknown rooms.
Restored shortcuts appear as dotted cyan links. Exploration is saved alongside
sector progression and survives game over. Old saves receive empty exploration
and upgrade fields through the existing shape-based save migration.

The starting upgrades occupy crypts reached through visible energy portals.
Use E/USE at the **PROPULSION CRYPT** gateway near cargo x=49 for jump jets.
Hydroponics' **DASH CRYPT** gateway is on the upper canopy at x=23.5, z=17:
climb past the repair pod, then double jump onto the four-tile-higher ledge.
Both gates stand on solid platforms; walking past one cannot teleport the pilot.
Each connects to a 56x21x24 crypt with descending steps, a guard, a solid item
pedestal and two return portals. Leaving without the upgrade returns beside its
gateway safely. Parent terrain, enemies, checkpoints and bosses stay preserved.
Animated energy fragments and six orbiting motes mark each gateway. Arrival adds
a short expanding, dissolving ring while the pilot and rifle materialize. Portal
animation follows the game clock and freezes while paused. A dedicated portal
sound accompanies the existing door chime.

Purple hatches lead to the optional Signal Archive (72x21x20) and the expanded
Gravity Observatory (96x28x20):

- **Signal Archive:** enter from the station's western middle ledge at x=33,z=10
  with jump jets and air dash. Climb, cross a thirteen-tile breach, then climb to
  the capacitor. It reduces plasma charge time from 24 to 18 ticks (0.8 to 0.6s).
- **Gravity Observatory:** enter from eastern containment at x=74 after acquiring
  the magnetic glove. Its console enables low gravity; combine jets and dash across
  the raised route to suit armor, adding two cells to the current maximum.
  Descend beyond the armor for the optional **Void Curator** chamber.

Both rooms have a return hatch at the entrance and another beside the reward.
They return to the original station entrance and preserve its enemies, bosses,
checkpoint and broken seals. Rewards are banked immediately and survive game over;
starting a new campaign after the ending clears them. Repair pods, beacons,
sector transitions and lethal recovery heal the upgraded maximum health.

Standard drones, spore skimmers and forge sentries brighten during their firing
windup and play a short lock-on cue. Approaching an enemy whose cooldown has
already elapsed grants a full 24-tick warning before its first shot. Directional
red edge markers point toward lateral damage sources for 20 ticks, supplementing
the existing flash and suit reaction. Ground and overhead impacts retain their
normal hit reaction without inventing a lateral direction.

### Hydroponics and connected sectors

The cargo hatch at x=52, beside the jump-jet bay, leads to a dark greenhouse of
glowing flowers, alien trees, hanging vines, glass shelves, and a broken canopy.
E/USE is press-edge triggered, so holding it cannot bounce between sectors.
Door transitions preserve the station's enemies, pickups, checkpoints, seal,
and Warden state; projectiles and transient effects are cleared between rooms.

Explore the western canopy for a repair pod, then use jump jets to climb to the
higher dash-crypt entrance. Use its portal for air dash, return to the upper ledge, and
combine jumping, jump jets, and dash to cross the
twelve-tile greenhouse breach. Four spore skimmers patrol the garden, with
animated wings, pollen deaths, and slower green projectiles. The **Rootheart**
miniboss telegraphs a vine eruption and fires spores; jump or dash to evade,
then shoot its exposed bloom. Its health bar and battle camera track the fight.
Fatal deaths restore an undefeated Rootheart's health, as with the Warden.

Defeating Rootheart reveals the garden relay. Collecting it powers the reactor
seal and opens a two-way shortcut between the eastern garden and cargo near the
first beacon. Plasma alone cannot break an unpowered seal. The relay also banks
Hydroponics completion, jump jets and air dash under `starfall-campaign-v1`.
Game over, returning to title, and browser reload preserve that completed sector
and its traversal gear. Plasma resets with a new attempt until the Foundry is
also completed and banked. The final reactor fight always belongs to the attempt.
Completed Hydroponics remains visitable
through either hatch. Winning and choosing **New campaign** clears the banked
sector for a fresh full adventure. Restricted storage falls back to session saves.

The greenhouse has its own bell/string exploration track and Rootheart battle
variation. The reactor crypt remains the finale; the existing ship opening,
three-life system, ghost recovery, plasma charging, and ending remain in use.

### Gravity Foundry

Past the violet seal, E/USE at the containment hatch (x=69) enters a furnace
hall of coils, pistons, iron columns and glowing pools. Entry requires the garden
relay and plasma. First inspect the **overhead carrier** at the west dock. Its scan
unlocks the service workshop above the entrance: backtrack with jump jets over
two upper ledges and recover the **magnetic glove** from its pedestal. Jump beneath
the carrier to grip its underside, then hang across the 27-tile furnace span.
Space releases into a jump; a short grace period prevents an immediate re-grab.
Without the glove, the carrier cannot catch or support the pilot. Pause and ghost
recovery freeze its motion.

At the far dock, E/USE at a gravity console switches between **normal and low
gravity**. Low gravity reduces acceleration from 0.035 to 0.012 tiles per tick
squared. Combine it with jump jets to reach the high gantry, eight tiles above
the dock. A second console in the lower arena lets you restore normal gravity
before the **Iron Cantor** fight. Watch its raised hammers, jump the pair of heat
waves, and release charged plasma while its furnace vent is open. The Cantor has
24 HP, a dedicated life bar, vent/hammer/hit animations, and a separate battle
score; fatal deaths reset an undefeated Cantor.

Collecting the Foundry relay opens a two-way cargo shortcut at x=58 and releases
the crypt bulkhead. The save adds `foundry` under the existing
`starfall-campaign-v1` key; older Hydroponics saves retain their completed garden
and start with Foundry incomplete. A banked Foundry restores the magnetic glove,
plasma, jump jets and air dash after game over or reload, and keeps both access
barriers open. The title, game-over screen and pause map explain saved progress.
**New campaign** after victory clears both saved sectors for a full replay.

The overhead carrier uses a game-authored grip range beneath its slab above the
static voxel terrain. Carry runs before player movement; hanging poses, a raised
glove and a magnetic contact effect show the attachment. Jumping detaches cleanly.
The background pistons animate visually; they do not collide with the pilot.
Foundry music pairs a 96 BPM mechanical exploration score with a 120 BPM Cantor
variation. Both use the existing portable synthesizer.

The title screen flies around Kepler Station using a separate looping camera.
Starting an expedition plays a 20-second introduction: the salvage ship leaves
the Helios Ark, shrinks to a distant light, and disappears while the mission
story scrolls. The Ark's failing starcore threatens its gardens and air supply;
the pilot must recover a replacement from abandoned Kepler Station. This leads
into the 3.6-second approach, thruster landing, and pilot disembarkation.
Returning with the core starts boarding and a four-second takeoff, followed by
a nine-second homecoming that restores the Ark's lights and a 23-second credit
roll, including **Game by Dave Thomas**. Victory follows the credits.
Enter, the controller's confirm button, or the touch **Skip** button advances
the introduction, homecoming, and credits. Pause freezes every sequence and
its music; movement and weapons remain locked until disembarkation. Original
title, mission, and homecoming scores use the shared synthesizer.

The reusable `ui.cinema` HUD supports up to 64 text `lines`, a pixel scroll
`offset`, normalized `top`/`bottom` clipping bounds (defaults 0.55/0.94), font
`scale` (1 or 2), line `spacing` (12–48 pixels), and a `fade` from 0 to 1.
The fade darkens the world beneath the letterboxed text, keeping the story
readable in both browser and shared desktop rendering. Starfall's cinematic
worlds, ship animations, and text timing are authored in
[`cinematics.rune`](../../examples/games/pixel-3d/starfall/cinematics.rune).

After finding plasma, hold fire for 24 ticks (0.8 seconds; 18 ticks with the optional capacitor), then release to fire
a six-damage charged blast. The muzzle orb grows as it charges, the HUD displays
charge progress, and a sound signals readiness. Short taps release weaker shots;
only a fully charged projectile can break the violet seal. Charge cancels on
death and resets for a new expedition. A broken seal clears collision immediately,
then its visual shell shakes and dissolves over 36 ticks with fragments and a
small, brief camera shake. Pause freezes charge and seal animation.

The HUD starts with four suit-health segments and grows with permanent boss
containers and optional armor, turning red at two HP or less, plus
**three total lives**. Blue beacons repair the suit and set a respawn point;
they do not replenish lives. Ordinary hits reduce HP in place and grant brief
protection. A depleted suit loses one life, collapses through two death poses,
and dissolves. While lives remain, a cyan ghost floats back to the saved beacon
with a trailing signal and a smoothly following camera. The suit rebuilds there
automatically with full HP and protection. Falls use the same recovery sequence,
costing two HP and preserving the remainder; a fall consumes a life only if fatal.
Combat freezes during recovery; pause also freezes the ghost. Upgrades, broken
seals, defeated enemies, and the recovered core survive the first two deaths.
The third death finishes its collapse and opens **Game Over**. Enter or **New
expedition** resets attempt progress, checkpoints and bosses, restores three
lives, and replays the landing. Completed sectors and their gear remain banked;
the button reads **Continue campaign** when that save is available. Returning to
title also preserves completed sectors. Beyond containment, jump up two temple steps to an
overlook beacon, then descend five tiles into a broad sanctuary lined with
stone columns, cyan braziers, a wall sigil, and a raised core altar. The exit
steps are climbable with jump jets, including on the return trip.

The larger **Crypt Warden** has 48 life, an illustrated portrait and a dedicated
life bar. Descending to the sanctuary floor wakes it. Four walking poses animate
patrol and recovery; raised arms telegraph a marked leap, a crouching landing
releases shockwaves in both directions, and moving ribs animate its exposed-core
breathing. Avoid the marked landing spot, jump the slam wave, then fire during
the cyan-core phase. Armor blocks shots outside that phase. The camera widens
and frames both combatants. A fatal player death restores an undefeated Warden
to all 48 HP, its home position, and its dormant phase for a fresh fight.
Nonfatal hits and falls preserve boss damage. A defeated Warden stays defeated
through the remaining lives. Defeating it reveals the core on the eastern altar. Recovery
alone does not win; climb back out and return the core to the docking bay.

The Warden's death arms three one-shot security encounters for the return trip.
After collecting the core, crossing x=116, 74 and 46 spawns one **hunter** and
one **deck crawler** in the crypt, containment and cargo areas respectively.
Hunters flash an orange windup before a directed flying lunge; crawlers animate
their legs, stop to charge, then fire a low bolt that can be jumped. Both have
distinct damage flashes and particle deaths, and charged plasma kills either
in one hit. Distant enemies remain idle until the pilot approaches. Encounter
flags and defeated enemies survive ghost recovery and sector trips for the
current expedition; a fresh expedition clears them. There is no escape timer.

Models, textures, synthesized effects, music, HUD, and game logic are authored
in Rune. The pilot has layered armor, a reflective visor, an oxygen pack, a
four-frame walk cycle, airborne and upward-aiming poses, and an independently
recoiling rifle. Drones animate their thrusters; the guardian's shutters open
around its exposed core. Damage flashes brighten the pilot and enemies, while
enemy deaths throw sparks and spinning armor fragments through expanding blast
rings. Particles expire automatically and are capped at 96. Jump jets leave a
short cyan exhaust trail. The original eight-bar, 72 BPM E Phrygian score layers
low bass pedals, sustained string chords, sparse bell echoes, and tom percussion.
A separate eight-bar, 132 BPM battle variation brings brass, driving bass and
heavier percussion when the Warden awakens. It continues through the fight without
restarting each tick. Defeat, leaving the arena, or ghost recovery restores the
exploration score; re-entering an unfinished fight starts battle music again.

The browser and QuickJS regression share an input-only route through
the complete expedition, render its major milestones, and verify a round trip
without losing a life. Browser checks also cover keyboard, controller, touch, pause, and
replay; presentation fixtures render aiming, recoil, walking, airborne poses,
hit flashes, drone debris, and the guardian explosion. The route renders every
boss phase, checks its life bar against damage, and completes both the temple
descent and return ascent with real movement inputs. Recovery fixtures check
the life bar, collapse, ghost travel, pause, camera continuity, automatic rebuilding,
and equipment retention. Logic scenarios also cover nonfatal hits and falls,
equipment gates, effect expiry, and restart cleanup.
Weapon fixtures cover hold/release behavior, charged-projectile seal gating,
the dissolving wall, pause, and cancellation on death. Browser checks also sample
the actual boss synthesizer output for nonzero audio energy.
Lifecycle fixtures render the title flyover, introduction, landing,
disembarkation, boarding, takeoff, homecoming, credits and Game Over. They verify
natural cinematic completion, skipping, pause, three deaths, boss healing, and
a complete expedition reset.
Garden scenarios cover door debounce, preserved station state, dash gating and
recharge, relay progression, miniboss armor and death reset, and saved gear after
game over. The browser regression also reloads the real saved campaign and checks
the actual keyboard and touch hatch/dash adapters.
Foundry scenarios cover entry gating, magnetic carry and jumping off, console
press-edge behavior, save migration, banked glove/plasma and released bulkheads,
and Cantor armor and death reset. The shared browser/QuickJS route rides the
shuttle, verifies pause freezes it, performs the low-gravity ascent, defeats the
Cantor and returns through the shortcut before continuing to the crypt.
Return-enemy fixtures exercise the Warden death hook, core gating, all three
waves, hunter lunge and crawler charge/shot phases, pause, damage flashes,
particle deaths, recovery without duplicate spawns, and restart cleanup. The
input-only campaign route completes the return journey with all six spawned.
Enemy patrols and lunges sweep their animated bounds against terrain, including
wings/thrusters; crawlers also require ground beneath both feet. The greenhouse
skimmer over the raised terrace starts at its correct deck height. Movement
fixtures scan complete patrol cycles in all three sectors, test wall tunneling
and platform edges, and compare standing versus crouched Warden contact and
projectile damage. Keyboard, controller and touch ducking use the real adapters.

## Skybound: third-person platforming (v0.3.5)

[Skybound](../../examples/games/pixel-3d/skybound/skybound.rune) is an original, Mario-inspired
3D platform game built in Rune: six floating islands, twelve collectible coins,
three patrolling bugs to stomp, three hearts, a blue checkpoint flag, and a
golden summit star. Coins are optional for victory and remain collected after a
fall. Reaching the flag refills hearts; losing all three ends the run. A new
adventure resets everything. Progress is session-only.

Build the current CLI from source, then export a self-contained browser game:

```sh
cargo build --bin vectrune
target/debug/vectrune examples/games/pixel-3d/skybound/skybound.rune -o html > skybound.html
target/debug/vectrune test examples/games/pixel-3d/skybound --type logic
```

Open `skybound.html`, then select **Begin adventure** or press Enter with the
canvas focused. WASD/arrows move relative to the camera; Space jumps; Shift
runs; Q/E orbit; R centers the camera behind the character. P pauses, F toggles
fullscreen, M toggles sound. Gamepad left stick moves, A jumps, X runs, and
right stick/shoulders orbit. Touch has a movement stick, jump/run buttons and
camera buttons. Jump near the edge for wide gaps; land on bugs from above to
bounce. The authored course is fully traversable at walking speed.

The scene binds `camera` separately from its visible `avatar` model. Game
logic smooths the elevated orbit camera and acceleration, implements press-edge
jumping, and animates the character, coins and enemies. Camera placement is
bounded to the voxel volume and looks toward the player; the open course is
authored with camera clearance. This is an example of a game-authored follow
camera, rather than a general camera collision solver. `mouse_look = false`
keeps the pointer free in browser and desktop hosts.

Skybound uses [optional voxel movement tuning](voxel-worlds.md#volume-tools-and-movement)
for a higher jump arc and to disable automatic ledge stepping. Existing voxel
games retain their movement defaults. Models, voxel depth, synthesized effects,
and the original chiptune use the shared browser/QuickJS runtime. The source
includes logic scenarios; `tests/browser/skybound.py` traverses the full course
with real inputs and checks desktop/mobile controls, and `tests/skybound_app.rs`
checks QuickJS rendering without opening a window.

## Skybound 2: Beyond the Concept (v0.3.5)

[Skybound 2](../../examples/games/pixel-3d/skybound_2/skybound_2.rune) is a separate campaign;
the original Skybound sources and exported game remain intact. Its protagonist
is **Nix, a lantern moth** with six feet, antennae, folding wings and a glowing
abdomen. Hold jump while descending to glide. Movement, camera orbit, running,
keyboard/controller/touch controls and a portable HUD build on the first game.

Its art uses sixteen 16x16 palette textures with authored grass tufts, ceramic
seams, moonstone veins, leaf patterns and ice facets. Each biome pairs its
walking surface with a matching lower cliff material. Code-native block models
add patterned ivory wings, reflective eyes and a lantern abdomen to Nix, with
alternating walking feet and a spread-wing glide pose. Lantern cages, branching
crystals, layered trees and segmented boss armor share the same palette style;
the bosses expose bright cyan cores during recovery. Models contain at most 37
boxes and continue to use the CPU renderer.

All seven destinations now mix broad landing areas, slim ledges, elongated
islands and connected shelves, with tapered undersides on larger islands.
Two bonus stepping stones in each world form an optional three-seed detour.
The campaign contains 45 squashable creatures: slow reed grubs, faster ember
crabs and crystal hoppers with a periodic jump. Patrol endpoints stay on solid
ground, with room to land before engaging. Descend onto a creature to flatten
it and bounce; holding jump gives a higher bounce. Side contact costs a heart
and returns Nix to the current checkpoint. Flattened creatures become harmless
immediately and disappear after a short delay. A per-attempt HUD counter tracks
stomps; defeated creatures stay defeated through checkpoint respawns and reset
when entering a destination again. Boss arenas retain their dedicated encounters.

The 3D **Lantern Atlas** connects seven authored destinations, unlocked in order:

| Destination | Challenge |
| --- | --- |
| Reedwake Reach | Eight reed islands, first flights, a beacon checkpoint and an extended southern ascent. |
| The Cinderworks | Six furnace platforms, a longer approach and **Kilnback**, a charging ceramic beetle. |
| Moonglass Tide | Eight crystal islands winding north, east and south, with a high eastern summit. |
| Sunken Canopy | Eight treetop islands, hanging lantern groves and broad glide crossings. |
| Aurora Causeway | Nine icy switchbacks climbing to the highest lantern in the campaign. |
| Emberglass Relay | Eight alternating furnace/glass islands around a winding relay route. |
| The Storm Roost | A seven-island final ascent and **the Tempest Regent**, a mechanical storm owl. |

Select with 1-7, arrows, N/V, controller D-pad or destination buttons; Enter
or controller Back/View enters. In a level, WASD/arrows move, Space/controller A
jumps and glides, Shift/controller X runs, Q/E/right stick/shoulders orbit,
and R centers the camera. Touch has MOVE, FLY, RUN and camera buttons.
Escape exits fullscreen, including CSS fallback fullscreen in restricted embeds
and when focus stays on a toolbar button; it also releases the game's mouse lock.
**P pauses; B or Return to atlas leaves the attempt from Pause.** Returning to
the atlas resets the current attempt. Four hearts and amber seeds belong to
the attempt; restored lanterns and best seed counts from completed destinations
persist with the separate `skybound-2` save key. Completed stages remain
replayable, including after the ending. The four original levels have longer
approaches or exits, and level volumes now span 48 x 40 x 20 tiles. Each new
destination has its own layout, material, sky, props, seed trail, checkpoint
and variation of Nix's theme.

**Existing four-level saves migrate automatically:** the old Storm Roost clear
and best score move to slot seven, while the first three slots stay intact.
Players who finished the original campaign can enter all three new destinations;
players who had unlocked the old finale continue at Sunken Canopy. Completed
lanterns and best scores are preserved, and the atlas selects the first available
uncleared destination. Browser storage restrictions fall back
to session saves; native hosts use the existing game save directory.

Kilnback marks a target, charges to that locked position, then opens its blue
core. Dodge the charge and land on the open core from above three times.
The Regent telegraphs an expanding red ground wave; jump or glide over it,
then stomp its lowered crown during recovery, four times. Both have an armored
phase, a distinct recovery model, stagger protection and faster late attacks.
Boss cameras widen and frame both combatants. Beacons refill hearts, and boss
arenas provide a nearby checkpoint. Falling/contact costs a heart; defeat
retries the selected stage while preserving campaign progress.

```sh
cargo build --bin vectrune
target/debug/vectrune examples/games/pixel-3d/skybound_2/skybound_2.rune -o html > skybound-2.html
target/debug/vectrune test examples/games/pixel-3d/skybound_2 --type logic
python3 tests/browser/skybound_2.py
```

The browser regression traverses the entire campaign and defeats both bosses
with movement/jump inputs, without changing player positions or progress.
It also samples actual synthesized audio, reloads campaign saves, and checks
keyboard, controller and touch glide. `tests/skybound_2_app.rs` compiles the
score and renders each destination in QuickJS without opening a window.

### Reusable music sections and arrangements

The sequel's ten original arrangements share Nix's rising-fifth leitmotif:
an atlas theme, seven exploration scores, and two faster boss variations.
Brass leads, string harmony, plucked arpeggios and bells use the same synth in
browser and native hosts, with no downloaded audio. The shared music engine
now supports reusable named sections and ordered/repeated song forms:

```rune
@Music/flight
tempo = 128
time_signature = 4/4
loop = true
volume = 0.1
instruments = {"lead":"brass","harmony":"strings","bells":"bell"}
sections = {
    "verse":{"bars":1,"lead":"D5:4 A4:4 B4:4 D5:4","harmony":"[D4,F#4,A4]:1"},
    "chorus":{"bars":2,"lead":"A5:1 D5:1","bells":"D6:1 A5:1"},
    "bridge":{"bars":1,"harmony":"[G4,B4,D5]:1"}
}
arrangement = ["verse",{"section":"chorus","repeat":2},{"section":"bridge","repeat":2},"chorus"]
```

Each section declares integer `bars` (1-64) and channel-to-note-string fields;
channel names are arbitrary, with `lead`, `bass` and `drums` retaining their
defaults. Short or absent channels are padded with rests so all section
boundaries align. Phrases exceeding their section duration fail during runtime
registration, before playback. Compiler checks reject missing names, invalid
repeats or metadata, unknown instruments and ambiguous forms. Repeats accept
integers 1-16; there may be 1-32 sections, 1-128 cues and at most 512 expanded
bars, in `4/4` or `3/4`. Section channels accept up to 16 tracks per section.
Use either legacy top-level `lead`/`bass`/`drums`/custom tracks and `bars`, or
`sections` plus `arrangement`; put all arranged note content inside sections.

`instruments` maps channels to `square`, `sine`, `triangle`, `bass`, `sawtooth`,
`synth`, `pluck`, `drums`, or the new `brass`, `strings`, and `bell` voices.
It also works on legacy songs. Arrangements expand once at registration and
share the existing hardware-clock scheduler, pause, resume, mute and looping.
`loop = true` repeats the complete arrangement. Non-looping scores let the
final note finish before stopping. Existing songs retain their syntax and
instrument defaults.

Songs can also declare sound effects directly in the score via `effects` (or shorthand top-level keys like `reverb = ...` and `delay = ...`) and `track_effects`:

```rune
@Music/cyber_nexus
tempo = 144
instruments = {"lead":"sawtooth","arp":"square","harmony":"strings","bass":"triangle","drums":"drums"}
effects = {
    "reverb": {"decay": 2.0, "wet": 0.25, "pre_delay": 0.01, "filter": 3500},
    "delay": {"time": 0.25, "feedback": 0.35, "wet": 0.22, "damping": 2800},
    "filter": {"type": "lowpass", "cutoff": 5500, "q": 1.2},
    "crush": {"bits": 8, "drive": 0.2},
    "chorus": {"rate": 1.2, "depth": 0.0025, "wet": 0.28}
}
track_effects = {
    "lead": {"reverb": 0.35, "delay": 0.3},
    "arp": {"delay": 0.45, "reverb": 0.25},
    "bass": {"reverb": 0, "delay": 0}
}
```

- **Reverb**: Convolution-based algorithmic stereo impulse response. Controls decay length (`decay`, seconds), wet mix (`wet`, 0.0-1.0), pre-delay (`pre_delay`, seconds), optional `reverse` swell envelope, and high-frequency damping (`filter`, Hz).
- **Delay**: Feedback echo network with lowpass damping. Controls delay time (`time`, seconds or beat divisions), feedback gain (`feedback`, 0.0-0.92), wet mix (`wet`, 0.0-1.0), and warmth damping (`damping` or `filter`, Hz).
- **Master Filter**: Bus-level filter. Supports `lowpass`, `highpass`, `bandpass`, or `notch` with frequency (`cutoff`, Hz) and resonance (`q`).
- **Bitcrush / Lo-Fi Drive**: Wave-shaped bit depth reduction (`bits`, e.g. 4, 8, 12, 16) and soft overdrive saturation (`drive`, 0.0-1.0) for authentic retro DAC crunch.
- **Chorus**: Stereo delay modulation with LFO rate (`rate`, Hz), depth (`depth`, seconds), and wet mix (`wet`, 0.0-1.0).
- **Per-Channel Sends (`track_effects`)**: Route individual tracks into reverb, delay, or chorus. By default, melodic channels send full signal, while low-end channels (`bass` and kick drum) bypass delay to keep mixes punchy and uncluttered. See `runtime/rune-web/src/audio.ts`.

## Camera movement performance (v0.3.5)

The shared JavaScript block-model renderer now rejects boxes wholly behind the
camera near plane before scanning pixels. Previously any behind-camera corner
selected conservative full-screen bounds, including when **all eight corners**
were behind the camera. Camera orbit could consequently trigger a full-frame
ray/box scan for every hidden model block. Boxes crossing the near plane and
views from inside models keep their conservative rendering.

Homogeneous side, top and bottom frustum tests also reject boxes entirely
outside the view, including off-screen boxes that cross the near plane. This
avoids unnecessary full-frame scans for nearby scenery during camera orbit.

Model rays use scalar components instead of temporary arrays per pixel, and
face colors are shaded once per block. Terrain rendering reuses a scratch hit
record, while gameplay targeting continues to return independent hit objects.
Voxel traversal advances a flattened cell index along with its x/y/z position
instead of recalculating the index at every cell. These changes apply to browser
and shared QuickJS rendering, including the original Skybound and voxel games.
They preserve resolution, simulation timing and model/terrain depth semantics.

`tests/browser/pixel3d_performance.py` measures 80 CPU render calls around each
of three 40-angle camera orbits in Skybound 2. Its reports contain median, p95,
worst-case timings, optional Chromium CPU samples and sampled color/depth
buffer hashes. Compare exports of the same game on the same browser/machine:

```sh
python3 tests/browser/pixel3d_performance.py --html before.html --output before.json --profile
python3 tests/browser/pixel3d_performance.py --html after.html --output after.json --profile --compare before.json
```

Local headless Chromium measurements at 432x270, with CPU profiling enabled:

| Orbit | Median before / after | p95 before / after |
| --- | --- | --- |
| Reedwake start | 37.9 / 25.4 ms | 108.7 / 30.1 ms |
| Canopy trees | 69.6 / 26.5 ms | 151.7 / 32.5 ms |
| Storm arena | 35.2 / 25.2 ms | 121.0 / 34.5 ms |

All 24 sampled color/depth hash pairs matched. These are renderer measurements,
excluding simulation and browser presentation, and are reports rather than CI
timing thresholds. Regression tests check behind-camera geometry access counts,
near-plane/inside-model visibility, DDA traversal in both directions, and hit
record ownership. After these changes, voxel traversal is the dominant sampled
cost.

### Empty-space acceleration and contiguous terrain writes

A second CPU pass adds a 4x4x4 occupancy grid for sparse voxel worlds. Coarse
traversal rejects empty rays and advances toward the first potentially occupied
chunk; fine DDA still resolves the final voxel, face and depth. Near-coincident
chunk boundaries conservatively use fine traversal. Prefix clock increments
retain the original floating-point additions so sampled depth buffers remain
bit-exact, including edge and corner hits.

Occupancy originally rebuilt each rendered frame; the incremental snapshot
validation described below now updates affected chunks while still detecting
mining, `voxel_fill`, direct cell edits, cell-array replacement and resized volumes.
Dense volumes retain regular DDA. Terrain color/depth
buffers are written in row order, and below-horizon sky pixels use the exact
opaque horizon color without cloud noise or longitude calculations.

Fresh local Chromium measurements at 432x270, without CPU profiling:

| Orbit | Median before / after | p95 before / after |
| --- | --- | --- |
| Reedwake start | 24.6 / 16.0 ms | 29.3 / 21.4 ms |
| Canopy trees | 26.1 / 15.8 ms | 31.0 / 21.2 ms |
| Storm arena | 25.1 / 14.8 ms | 34.3 / 20.7 ms |

The same 24 sampled color/depth hash pairs matched. Seeded traversal tests
compare accelerated and ordinary hits exactly across 12,000 rays, non-aligned
volumes, both directions, tied boundaries and very small direction components.
Geometry-read tests verify that empty regions are skipped without unstable
wall-clock assertions. These remain CPU renderers in browser and QuickJS.
This CPU optimization pass introduces no GPU dependency. The optional browser
GPU lighting path described under browser presentation retains explicit CPU
fallback for unavailable adapters, setup/frame failures and context loss.

### Shared camera rays and exact voxel crossings

Starfall's starting-platform descent exposed CPU terrain costs while the camera
tracks downward. Unpitched voxel cameras now share horizontal ray components
and reciprocals by screen column, and vertical components by row. Each renderer
owns bounded typed-array caches keyed by its depth buffer; rotation, FOV and
resolution changes rebuild the appropriate data. Pitched cameras keep the
general ray calculation path.

Empty-space traversal can also reuse per-axis voxel-boundary crossing tables.
The tables use the same repeated additions as ordinary DDA, preserving floating
point depth values. An estimated crossing index is corrected against those exact
values before resuming fine traversal. Only axes whose camera position or ray
configuration changed need their tables rebuilt. Coarse and fine traversal check
volume exit on the stepped axis. Terrain snapshots detect edits on validation,
so direct cell edits, mining and fills remain visible; these ray caches
contain ray geometry rather than terrain. At Starfall's 432x270 resolution the
ray and crossing tables use about 572 KiB for its station world.

Local headless Chromium measurements at 432x270, comparing the same Starfall
content before/after this pass (CPU rendering only, excluding browser presentation):

| Scene | Median before / after | p95 before / after |
| --- | --- | --- |
| Starting-platform descent | 20.5 / 18.0 ms | 22.8 / 20.5 ms |
| Cargo | 21.8 / 19.0 ms | 22.3 / 19.2 ms |
| Hydroponics | 26.4 / 19.0 ms | 26.6 / 19.3 ms |
| Gravity Foundry | 24.9 / 20.0 ms | 25.2 / 20.2 ms |
| Crypt Warden | 26.1 / 19.8 ms | 26.4 / 20.0 ms |
| Heavy explosion | 26.1 / 19.6 ms | 26.2 / 19.8 ms |
| Rotating station camera | 16.9 / 15.4 ms | 21.0 / 19.8 ms |

All 63 sampled Starfall color/depth hash pairs matched. A separate Skybound 2
pitched-camera orbit comparison retained all 24 sampled pairs, with timings
within a few percent of baseline. These measurements describe local rendering
cost, not guaranteed end-to-end frame rates or CI timing thresholds. The heavier
descent samples remain above the 16.7 ms budget for 60 FPS.

```sh
python3 tests/browser/starfall_performance.py --html before.html --output before.json
python3 tests/browser/starfall_performance.py --html after.html --output after.json --compare before.json
```

The benchmark includes a simulated dock descent, static sector/combat views,
and a rotating camera. Regression tests compare cached depths directly against
scalar rays across camera movement and world-dimension changes, check cache
refresh after pitch/FOV/viewport changes, and retain the existing boundary-ray,
mining and terrain-edit coverage. Full Starfall browser and shared QuickJS
campaign checks exercise the optimized renderer.

### Incremental terrain metadata, expression scopes and presentation reuse

Legacy flat-array voxel validation retains a per-world typed snapshot and per-chunk population
counts. It scans cell values to detect arbitrary writes, including writes through
an alias captured before validation, but validates changed IDs and updates only
affected chunks. Material-count changes revalidate IDs; dimension changes rebuild
the snapshot. Invalid data discards its partial snapshot. This retains direct
array-write compatibility without a Proxy on every ray/voxel access. A rendered
engine frame consumes the metadata from its immediately preceding validation,
avoiding a second full terrain scan. Standalone renderer calls still inspect
their world, and mining/fill/read APIs retain validation.

Synchronous pixel-3d actions copy only potentially referenced names when building
an expression scope. The bounded lexical-name cache preserves snapshot values
and local > derived > state precedence. Games with helpers keep complete scopes,
because a helper may implicitly read caller locals. Regular web apps retain the
existing full-scope behavior. Tests cover scope shadowing, snapshot values and
helper fallback.

Browser and shared-renderer desktop hosts use `frameIfChanged()` to reuse the
framebuffer between simulation updates. Ticks, actions, start/restart and pause
changes invalidate presentation. Audio pumping, controls and host UI keep running.
Public `frame()` still always renders; tooling that directly edits state outside
an action/tick can call `invalidateFrame()` to request host presentation. This
keeps the original simulation cadence and animation steps while avoiding duplicate
CPU rasterization and browser framebuffer uploads.

In a local paired Chromium sample with identical Starfall content, median descent
simulation time fell from 4.3 to 1.1 ms, with p95 from 5.8 to 1.5 ms. Median render
time was approximately unchanged at 18.7 versus 18.6 ms; these changes primarily
reduce simulation and redundant-frame work. All 63 sampled color/depth pairs
matched. Game additions are measured separately from this engine-only comparison.
The full browser campaign, shared QuickJS campaign and desktop-feature compile
also cover the expanded game.

## Textured floors and ceilings

`@Map floor` and `ceiling` accept an opaque `"#RRGGBB"` color or an existing
`@Texture` name. Textures repeat once per world tile and are perspective-cast
on horizontal planes. Unknown names are compile errors, not color fallbacks.
Textures use the existing power-of-two square sizes: 8 through 256 pixels.

```rune
@Map/crypt
spawn = {"x":1.5,"y":1.5,"angle":0}
floor = stone/floor
ceiling = stone/ceiling
legend = {"#":{"wall":"stone/wall"},".":{}}
grid:
    "####"
    "#..#"
    "#..#"
    "####"
```

Define those three textures with a palette, size, and pixel rows before using
this snippet. Floors and ceilings remain visual planes, not additional
collision geometry; walls still determine movement and visibility.

### Compact texture rows

`@Texture pixels:` accepts existing quoted literal rows and lossless compressed
row objects. This is **source compression**: the compiler expands them into
the same packed pixel arrays used by browser and native renderers. Exported
asset size and runtime texture memory are not compressed, and no decompression
occurs per frame. Sprites still use their existing literal row format.

```rune
@Palette/stone
colors = {"k":"#161620","s":"#514958","l":"#786b75"}

@Texture/brick
palette = stone
size = [16,16]
patterns = {"mortar":"k*16","edge":"k l*14 k","stone":"k l s*12 l k"}
pixels:
    {"pattern":"mortar"}
    {"pattern":"edge"}
    {"pattern":"stone","repeat":5}
    {"pattern":"mortar"}
    {"runs":"k*16"}
    {"row":"kllllllllllllllk"}
    {"pattern":"stone","repeat":5}
    {"pattern":"mortar"}
```

`patterns` is an optional dictionary of texture-local names to run strings.
Run strings contain whitespace-separated palette symbols; `s*12` repeats
`s` twelve times, and `s` alone means one pixel. Counts must be positive
integers. To repeat a row vertically, set `repeat` (defaults to one). A row
object must contain **exactly one** of `pattern` (dictionary name), `runs`
(inline run string), or `row` (literal ASCII pixels), plus optional `repeat`.
Literal quoted rows can be freely mixed with these objects.

Every expanded row must exactly match the declared width, and total expanded
rows must exactly match the height. Repeats must be integers from one through
the declared height. Unknown patterns, invalid symbols/counts, unknown object
properties, and dimensions that underflow/overflow are compile errors.
There is no nesting or recursive pattern expansion. Symbols `*` and whitespace
can be used only in literal rows, not run strings.

Rune Crypt wall textures use seven distinct
designs: stone brick, fluted pillars, moss-covered brick, cracked stone,
ossuary skull niches, rune panels, and gold/cyan rune seals. Map legends select
themed textures without changing walkable geometry; multiple wall types appear
in every layout. Six wall designs are 32x32; fluted pillars are 64x64 with
carved bands, chips and cracks. Floors and ceilings are 32x32, including
stone slabs, moss, inset ceiling ribs and glowing rune patterns.
See [the compact texture assets](../../examples/games/pixel-3d/rune_crypt/assets.rune) and
[authored map variety](../../examples/games/pixel-3d/rune_crypt/maps.rune).

## Dynamically generated skies

Use `sky` instead of `ceiling` for an outdoor map:

```rune
sky = {"seed":731,"zenith":"#202c55","horizon":"#bd8b83","cloud":"#c0bdcf","speed":0.35}
```

The engine generates a banded gradient and smoothly drifting, seeded pixel
clouds without image assets. Clouds wrap around the full panorama and follow
camera heading rather than floor perspective. The same seed and simulation
time give the same sky in both renderers. Time advances at the game's tick rate,
freezes when paused, and resets on a new run.

`seed` must be an unsigned 32-bit integer. All three colors are required, opaque
hex colors. `speed` is cloud-grid cells per second, defaults to `0.25`, and must
be between `0` (no horizontal drift) and `10`. `sky` and an explicit `ceiling` are mutually
exclusive. Skies are map-wide; per-tile open ceilings and variable-height rooms
are not implemented.

Optional `cloud_wave` and `cloud_glow` each range from `0` (the default) to `1`.
`cloud_wave` slowly displaces the upper cloud pattern even when `speed` is zero;
`cloud_glow` brightens dense upper clouds. Both use simulation time and are
available in browser, desktop and Apple TV rendering. For example:

```rune
sky = {"seed":73,"zenith":"#061e1b","horizon":"#255a42","cloud":"#44785e","speed":0.08,"cloud_wave":0.8,"cloud_glow":0.45}
```

For a floating course, add an opaque `"below"` color to the sky object and
omit `floor`. The sky then extends beneath the horizon with a second gradient
and two cloud layers that drift at different speeds. Models can still appear
below world height zero, as in [Marble Run](../../examples/games/pixel-3d/marble_run/).

## 3D tethers

Add `tethers = ["leash"]` to a gameplay or title `@Scene` to read a tether
from logic state. A path can also name a list of tethers. Each tether lists
two to 32 world-space points, a radius in tiles (.002 to 2), and an RGB
integer color. Set `visible = false` or use null state to hide it.

```rune
leash = {"points":[[2,1,0.9],[3,2,0.5]],"radius":0.04,"color":13292015,"slack":0.2}
```

With two points, `slack` lowers the midpoint by the given number of tiles
(0 to 32). Use three or more points for an authored bend, tow line, or a
whip or swing whose motion is calculated in game logic. The engine draws
rounded segments with world depth, including palette outlines. It does
not solve tension, collisions, or swing physics. CPU and GPU rendering
use the same sampled path. The native desktop host uses the shared CPU
renderer for scenes with tethers. [Dog Walker](dog-walker.md) updates a
leash between the walker's hand and the dog's collar.

## Room height

`@Map ceiling_height = 3` raises the ceiling and wall tops to three world
tiles above the floor. It defaults to `1` and must be numeric, greater than
`0.5` (the default camera eye height), and at most `16`. Fractional heights are
supported. Browser and native renderers project the ceiling texture at its
actual elevation and extend wall textures by repeating vertically, rather
than stretching the stonework. The default camera eye height and x/y collision stay unchanged.
Explicit elevated cameras are described below.

```rune
@Map/vault
floor = rune/floor
ceiling = rune/ceiling
ceiling_height = 3
# Include the normal spawn, legend and grid declarations.
```

For outdoor maps with `sky`, the height sets wall tops without adding a ceiling
plane. Height is uniform across a map; per-tile heights, jumping, climbing,
and height-aware collision are not supported. Models above an indoor ceiling
are clipped against that plane.

Rune Crypt's indoor heights increase with depth: crypt variants `1.5`,
ossuary `2`, approach `2.5`, and vault `3` tiles. The courtyard keeps its
one-tile walls and open sky.

## Block models

`@Model` adds colored block props to the existing scene `things` collection.
Rune Crypt now uses solid 3D models for all world entities: skeletons, wraiths,
the Warden, shards, potions, shrines, chests, tablets, secret caches, the heart,
spikes, projectiles, and combat markers, as well as stairs. The first-person
sword remains a screen-space viewmodel sprite. See
[block-model authoring](../language/pixel-models.md) for the format, rotation,
depth testing, and visual-only collision boundary.

## Reusable presentation and saves

An optional `@Scene presentation` object adds a title bar and status screens.
It needs string fields `title`, `subtitle`, `objective`,
`victory`, `defeat`, and an `instructions` array with at most five strings.
State or derived `hud_text` supplies the top bar; state `message` supplies the bottom notice.
A scene without `ui` or `presentation` draws the game world and any configured
cinematic title. Games can also bind a shell element with `data-pixel-text=message`
to show their own status or result, as Beacon Garden does.

## Structured HUD and accessible shell controls

An optional `ui.map` draws a portable exploration diagram. It contains `current`
(a node ID), `expanded` (boolean), up to 24 nodes and up to 48 links. Nodes have
unique `id`, `label`, normalized `x`/`y` in 0..100, `visited` and `locked` booleans.
Links name `from`/`to` node IDs and may set `shortcut = true` for a dotted cyan
connection. Expanded maps label rooms; compact maps show their state and current
position. `ui.damageDirection` accepts -1, 0 or 1 for left, no cue or right impact.
Both work with the floating HUD. Native scenes using a map select the shared
renderer so the diagram matches browser output, including pause maps.

`@Scene ui = ui` binds a **declared top-level logic state field** to a portable
HUD in both browser and native rendering. It takes precedence over `presentation`.
Refresh the object in actions when resources, status, or nearby interactions
change. [Vect Breach's logic](../../examples/games/pixel-3d/vect_breach/logic.rune) owns its
health and ammo readout, sector briefings, and victory and defeat panels.

```rune
@Logic/game
state:
    ui = {"meters":[{"label":"HEALTH","value":75,"max":100,"color":8312492}],"objective":"CLEAR THE DEPTH","detail":"KNIGHT / LV 1","prompt":"E / USE: CLAIM","notice":"","panel":null}

@Scene/game
logic = game
ui = ui
```

Include normal map, camera, assets, and application declarations to make a
complete game. The HUD object requires `meters`, `objective`, `detail`,
`prompt`, `notice`, and `panel`. Up to three meters accept a string `label`,
finite numeric `value`, positive finite `max`, and integer RGB `color`
(`0` through `16777215`). Bar fill clamps to 0-100%; numbers retain the actual
resource value. `panel` is `null` or
`{"title":"SHRINE","body":"Choose a bonus.","choices":["BLADE","RUNE","GUARD"],"selected":0,"footer":"1 / 2 / 3 SELECT - E CLAIM"}`.
It requires those fields, at most three string choices, and a zero-based
integer selection within the choices (zero for an empty list).
An optional string `heading` adds a centered, three-times-scale title banner
above the panel outside `playing` or while paused. It is ignored during active play. At 320x200,
`heading = "RUNE CRYPT"` fits; longer headings are clipped to the banner width.
Invalid bound state reports an error rather than falling back to another HUD.

**Customization (v0.3.6):** optional `textScale` accepts `1` (default) or `2`.
For example, `ui.textScale = 2` enlarges the bitmap text without changing world
resolution. The larger layout wraps objectives/prompts to two lines, abbreviates
meter labels when necessary (H health, G guardian, I impact in Rune Miners), and
reserves panel space for choices/footer before body text. With three meters it
omits secondary detail to keep the scene visible; put essential turn resources
in a short objective or panel. Keep text concise: overflow still has bounded
line limits. Browser/shared QuickJS and native Rust HUDs support both sizes.
Set `pause_ui.textScale` separately if a pause HUD is bound.
Empty detail/objective/prompt strings remove their unused strips, allowing
game-authored compact/minimal presets without hiding essential meters.

**Floating icon HUD (browser/shared QuickJS):** set `style = "floating"` on the
HUD object to draw directly over the world, with outlined text and pixel icons
instead of opaque background strips or a crosshair. Meter `icon` and `emptyIcon`
fields reference ordinary Rune `@Sprite` assets; the HUD's optional `noticeIcon`
does the same. Sprite palettes own every pixel's color, outline and transparency.
There are no built-in icon names or renderer-owned icon artwork. Unknown sprite
references report an error.

Meters default to `display = "counter"`. Use `display = "pips"` with `icon` and
`emptyIcon` to show up to sixteen full/empty resource icons (wrapping within the meter slot), or `display = "bar"`
for an icon counter with a compact bar. Pips require an integer maximum of 1–8.
Use an empty label and `showValue = false` on a floating bar to display only
its icon and gauge.
The layout uses the actual sprite dimensions and draws at integer scale; small
icons around 8–12 pixels work well. Meter `color` controls bar fill; icon colors
come from their palettes.

For example, Skybound 2's [hud.rune](../../examples/games/pixel-3d/skybound_2/hud.rune) owns its
six HUD sprites and palette. Its [UX logic](../../examples/games/pixel-3d/skybound_2/ux.rune)
selects the resources and display modes:

```rune
{"label":"NIX","icon":"beyond/hud/heart","emptyIcon":"beyond/hud/heart_empty","display":"pips","value":hearts,"max":4,"color":16740754}
```

Edit the Rune sprite's `pixels:` rows to redraw it, or its `@Palette` colors to
recolor it. Import the asset file from the game's entry point as usual. The same
assets work in the normal and pause HUDs, browser exports and shared QuickJS
desktop host. The standalone Rust rasterizer retains the standard meter layout.

The HUD separates resources, detail, objective, notice, and bottom interaction
prompt. Panel bodies and notices word-wrap; `|` introduces a paragraph break.
Panels replace notices but never the objective or prompt. At the example's
320x200 resolution, panel bodies show up to three lines at camp or while paused,
or two during active play; notices show two. Titles, choices, footer, objective, and prompt use
single clipped lines, so keep them concise. Pausing replaces the bottom prompt
with a resume instruction unless the HUD supplies a heading and its own prompt.
HUD panels do not automatically pause the simulation. In browser hosts,
floating HUD grids, slots and panel `choiceActions` can invoke game actions
through canvas clicks or touch taps. Disabled grid items cannot be activated.
Use `"grid":{"layout":"sidebar","columns":1,"items":[...]}` for a right-side
menu with up to ten items; omit `layout` for the existing full-width grid.
Items accept `label`, `sub`, `color`, `disabled`, `action` and optional `args`.
For example, `{"label":"FEED","action":"feed"}` invokes the game's `feed`
action, while `{"label":"FULLSCREEN","action":"host.fullscreen"}` toggles
browser fullscreen. Render a floating HUD slot with an action such as
`toggle_menu` to open the sidebar, as in Glowtide Aquarium. These interactive
HUD controls use shared JavaScript rendering; the legacy Rust HUD does not
implement sidebars or pointer hit regions.

### HUD themes and customizable sidebars

Floating HUDs accept an optional `theme` object. Colors are RGB integers
from 0 to 16777215: `background` (panel and text outline), `surface` (cards
and slots), `selected` (focused card fill), `border`, `text`, `muted`,
`accent` and `focus` (focus ring). `radius` is an integer corner radius
from 0 to 12. Theme colors apply to sidebars, slots and floating HUD
detail/objective/prompt text; they do not recolor authored sprites, meters,
legacy panels, radial wheels or standard grids. Omitted values retain the
renderer defaults. Theme and sidebar rendering select the shared desktop
renderer; the legacy Rust HUD does not implement these options.

Sidebar grids accept `width` (120-640), `rowHeight` (18-64),
`padding` (4-24), `gap` (0-24), and `textScale` (1 or 2) in logical HUD
pixels, independently of the world's render scale. Width and row heights
are fitted to the viewport; label scale falls back to one if a fitted
row is too short. Use a sufficiently tall viewport, such as 640x400, for
eight comfortable 32-pixel rows with double-size labels. `subtitle` adds
a secondary header line. `selected` on an item draws the focus ring.

`dismissAction` names an idempotent game action that closes the menu. It
adds a close button and tap/click-outside dismissal. Taps inside the panel,
including on disabled rows or blank spacing, never dismiss it or activate
the game underneath. `moveAction` receives `-1`/`1` for Up/Down while the
canvas is focused; game logic updates item `selected` flags and should skip
disabled rows. Enter/Space activates the selected enabled item; Escape or
Backspace invokes `dismissAction`. Native browser fullscreen handles Escape
first to leave fullscreen. Game rules and idle earnings continue unless
the game deliberately pauses them. These input behaviors are browser-host
features, not automatic native remote/controller navigation.

Set sidebar `closeOnActivate = true` alongside `dismissAction` to invoke
dismissal before an enabled item action, including `host.fullscreen`.
Navigation and dismissal itself do not trigger a second dismissal. The
default is false; games can keep transactional menus open.

Browser canvases can opt into model selection with
`data-pixel-pick=fish data-pixel-pick-action=inspect_fish`. The first attribute
names an array already declared in `@Scene things`; the second names a game
action receiving the zero-based array index. Selection uses the rendered
model shapes, current camera and scene depth, with an eight-render-pixel
near-miss allowance; invisible or occluded model pixels do not select.
Sprites are not selectable with this binding. HUD menu hits take precedence,
including inert sidebar spacing. Glowtide uses an in-game callout and keyboard
for editable profiles.

### In-game buttons, callouts and on-screen keyboard

These options require `ui.style = "floating"` and use the shared JavaScript
renderer, including desktop rendering. The legacy Rust HUD does not draw
them. Browser mouse/touch activates their canvas hit regions. Desktop keyboard
and standard gamepad input can navigate the keyboard and callout actions;
browser `data-pixel-pick` fish selection is not native pointer picking.

`ui.buttons` accepts up to eight records with `icon` (`menu`, `feed`, `fish`,
`sound`, `flower`, `critter`), `label`, `action`, `anchor` (`top-right` or `bottom-left`),
optional `offset` (0-640 horizontal logical pixels), `size` (24-64, default 30),
`disabled` and `selected`. `host.mute` toggles sound; the sound icon reflects
the engine's mute state. Theme colors and radius style these buttons.
For example, `{"icon":"flower","label":"Floral decorations","action":"open_flower_shop",
"anchor":"bottom-left","offset":76,"size":30}` adds a floral quick button.

`ui.callout` contains `title`, up to six string `lines`, a world-coordinate
`target = {"x":...,"y":...,"z":...}`, optional `width` (140-400, default 240),
up to three `actions = [{"label":"RENAME","action":"open_name_keyboard"}]`,
and optional `dismissAction`. It sits at the upper left below resource labels.
The engine projects its target using the current camera every rendered frame;
keep that target current or bind it directly to a moving fish object.
The connector is hidden behind the camera and clamped at screen edges.
Callout actions support arrows plus Enter/Space; standard controller D-pad
and A select, B dismisses. `dismissAction` also supports Escape/Backspace and
tap-away. Dismissal does not pause the simulation.

The reusable utility lives in
[`on_screen_keyboard.ts`](../../runtime/rune-web/src/pixel3d/on_screen_keyboard.ts).
Add `ui.keyboard` while editing and remove it when finished:

```rune
ui.keyboard = {
    "title":"Name your little friend","value":name_draft,"maxLength":24,
    "submitAction":"rename_fish","cancelAction":"cancel_name_keyboard",
    "width":480,"keyHeight":28,"gap":4,"textScale":2
}
```

`title` and `value` are strings; `maxLength` is 1-128 (UTF-16 code units).
`submitAction` receives `{"name":"edited text"}`; `cancelAction` receives no
arguments. Optional `changeAction` receives the same object after each edit.
The game validates and saves names; the utility never silently commits them.
Drafts survive repeated HUD refreshes with the same `value`; changing the
authored value replaces the draft, and closing/reopening starts a new edit.
`width` accepts 240-640, `keyHeight` 18-48, `gap` 1-12, `textScale` 1 or 2.
Defaults are 480, 28, 4 and 1 respectively. Layout fits the viewport; use
at least 240x180, preferably 640x400 for comfortable labels. The utility
inherits `ui.theme` background, surface, border, selected, text, accent,
focus, muted and rounded-corner radius.

The current layout is English QWERTY, digits, hyphen/apostrophe (APOS, or AP in small layouts), Shift, Space, Delete, Cancel
and Save. Touch/click selects keys; standard gamepads use D-pad or left-stick
direction edges, A selects and B cancels. Release a direction before the next
move. Physical letters/digits/space/apostrophe/hyphen append text and highlight
their matching visible keys while held. Backspace deletes, Enter saves and
Escape cancels. Arrows move virtual focus. It is an append/backspace editor,
not an IME, clipboard or movable-caret text field. Input while editing is
consumed before game shortcuts, so typing M does not mute or Space feed.
The aquarium stays animated and keeps earning unless deliberately paused.

For example, refresh this object from game logic and supply `close_menu`
and `menu_move` actions, as in
[Glowtide's logic](../../examples/games/pixel-3d/idle_aquarium/logic.rune):

```rune
ui = {
    "style":"floating","meters":[],"objective":"","detail":"","prompt":"",
    "notice":"","panel":null,
    "theme":{"background":860723,"surface":1587530,"text":15858679,
        "accent":8185036,"focus":12845032,"radius":7},
    "grid":{"layout":"sidebar","columns":1,"title":"Your lagoon",
        "subtitle":"A little ocean of happy","width":302,"rowHeight":32,
        "padding":12,"gap":5,"textScale":2,
        "dismissAction":"close_menu","moveAction":"menu_move",
        "items":[{"label":"Snack time","sub":"4 pearls / One per living friend",
            "action":"feed","selected":true}]}
}
```

Browser shells can invoke parameterized actions with
`button data-pixel-action=select_choice data-pixel-args="[1]" "Rune"`.
`data-pixel-args` must be a JSON array; it defaults to `[]`. The optional
`data-pixel-text` reads a dotted game-state path as text, `data-pixel-disabled`
reads a boolean path to disable a button, and `data-pixel-selected` reads a
boolean path for `aria-pressed`. `data-pixel-hidden` reads a boolean path for
the element's `hidden` property. Invalid bindings report errors. These bind to
the **game** state, not the shell's separate logic state. Action buttons clear
held inputs and return focus to the canvas without unpausing; only starting a
new run or the explicit pause/resume controls resume play.
The opt-in `data-pixel-menu=true` on a shell menu clears held
inputs on opening/closing and releases pointer lock while visible, so the
mouse can select items. Bind its visibility with `data-pixel-hidden` or
`data-pixel-paused`; the game remains responsible for freezing simulation.
Optional `data-pixel-menu-close=close_menu` invokes that game action when
Escape is pressed with the canvas focused. Closing returns focus to the
canvas; click the scene to recapture mouse look. Menus are not automatic
focus-trapped dialogs.
`data-pixel-confirm="End this run?"` on a `data-pixel-start` button requests
browser confirmation before restarting an active run; it does not affect
starting from camp or programmatic `start()`.

### Context-sensitive touch controls (v0.3.6)

In an `@Controls` touch object, the whole overlay, joystick and individual
buttons can each declare `"visible":"state.path"`. It resolves a **boolean
game-state path**, not an expression or a literal boolean. Missing/nonboolean
values report an error. Omitting it preserves existing controls. The input
compiler validates path syntax; browser hosts resolve it against current
state in both Pixel and Pixel 3D games.

```rune
touch = {
    "visible": "touch_ready",
    "joystick": {"x":"move_x","y":"move_y","visible":"exploring"},
    "buttons": [
        {"id":"mine","input":"mine","label":"MINE","visible":"exploring"},
        {"id":"guard","input":"guard","label":"GUARD","visible":"defending"}
    ]
}
```

Declare/update those boolean state fields in game logic. Hiding an overlay
or control cancels its active pointers and releases held inputs; it does not
silently resume a held joystick/mining input when shown again. This is a
browser touch presentation feature, not a change to native keyboard/gamepads.
Rune Miners uses it for exploration-only movement/mining, turn choices, and
enemy-turn defense, and hides the entire touch overlay while menus are open.

### Pause screens and deliberate start

Optional `@Scene` bindings extend the same portable HUD:

```rune
pause_ui = pause_ui
restart_action = return_to_title
click_to_start = false
```

`pause_ui` must name a declared game-state field with the normal HUD schema.
It replaces `ui` while a playing game is paused; its heading and up to three
body lines render above the bottom prompt in browser and native hosts.
Populate it with current resources and run status when refreshing the normal HUD.
`restart_action` names an existing game action invoked by
`button data-pixel-restart=true "Return to title"`. That action is ignored during
unpaused play; when paused it resumes the host, resets its animation time, and
invokes the action. The action decides what state to reset and keep. A normal
`@Controls` command can name the same action for a keyboard/controller shortcut.
`data-pixel-paused=true` shows a shell element only during paused gameplay;
include `hidden=true` to avoid an initial flash. These shell controls remain
within the fullscreen surface when placed beside its canvas.

`click_to_start = false` makes browser canvas clicks/taps focus-only at menus;
the default preserves legacy click-to-advance behavior. Enter, mapped start
commands and `data-pixel-start` still begin a run. This prevents acquiring focus
from accidentally confirming the default class.

`persistence = {"key":"rune-crypt","state":"legacy"}` saves only that declared
top-level state field, using the existing pixel save implementation. Keys accept
1-64 ASCII letters, digits, hyphens, or underscores. Browser saves use local
storage; native desktop saves use `.vectrune/saves`. Unsupported storage falls
back to session memory. `saveStatus` exposes `saved`, `session`, or `recovered`;
the browser status line reports it. Malformed saves restore declared defaults.
A shell button with `data-pixel-action=train` invokes the game's `train` action.
A shell form with `data-pixel-action` passes one record of named text values
to the action on submit. Neon Circuit uses it for the Super Code field.

### Opt-in batched and dirty-state saves

Source builds support the same optional scheduling fields for Pixel and Pixel-3D
browser/native hosts:

```rune
@Scene/game
persistence = {"key":"my-game","state":"progress","interval_ticks":150,"revision":"save_revision"}

@Logic/game
state:
    progress = {"pearls":0}
    save_revision = 0
    ticks = 0
action tick(input):
    ticks += 1
    if ticks%30==0:
        progress.pearls += 1
        save_revision += 1
action reward(amount):
    progress.pearls += amount
    save_revision += 1
```

`interval_ticks` is an integer from 1 to 3600 and defaults to 1. Only running
simulation ticks count. Without `revision`, snapshots are serialized on every
scheduled flush, with duplicate writes still skipped. With `revision`, the engine
also skips serialization when both the revision and saved root reference are
unchanged. The marker must name a declared top-level state field initialized to
a nonnegative safe integer literal. **Increment it for every saved mutation,
including nested record/array changes.** Markers are explicit, not automatic
mutation detection; JavaScript host edits must increment them too. Keep the marker
outside the saved record so loading or resetting progression does not reuse it.

Initialization/start and explicit host actions flush immediately, independent of
the interval. Pause, browser blur/hidden/page disposal and normal desktop shutdown
also flush. Hosts can call `game.flushSave()` before their own disposal. Invalid
intervals/markers fail explicitly. Existing two-field persistence declarations
keep their every-tick behavior; saves still use the version-1 format and same keys.
Abrupt termination can lose at most one interval of correctly marked idle changes.

### CPU model geometry reuse

The analytic CPU model renderer caches each shared block's local bounds and
center instead of allocating them for every instance/frame. Changes to any
`from`/`size` component invalidate that entry; pose, shape, color, haze and lighting
remain live. Picking uses the same renderer, so depths and hit behavior stay
consistent. This is automatic across CPU browser/native hosts and does not
introduce a GPU dependency or change lighting quality.

## Rune Crypt: tactical dungeon roguelite

Rune Crypt and these engine additions ship in Vectrune 0.3.4.
The teaching site provides [play and source browsing](https://vectrune.com/rune-crypt/)
in English, Spanish and French. The game itself is currently English-only.
Its stable same-origin standalone URL is
`/assets/games/rune-crypt/index.html`, preserving browser saves across site
locale changes. [`teaching_website/build_site.py`](../../teaching_website/build_site.py)
exports the game from `examples/games/pixel-3d/rune_crypt/rune_crypt.rune`; site builds require
0.3.4 or newer so older embedded renderers cannot silently omit engine features.

```sh
vectrune examples/games/pixel-3d/rune_crypt/rune_crypt.rune -o html > rune-crypt.html
vectrune test examples/games/pixel-3d/rune_crypt --type logic
```

Open the exported HTML in a browser. Five depths cross the outdoor courtyard,
one of two crypt layouts, the ossuary, the cursed approach, and the Warden's
vault. Geometry is **authored, not procedurally generated**. Seeded supply
contents and the second-depth layout vary between runs; enemy roles alternate
so every depth includes melee and ranged pressure.

### Title screen and soundtrack

The initial title screen displays a large Rune Crypt logo above class choices
over a static courtyard view, with the weapon hidden. Class selection stays
at camp; canvas clicks/taps only focus the game. Select a class using the
buttons or 1/2/3, then Enter or **Begin a new run** starts gameplay.
The title banner also identifies the game on death and victory menus.

Four original synthesized chiptunes live in
[`sound.rune`](../../examples/games/pixel-3d/rune_crypt/sound.rune): `crypt_title` (84 BPM,
looping title/death theme), `crypt_dungeon` (104 BPM, looping depths 1-4),
`crypt_warden` (132 BPM, looping final-depth boss theme), and `crypt_victory`
(100 BPM, one-shot fanfare). Music switches on state transitions rather than
restarting each frame; restarting a run starts a fresh dungeon loop.
There are no downloaded audio files.

Browser autoplay rules apply: title music waits for a user gesture, such as
selecting a class; beginning a run immediately switches to the dungeon theme.
Native audio starts without that browser gesture requirement. **Sound / M**
mutes music and effects together; Pause suspends music and gameplay, and
Resume continues the score. Declared tracks use the existing shared `@Music`
synthesizer in browser and native hosts.

WASD moves; mouse/arrows turn; click/Space swings; Q casts a single-target rune
bolt; Shift dodges; E interacts. **1 / 2 / 3** select a visible class or reward;
stairs offer two routes (**1 / 2**). Read all effects before confirming with
**E / USE** or the shell's **Confirm choice** button. Camp class selection does
not start a run; **Enter / Begin a new run** does. C remains a cycling fallback;
touch **BUILD** and gamepad X also cycle choices. Gamepad B dodges; the existing
triggers attack/cast and A interacts. Three kills grant a run-local RPG level
with damage and health bonuses. The HUD shows experience, mana, shards and
dodge readiness in labeled bars; the objective includes remaining foes and a
cardinal direction toward the nearest foe. Interaction prompts take precedence
over the progressive movement, sword, rune, and dodge hints. Notices never hide
an interaction; low health adds a healing reminder. Weapon recovery, misses,
and unavailable mana have distinct feedback. Enemies continue moving while
choosing rewards; use Pause if you need time to read.

**P / Pause** displays resources, class, depth, level, kills and relic while
freezing combat and music. **Resume / P** continues the same run.
**Return to title / T** ends the run and returns to class selection, preserving
shards, training and the chosen class. T does nothing during unpaused play.
The browser pause menu also provides accessible resume/restart buttons.

### First-person weapon animation

[`weapon.rune`](../../examples/games/pixel-3d/rune_crypt/weapon.rune) animates 24x24
palette sprites: a shaded steel sword with a gold guard and gloved grip,
a diagonal slash, and a glowing rune cast. Sword attacks animate anticipation,
a lateral sweep and recovery over ten simulation ticks; casting uses a
separate hand/orb animation. Movement bobs the weapon; stopping clears the bob.
Restarts reset animation state. Combat reach, immediate damage and cooldown
rules are unchanged; these animations are visual feedback, not new collision.

### Enemy death animation

Defeated skeletons, wraiths and the Warden leave a visual-only copy of their
normal model in `death_effects`. It sinks slightly for four ticks, then dissolves
into two-pixel fragments, disappearing after 30 simulation ticks (one second).
The effect freezes when paused and clears on changing depth or restarting.
The defeated enemy is immediately untargetable and cannot move or attack;
kill rewards occur once and stairs do not wait for the animation to finish.
The scene behind shows through discarded fragments in browser and native hosts.
See [`combat.rune`](../../examples/games/pixel-3d/rune_crypt/combat.rune) and the
[model dissolve field](../language/pixel-models.md#pixel-dissolve).

### Combat readability

Skeletons telegraph a marked melee strike for 18 ticks (0.6 seconds); moving
away from the marked point avoids it. Wraiths keep their distance and telegraph
an aimed projectile for 24 ticks. The Warden telegraphs for 30 ticks and, below
half health, fires faster three-bolt volleys. Yellow sprites and a sound mark
windup. Enemy models face the player; yellow model variants raise weapons or
casting hands during windup. Skeleton target markers lie on the floor; hit
markers appear above staggered foes. Wraiths hover and shards rotate/bob,
using ordinary instance `angle` and `z` updates (not skeletal animation).
Aim locks when windup begins, not when the projectile fires.

Sword hits interrupt windup and briefly stagger; spells do not. Enemy bolts
travel, expire, and collide with walls. Dodge moves for eight ticks with damage
immunity, respects wall collision, and uses the current movement direction
(backward if stationary). Its cooldown is 60 ticks normally or 40 for Scout.
Damage grants 12 ticks of immunity to prevent multiple simultaneous hits.
Armor reduces each hit, to a minimum of one damage. Diagonal movement is
normalized.

After the courtyard, spike traps repeat a 120-tick cycle: idle for 70, yellow
warning for 30, red/damaging for 20. They can be walked around or dodged.

### Classes, equipment, and exploration

At camp, buttons, 1 / 2 / 3, or C select **Knight** (100 starting HP, two armor), **Arcanist**
(80 HP, stronger runes, eight mana, regeneration every 60 ticks), or **Scout**
(90 HP, faster movement/sword/dodge). Training adds its existing bonuses to
each class. Other classes have six mana and regenerate every 90 ticks.

Each depth offers one shrine blessing: **Blade** (+2 sword damage), **Rune**
(+2 spell bonus, +1 maximum mana and refill), or **Guard** (+25 max HP and heal).
The panel shows every effect; select with 1 / 2 / 3 or C, then E claims.
There is no forced random blessing.

Each depth's chest offers **Fang** (sword cooldown reduced by three ticks),
**Lantern** (mana regeneration period reduced by 30 ticks), or **Aegis**
(two armor). Equipment has one relic slot: replacement removes the old
effect before applying the new one; it cannot stack by reopening a chest.
Equipment and blessings reset between runs, not between depths.

Tablets reveal lore and tactical clues. Gold-flecked cracks hide optional
caches containing three permanent shards and 15 healing. These are searchable
landmarks, not dynamically opened wall passages; each rewards only once per
depth. They are reachable without defeating every foe.

Clear every foe to unseal stairs. Before descending, choose **Sanctuary**
(25 healing) or **Cursed** (no exit healing, next depth's ordinary foes gain
three HP, kills award two shards rather than one). Mana refills on either
route. The five-depth final boss keeps its fixed 42 HP on either route.
The final heart requires all foes defeated and an explicit E press.

Collected shards, training rank, run count, and wins survive death and reload.
At camp (title, death, or victory), R or **Train** spends five shards for one
permanent rank, up to rank ten. Each rank adds ten starting health and one sword
damage. Class selection also persists; older saves receive the default Knight
class without losing existing progress. Run-local levels, shrine bonuses,
relics, enemies, and health reset on a new run. Claiming the heart at depth five
awards five bonus shards.

Sources: [compiler](../../src/apps/pixel3d/mod.rs),
[native renderer](../../src/apps/pixel3d/raster.rs),
[browser renderer](../../runtime/rune-web/src/pixel3d/raycaster.ts),
[sky generator](../../runtime/rune-web/src/pixel3d/sky.ts),
[game](../../examples/games/pixel-3d/rune_crypt/rune_crypt.rune),
[combat](../../examples/games/pixel-3d/rune_crypt/combat.rune),
[exploration and builds](../../examples/games/pixel-3d/rune_crypt/exploration.rune),
[portable HUD](../../runtime/rune-web/src/pixel3d/hud.ts),
[native HUD](../../src/apps/pixel3d/hud.rs),
[UX and choice state](../../examples/games/pixel-3d/rune_crypt/ux.rune),
[logic scenarios](../../examples/games/pixel-3d/rune_crypt/crypt.logic.test.rune),
[browser regressions](../../tests/browser/rune_crypt.py),
[compiler/raster tests](../../tests/pixel3d_app.rs).

## Declarative cameras and cinematic title scenes (v0.3.6)

Vect Breach's [title scene](../../examples/games/pixel-3d/vect_breach/title.rune) demonstrates
an elevated, pitched camera tour of its actual first level, with glowing bitmap
lettering. The game scene opts in with `title_scene = breach_title`; its normal
`camera = player`, briefing, controls, combat and run state are preserved.

```rune
@Perspective/tour_view
fov = 76

@Camera/tour
duration = 24
loop = true
points = [
    {"x":2,"y":2,"height":4,"angle":0,"pitch":-35},
    {"x":6,"y":2,"height":3,"angle":90,"pitch":-25},
    {"x":6,"y":6,"height":4,"angle":180,"pitch":-35},
    {"x":2,"y":6,"height":2,"angle":270,"pitch":-15}
]

@Scene/breach_title
map = e1m1
things = ["enemies", "pickups"]
camera = tour
perspective = tour_view
sky = {"seed":731,"zenith":"#050b1c","horizon":"#25445c","cloud":"#28435a","speed":0.2}
heading = VECT BREACH
subtitle = CYBERNETIC SECTOR INFILTRATION
prompt = PRESS ENTER OR CLICK TO BEGIN MISSION
```

`@Perspective` declares horizontal `fov` in degrees, from 20 through 120;
omitting it preserves 66 degrees. Both game and title scenes can reference it.
A scene's `camera` can reference an `@Camera` track or retain a legacy state
path. Tracks require a positive duration in seconds and 2–128 points containing
finite `x`, `y`, and `angle`. Optional `height` defaults to 0.5 tiles above the
floor (allowed 0.05–256); optional `pitch` defaults to zero, from -85 through
85 degrees. Negative pitch looks down. This height is independent of voxel
camera feet elevation `z`.

In shared-JavaScript voxel scenes, a live camera record can also set
`terrainPose = {"world": terrain, "pivot": [5, 0], "position": [9, 0], "angle": 0}`.
The renderer rotates this visible terrain about X by `angle` degrees around
its local Y/Z `pivot` and places that pivot at the scene Y/Z `position`. The
scene's normal world still provides collision. Set
`backdrop = {"y": 19, "z": 6, "things": background}` on the same camera for a
side-on projection behind terrain and actors. Its optional `x` pins the view
horizontally. Otherwise it follows camera X while keeping its own Y,
elevation and sightline. Give a model instance a
`pitch` in degrees to tilt it around local Y before its horizontal `angle`.
Neon Circuit uses these fields in its
[glass-deck transition](../../examples/games/pixel-3d/neon_circuit/escape.rune).

Tracks use smooth cubic interpolation and shortest-path angles. `loop` defaults
to true and joins the final point back to the first with continuous motion;
false holds the final point after the duration. Cubic paths can overshoot their
points: author routes with clearance from walls and map boundaries. Height and
pitch are clamped to keep the interpolated eye above the floor and pitch within
85 degrees. Tracks are visual cameras; they do not move the player, perform
collision avoidance, or implement third-person following yet.

A title scene activates only for game `status = "title"`. Its independent
presentation clock advances at the app tick rate, freezes when paused, and
resets on reentry. Vect Breach already freezes combat in this state. The title
scene hides the weapon, damage flash, and gameplay HUD; `heading`, `subtitle`
and `prompt` supply its overlay. Enter/click use the existing start/briefing
flow and never wait for the camera path. `things` selects game-state entity
collections, defaulting to the game scene's bindings. A scene-local `sky` uses
the normal map sky schema and opens the roof without changing the gameplay
map. The opaque floor remains in place; wall height comes from the map.

Grid cameras now support true height and pitch: finite-height wall columns
have visible tops, and floors, ceilings, billboards and block models share
per-pixel depth. Open sky permits views above the walls; opaque ceilings still
occlude indoor views. Browser and desktop use the shared JavaScript renderer
for these cameras and title scenes (as voxel worlds do). Ordinary grid games
retain their existing browser/native rendering paths. Desktop titles with a
custom perspective or camera track also use the shared renderer. The standalone
Rust `Rasterizer3D` API retains its fixed-eye camera interface.


## Sparse worlds and nearby actors

Large authored terrain can use `voxel_world(...)`; see
[voxel worlds](voxel-worlds.md) for dimensions, chunk budgets and save format.
`@Scene render_radius = 96` optionally bounds entity rendering around the camera.
Without it, sparse worlds use their `renderDistance`; legacy scenes keep their
existing visibility. Culling includes model bounds and entity scale, so a large
model crossing the radius remains visible.

Real-time game logic can use the shared `entity_group` and `nearby` expressions
in either pixel engine:

```rune
action start:
    enemies = entity_group()
    enemies.push({"x":10,"y":8,"z":3,"visible":true,"model":"game/guard"})
action tick(input):
    for enemy in nearby(enemies, player, 28):
        call update_enemy enemy
```

`entity_group([entities])` returns an array-compatible, owned collection with
persistent 16-unit spatial buckets. It shallow-copies incoming ordinary records;
use the returned records for subsequent mutations. Duplicate records within an
import remain duplicates referencing the same owned entity. Push/pop, splices,
indexed replacements, position/visibility changes and scale changes update or
invalidate the index. Rewrap a JSON-restored array with `entity_group`.

`nearby(collection, origin, radius)` returns visible entities within an inclusive
Euclidean radius, preserving collection order and duplicates. An origin with
`z` uses 3D distance; an origin without `z` uses 2D distance. Coordinates and
radius must be finite, radius nonnegative. Ordinary arrays also work: they are
indexed once per synchronous tick and reused for queries in that tick. Managed
groups retain their index across ticks and are preferred for large populations.
Temporary indexes are released at the end of a synchronous query pass; render
queries outside a pass use a transient index for ordinary arrays.
Their movement journal is bounded and safely rebuilds an index if it falls behind.
Rendering queries declared collections directly, so managed scenery/enemies do
not require a full coordinate scan every frame.

Sleeping is explicit game logic: use a radius with margin beyond the visible
screen, update local actors, and keep campaign state, quest timers and transient
cleanup running. Projectiles should query actors around the projectile rather
than reuse the player activation list. Starfall uses 28 tiles for enemy AI,
24 for pickups, and 2 around each projectile. Waking enemies restart their attack
telegraph to avoid an immediate surprise hit. Skybound, Skybound 2 and Vect Breach
also use local enemy updates. Turn-based games retain their existing turn rules.


`python3 tests/browser/chunks.py` reports browser scaling with identical nearby
terrain at widths 256, 1,024 and 4,096, and nearby actor updates with populations
10,000 and 100,000. It asserts equal color/depth hashes, equal resident chunk
counts and equal active actor counts; timings are diagnostic, not CI thresholds.
On a local Chromium run, these worlds each allocated 48 chunks and rendered the
128 x 80 fixture in about 2 ms. Both actor populations updated 15 local actors.
Starfall's 432 x 270 dock descent simulation median fell from about 1.1 ms to
0.7 ms. Rendering retained exact sampled color/depth output, with modest remaining
lookup overhead (roughly 0.6–1 ms in static views, more during camera rotation).
These measurements describe this fixture and machine, not a frame-rate guarantee.


Gap chevrons have distinct left/right block models so the face stays readable
from the side camera. The western plasma jump points left; greenhouse and
optional-room crossings point right. The jet and root tunnels are 56 tiles long
and 24 tiles high, with seven tiles of clear space over each descending step.
Their guards patrol an open approach bay, have 2 HP, and remain 15 tiles from the
upgrade pedestal. The final chamber has extra landing space and a return portal.


Hydroponics extends to depth 26 to frame its upper canopy and ghost return.
The old dash hole on the low shelf is solid floor. Its new gateway stands on the
z=17 ledge beyond the repair pod; a four-tile rise requires the second jump.
The portal bay has a roof and east bulkhead, with a spacious underpass to the
lower dash approach, keeping jump jets from bypassing the main breach.

## Browser viewport fitting and Starfall touch layout

Each Pixel 3D game sets its default framebuffer size with `@App resolution`.
A browser shell can add `select data-pixel-resolution=true` with option values
such as `"384x240"` and `"768x480"`. Use the app's aspect ratio for each option.
Changing resolution rebuilds the framebuffer and scales the HUD to keep its
on-screen size. The simulation continues at its authored tick rate.

A `select data-pixel-palette=true` can offer `original` and options containing
2 to 16 comma-separated six-digit RGB colors, without `#`, ordered from
dark to light. The renderer maps each finished pixel by brightness to the
selected color ramp. [Marble Run](../../examples/games/pixel-3d/marble_run/shell.rune)
uses both controls.
Add `data-pixel-outline=true` to a palette option to draw depth-based
silhouettes in its darkest color. Marble Run uses it for the Pocket palette.

A browser shell can provide `select data-pixel-lighting=true` with
`standard` and `enhanced` options. The shell's selected option is the
default. Player choices persist per game when browser storage is available.
Enhanced lighting uses CPU rendering by default, with optional browser GPU
lighting when the shell exposes and the player enables `data-pixel-gpu`.
It blurs visible emissive samples at one quarter width and height, then
composites the glow, glass tint, and distance haze before outlines and HUD.
Models opt in with `emissive = "cw"` for opaque palette symbols,
`glass = [16,32]` for a plane centered on the local XY origin in model
units, and `contact_shadow = 0.7` for a ground shadow radius in world
tiles. The effects preserve scene depth and collision.

Marble Run also opts into an experimental WebGL 2 backend with
`input data-pixel-gpu=true`. It draws model geometry and the procedural sky
using cached meshes and shaders, with the shared HUD layered on top. The
geometry path supports scenes built entirely from models over a sky with
`below` set, using Standard lighting without point lights, sprites or weapons.
Other scenes, including Glowtide, use a hybrid path: the CPU still renders
geometry/depth and resolves picking, while WebGL applies point lights, the
two-pass quarter-resolution emissive bloom, contact shadows, glass tint,
distance haze, outlines and final palette. CPU-rendered titles/weapons and
pixel-font HUD are composited at their original resolution and order; the HUD
is not blurred. The GPU lighting path does not interpolate simulation poses.
Side-camera backdrop rendering and its bloom remain CPU work.

Enable **GPU lighting** in
[Glowtide's toolbar](../../examples/games/pixel-3d/idle_aquarium/shell.rune) to try it.
Custom browser shells can use:

```rune
label:
    input type=checkbox data-pixel-gpu=true
    span "GPU lighting"
```

A browser that lacks accelerated WebGL 2 keeps the unchanged CPU renderer.
Setup/frame failures and context loss disable/uncheck the control with a CPU
fallback explanation; the game continues with the selected lighting quality.
Hybrid frames currently support up to 32 eligible contact-shadow planes;
larger scenes fall back rather than drop shadows. GPU mode is opt-in, not a
requirement for any game or for native desktop hosts. No framebuffer readback
is needed during GPU presentation. Geometry remains CPU work, uploads have a
cost, and hardware/browser/load determine whether this path is faster.
`python3 tests/browser/pixel3d_gpu_lighting.py` compares real CPU/GPU frames,
including crowded Glowtide, occluded glow, glass, shadows, palettes, HUD and
resize, and exercises unavailable/context-loss fallbacks. Its software
WebGL fixture is visual/correctness evidence, not a hardware speed claim.

The `data-pixel-fps` readout measures frames drawn by the active backend.
A `select data-pixel-frame-rate=true` can offer `simulation`, `60`, and
`display`. These draw at the simulation rate, cap rendering at 60 FPS, or
draw on every browser animation frame, respectively. The browser and display
still limit the last mode. Simulation always uses the authored tick rate.
At higher render rates the model-only WebGL geometry path interpolates camera and model poses between
simulation ticks, batches copies of each model, and retains the HUD until
it changes.

Sources: `runtime/rune-web/src/pixel3d/gpu_lighting.ts`,
`runtime/rune-web/src/pixel3d/enhanced_lighting.ts`,
`runtime/rune-web/src/pixel3d/raycaster.ts`,
`runtime/rune-web/src/pixel3d/index.ts`.

A Pixel 3D shell can opt a canvas into `data-pixel-fit=viewport`. In fullscreen,
the browser host resizes the render target to the available aspect ratio while
keeping approximately the selected pixel count and preserving the vertical
field of view. Wider phones show more world horizontally, with no cropped HUD
or stretched models. Leaving fullscreen restores the selected resolution, or
the authored resolution if there is no dropdown.
Shell CSS must let the fullscreen canvas fill its surface; canvases without the
attribute keep their existing aspect ratio. This presentation option is in the
current website runtime; it does not change desktop game rules or save data.

Starfall keeps Start inside the fullscreen surface. Its touch stick moves,
aims upward, and ducks; Jump and Fire stay in a compact lower corner. Dash
appears after unlocking it, and Use appears only near an interaction. Pause
opens the map. Fullscreen keeps a small EXIT button visible, including during
the title and story scenes. Portrait fullscreen shows a two-line rotation hint.

Opt-in `data-pixel-touch-padding=14` expands touch targeting by 14 CSS pixels
without enlarging the artwork. The closest visible button wins where buffers
overlap; presses farther away do nothing. This also guards the game surface
against selection, context menus, double-tap and pinch gestures. Page content
outside the game remains scrollable and selectable.

Browser regression checks cover native and fallback fullscreen in the site
iframe, touch-only launch, rotation, contextual actions, near misses, inert
background taps, pinch suppression, a persistent exit, and resolution recovery.

Starfall's hosted standalone game also exports a web app manifest with
`fullscreen` display and a `standalone` fallback, landscape orientation, a
same-origin start URL and an icon. Android browser fullscreen requests
`navigationUI: "hide"`. iPhone Safari cannot grant native fullscreen to the
canvas: use Safari's Hide Toolbar for the current tab, or add the standalone
game to the Home Screen and launch its icon for a browser-bar-free window.
The site explains that iPhone Home Screen apps use a separate save container.
An opt-in `data-pixel-app-fullscreen=true` expands the game at launch when
installed display mode or iOS `navigator.standalone` is detected. It avoids a
gesture-only native request at startup; the visible EXIT control restores the
cabinet and its link back to Vectrune.

Hosted game examples show a loading panel before the iframe downloads and keep
it covered until the runtime reports readiness. Selecting a different game
replaces the previous iframe and starts a fresh loading panel. Pixel and Pixel 3D
hosts signal after drawing the first canvas frame. DOM games signal after their
initial render. The parent validates the same-origin frame and its document
readiness marker before enabling interaction. Source tabs remain available while
loading. The site highlights source code when its file is opened, keeping
highlighting work off the game startup path.
After 30 seconds the localized panel offers Retry, while continuing to wait for
successful initialization. Older cached exports use a compatibility fallback.
`tests/browser/game_loading.py` covers delayed downloads and engine startup,
game-to-game navigation, retry, and cached exports in Chromium and WebKit.

## Floating destination titles

Pixel-3d things can opt into world-anchored pixel-font plaques:

```rune
portals.push({"x":52,"y":6.3,"z":3,"model":"sf/garden_hatch",
              "title":"HYDROPONICS","titleColor":10283741,"visible":true})
```

`title` accepts 1-48 printable ASCII characters. The renderer places it above the
model's highest block, accounting for scale; `titleHeight` overrides that offset
in world units (0-64). `titleColor` is an RGB integer, default mint. Text tracks
camera motion and pitch, clips at the viewport and tests terrain/model depth.
Hidden or fully dissolved things have no plaque. Titles use the shared browser
and QuickJS renderer; they are drawn before the regular HUD and do not alter
geometry depth or collision. Starfall labels every sector door, shortcut, crypt
gateway and return portal with its destination.


## Health containers, extra lives and the Void Curator

A fresh expedition starts at **4 health** and **3 lives**. Rootheart, the Iron
Cantor, the Crypt Warden and the optional Void Curator each award one permanent
health container immediately on defeat, refill the new maximum, and display a
rising container. Each boss reward is unique across deaths, room rebuilds,
game over and reload. The Observatory armor adds two more cells, giving a maximum
of **10** with all four boss containers. Existing saves infer the main-boss
containers from completed sectors; the versioned reward fields are part of the
saved campaign shape, including cells earned before collecting a sector relay.

Four green **1-UP** capsules reward optional exploration, away from the main
route and upgrade pedestals. Claims are tracked per expedition and survive
deaths and area revisits; a new expedition starts with three lives and restores
the capsules. They do not refill health. The dock, crypts and Observatory no
longer supply routine extra lives.

| Area | Extra-life location |
|---|---|
| Containment | x=73, z=11.6, service loft beyond the seal |
| Hydroponics | x=5, z=17.6, upper western canopy shelf |
| Gravity Foundry | x=6, z=17.6, maintenance shelf above the workshop |
| Signal Archive | x=65, z=7.6, far wall shelf beyond the upgrade balcony |

The **Void Curator** is optional: the existing return door beside the armor
remains available, and a retreat portal is available on the chamber floor.
Continuing east drops into a larger chamber with a beacon and a gravity console
before the encounter. The guardian has 16 HP,
a dedicated bar and battle score, a moving iris/shield cycle, a marked starfall
pillar, low star waves to jump and higher bolts to duck. Only its open iris takes
damage. Fatal deaths refill an undefeated Curator and return it to its dormant
phase; defeating it permanently opens the chamber's return portal. Its health
container is awarded once even if the player revisits the room.

## Starfall item discovery

Major pickups and first-time boss health containers pause gameplay for a
five-second discovery sequence. The pilot raises both hands and lifts the
actual item overhead, with gold sparkles and an original fanfare. The HUD names
the item and explains keyboard, controller and touch use. Jump, fire, use or
Enter confirms after the initial 1.2-second lift; held pickup inputs cannot
skip it. Instructions remain visible after play resumes. Enemies, projectiles,
physics and machinery stay frozen during the reveal, and damage is blocked.
Rewards are granted before the animation and saved under the existing campaign
rules. Repairs remain quick, and rare extra lives get sparkles without a pause.

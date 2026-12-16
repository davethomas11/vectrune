# Sprite 2D Engine, Cutscenes and Logic AOT

`type = sprite2d` is a high-fidelity 2D vector/PNG game engine. Sprites are
authored in the compact Rune Vector syntax (or imported PNG atlases), baked once
on a HiDPI Canvas 2D surface, and drawn in batches each frame.

Runnable example: [`examples/games/sprite2d/star_viper/star_viper.rune`](../../examples/games/sprite2d/star_viper/star_viper.rune).

Top-down adventure prototype:
[`The Last Light of Evergreen`](../../examples/games/sprite2d/evergreen/README.md).
It uses vector sprites, collision rectangles, telegraphed sword combat, five
regional lantern-puzzle dungeons, an additional final trial, persistent memory
restoration and three endings.
Run `vectrune examples/games/sprite2d/evergreen/evergreen.rune` and open port 3032.
This is a locally runnable game, not a published teaching-site entry; its source,
assets and exports use the included Games Source-Available License.
Its browser save keeps five restored memories, keepsakes, shared NPC memories,
gold, tools/ammunition, opened/claimed caches and the last ending, but not
room position or combat/puzzle state. Continue and
death return to the village without losing progress. The third ending requires
bringing all five outdoor keepsakes to the corresponding villagers; the final
choice can be left without making a decision.
The example's `scenery.rune` and `sprites.rune` bake gradient-shaded artwork;
`presentation.rune` assembles a Y-ordered sprite layer, directional walking poses,
animated water, foliage, lighting and combat particles. No external assets are
required. The browser regression captures all ten region
scenes with `python3 tests/browser/evergreen.py --screenshot evergreen.png`.
The example now joins five biome chunks, Mirsklight and added far-country
woodlands into one 5760 x 3240
scrolling outdoor world. `overworld.rune` owns chunk assembly, collision-safe
movement, camera following, viewport culling, the small map and dungeon returns.
Outdoor regions and all six dungeon entrances are available from the start.
Regional memories restore independently in any order. Leaving an interior returns beside its actual outdoor entrance;
restoring a memory still returns to the village.
Each outdoor chunk spans 1440 x 1080; original landmarks sit inside expanded
woodland and trail approaches. Its floor samples smooth, bilinear biome color
blends through approximately 560-pixel winding border zones. This also blends
four-region intersections; ground texture is continuous and vegetation mixes
across boundaries. The constant floor is cached independently of restored
landmarks, rivers and the healing tree.
[`dungeons.rune`](../../examples/games/sprite2d/evergreen/dungeons.rune) expands each interior
to three connected chambers across 2880 x 640, with camera following and terrain
culling. The original lantern rules open the gallery seal; both smaller echoes
must rest before the guardian sanctum opens. Regional gallery collision layouts
vary between root gardens, flooded pools, ember machinery and mirrored stonework.
E at the gallery relief reveals a regional story; E at the spring restores up to
two health once per visit, without consuming it at full health. Guardians at half
health use an orange charge warning, a 36-tick rather than 45-tick windup, and
5.2 rather than 4.5 pixel/tick charges. Sword hits retain visual recoil but do not
cancel guardian attacks or restart recovery; smaller echoes still receive their
normal hit stun. Guardian recovery and wall stun remain.
Once all echoes rest, the sanctum return arch lights up and E returns beside the
outdoor entrance without restoring a memory. The altar still restores progression
and returns to the village. The separate final dungeon, the Crown of Remembering,
is open immediately in the far southeast. Its five lanterns
open the gallery after three lights and the sanctum after all five lights and
both smaller echoes. The Crown guardian cycles through the five regional attack
patterns; its altar opens the Keeper scene, then the final choice. The chamber map, seals,
spring use and relief-reading are transient; the saved profile is unchanged.
`village.rune` gives villagers walking/work routines, proximity-aware conversations
and keepsake sharing at their current positions. Six central-tree appearances
derive from `profile.memories`; interacting near the tree refills health.
Sword attacks lock their aim, alternate blade sweeps and use five startup ticks,
eight active ticks and eleven recovery ticks, with a 28-tick cooldown. Each enemy
takes at most one hit per swing; movement slows while attacking and dodge cancels
the swing. `sound.rune` and `region_music.rune` select layered scores for the village,
regional overworld journeys, interiors, guardians, the Crown and endings.
[`voices.rune`](../../examples/games/sprite2d/evergreen/voices.rune) provides modeled
flute and string timbres through the shared [`@Voice` engine](music-voices.md):
harmonic/breath layers, detuned bowed layers, envelopes, filters and delayed
vibrato. Mirsklight uses a separate theme with felt keys and muted plucked
strings. The arrangement progresses from sparse minor-key phrases to a
fuller theme with wooden mallet accents as memories return. Other presets model the bass with rounded sine/triangle layers and a
darkening pluck, and the bell with inharmonic sine partials and independently
decaying overtones. Bass and existing sparkle tracks select these voices without
changing their notes or sends; bass stays dry.
`select_music` uses `music.play(name, 0, fade_seconds)` instead of hard cuts:
two seconds outdoors, 1.2 seconds for dungeon changes and 0.65 seconds when a
guardian theme begins. Initial playback has no fade. Walking switches the
village/outdoor music zone only after crossing 160 pixels beyond its boundary
in either direction; explicit travel resets the zone to its destination.
This avoids theme restarts from boundary jitter while keeping distinct scores.
The existing runtime crossfade retains submitted outgoing notes/effects rather
than continuing the outgoing score's scheduler.
The blade draws at scale 0.55 with a matching trail; combat reach is unchanged.
Evergreen now sorts blade/leaf attachments at their owner's actor depth, rather
than drawing a global equipment overlay. The sword trail is below actors so it
does not cover foreground Pip or scenery. Its title screen and confirmed reset
menu preserve saves until Reset is explicitly selected; T opens the title and
R requests a new game. Villager chatter and shared memories use the same
word-wrapped portrait panel as story chats. Outdoor roads are continuous curved
ribbons with feathered edges and grain, replacing hard polygons and footprints.
Echoes have regional sprite variants. Hit feedback includes temporary brightened
sprites, recoil scaling/rotation, slash/ring/damage-number effects, an impact sound
and a two-tick pause that a ready dodge can interrupt. Defeated sprites fade for
24 ticks (guardians 72) without delaying altar access; player damage adds a directional hurt
pose and screen-edge cue. Music declares reverb, damped delay and chorus buses
with per-channel sends; bass stays dry.
[`dungeon_art.rune`](../../examples/games/sprite2d/evergreen/dungeon_art.rune) adds shaded
masonry, worn paving, beveled pools, copper memory engines, mirror beds, regional
relief pictures and arena mosaics without changing collision footprints.
Six braziers alternate flame sprites and cast colored light; shafts and moonbeams
add depth. Mirror-sanctuary reflections use a separate sprite layer below actors,
with negative vertical scaling and low opacity. The carved spring dims and stops
its animated droplets after use. Opening seals releases 30-tick light/petal
blooms; movement dust lasts 18 ticks and charges draw soft trails. These effects
are transient and do not modify the saved profile.
The browser save key and five memory/keepsake/thread arrays remain compatible.
An optional `final_complete` flag records the new trial; existing saved endings
are recognized as completed on Continue. The five original puzzles retain their
rules, but the ending choice now requires the additional final dungeon.
Regional guardians now have separate silhouettes and telegraphed seed traps,
expanding waves, ember strikes, mirror beams and root sweeps, alongside their
existing charge attacks. Pip has blinking, singing and memory-reaction poses,
fluttering leaf attachments and fading motes. The enlarged village tree has a
lit hollow and hanging seeds; each restoration plays a four-second growth bloom.
Arrival, thresholds, waystones and healing have timed story vignettes. The
Keeper reveal accepts keyboard, gamepad/touch action buttons or a click, and
auto-advances. Each ending has a village epilogue followed by scrolling credits.
See the [Evergreen adventure guide](../examples/evergreen.md).
`items.rune` adds the town shop, healing potions, collected gold and optional bomb-opened caves,
returning/stunning boomerangs and wall-blocked arrows. X uses a tool, Q or the
touch CYCLE button switches owned tools. Player life starts with three faceted
crystals; each unique guardian's collected life-crystal drop adds one permanent
capacity and fully heals, up to nine. Memory restoration heals without increasing
capacity. Independent region-restoration and boss-upgrade flags persist;
Pip temporarily loses light over 120 ticks on defeat and returns on Continue.
`creatures.rune` adds retreating spitters, orbiting wisps and animated guardian
attachments. New horn/choir/marimba/glass models give regional music different
palettes; region changes wait approximately 120 stable ticks before crossfading.
`caves.rune` builds 1440 x 640 rocky interiors with three echoes, a guarded
one-time chest and a west exit to the actual outdoor entrance. They reuse
interior movement/camera behavior, but bypass story dungeons' puzzles, altars
and progression. H/POTION restores four crystals from a purchased bottle;
stock persists. Bow use has an eight-tick draw and refunds a canceled arrow.

```sh
vectrune test examples/games/sprite2d/evergreen/evergreen.test.rune --type logic --timeout 120
python3 tests/browser/evergreen.py
python3 tests/browser/evergreen.py --browser webkit
```

The headless logic timeout covers long simulated walks and the full campaign.
The browser screenshot option also captures all three dungeon chambers, outdoor
entrances, attack phases and all six tree appearances.

The example is formatted with
`vectrune fmt examples/games/sprite2d/evergreen --line-width 100`.
This wraps supported logic expressions and collections, not indivisible text
or compact SVG shape lines. Current `path "M ..."` data remains a single quoted
string; multiline path-command blocks would require parser/asset/formatter
support and are not currently available.

```sh
vectrune check examples/games/sprite2d/star_viper/star_viper.rune
vectrune examples/games/sprite2d/star_viper/star_viper.rune -o html > star_viper.html
```

## Turn-based encounters

[The Chronicles of Eldoria](../../examples/games/sprite2d/eldoria/README.md) is a locally
runnable JRPG prologue. Run `vectrune examples/games/sprite2d/eldoria/eldoria.rune` and
open port 3046. It uses `@Controls` for held movement and command actions,
`onPlayClick` for walk targets and command buttons, and separate Sprite2D
layers for scenery, actors, effects and HUD. Rune logic stages the town
blackout, camera pan, and ferry animation. The tower book and Alder Path
scroll use explicit interaction. The scroll unlocks Ice Chains in the battle
menu. Enemy contact plays two `@Sound`
cues and starts a timed screen wipe. One turn loop drives a playful
training spar, a forest encounter, and a binding duel. The app’s Rune logic
telegraphs the next enemy move, locks commands during animation, and applies
damage on the impact tick. A sprite layer above the actors shows spell glows,
shards, and chain links alongside shape effects. It composes moving sprite parts into directional,
distance-driven walk cycles with planted foot contacts and displays embedded
PNG portraits in the dialogue HUD. Sunskip and Bellcap use vector sprites for
field and battle animations, with separate PNG portrait sprites in the HUD.
The typewriter action plays distinct
`@Sound` cues for each speaking character and skips those cues on instant
reveal. The Shadowed Glen score uses modeled voices and individual chorus,
delay, and reverb sends while keeping its bass dry. The same game logic drives
the standalone HTML export and
`vectrune test examples/games/sprite2d/eldoria/eldoria.test.rune --type logic`.

## Assets

- `defs:` declares named gradients; shapes refer to them by bare name (`fill=hull`, `stroke=ring/10`).
- `shapes:` lists vector primitives; `extends = <parent>` inherits a sprite.
- A raster sprite declares `type = png` and `src = "path/to/image.png"`. The
  path is relative to the Rune file that declares the sprite. The compiler reads
  the image dimensions and embeds the data in the HTML export. Set `origin = [x,y]`
  to anchor the sprite in source pixels, or omit it to use the image center.
  The browser starts image loading in the Sprite2D cache during startup. Small
  overlay sprites, such as Eldoria’s PNG mouth frames, can share the base
  sprite’s draw transform so they do not require another full-frame bitmap.
- An `@Atlas` sprite sheet declares `src` and an optional `cell = [w,h]`.
  Sprites use `atlas = <name>` with `region = [x,y,w,h]` or a zero-based
  `frame = [column,row]` for a sheet with fixed cells. `@Animation` sequences
  named sprites (`group flip=y` is used for the barrel roll).
- A native `starfield` layer needs no sprites.

## Cutscenes

`@Cutscene` declares beats with a speaker, portrait and text. Talking portraits
animate automatically while a line types out, so no lip-sync frames are needed.

## Input

`onKey` and `onClick` hooks feed `@Logic`; the HTML export adds touch controls
for directional movement and action buttons. Define `action onPlayClick(x, y)`
to handle canvas presses during play. It receives logical scene coordinates
for mouse and touch. A transition away from `status = "playing"` clears
held inputs, as when a press opens a menu.
On `status = "map"`, shell touch directions route to the corresponding arrow
key hook, sword to Enter and interact/dodge to E before falling back to starting
the game. This lets selection and cancellation work without accidentally
confirming a highlighted destructive option.

Browser shell buttons can call the scene's logic without custom JavaScript:

```rune
button data-sprite2d-action=show_title "Title"
button data-sprite2d-action=request_reset "New game"
```

The host unlocks audio, invokes the named scene action, clears held inputs,
immediately flushes configured persistence and returns focus to the canvas.
Confirmation belongs in the game action; the attribute itself does not erase
storage. This is a browser shell feature; native games use their canvas menus
and control mappings. Source: `runtime/rune-web/src/sprite2d/index.ts`.

## Logic AOT (Tier 2)

For `rune-web`, `pixel`, `pixel-3d` and `sprite2d`, eligible `@Logic` actions are
compiled to JavaScript at Rust compile time. An action that uses an unsupported
construct falls back to the interpreter on its own, so behavior never changes.
Star Viper simulates about 26× faster (347.7 ms → 13.3 ms for 600 ticks).
Compiled actions preserve shared state for bare assignments that have no local
binding. Other actions can read those values, as Neon Circuit's HUD does with
the weapon wheel built by a separate action.

AOT is on by default. Opt out per app:

```rune
@Logic
aot = disabled
```

Any new `@Logic` statement syntax must either be handled in
`src/apps/rune_web/aot.rs` or be rejected there so it falls back. The test
`aot_matches_interpreted_star_viper_simulation` compares both paths.

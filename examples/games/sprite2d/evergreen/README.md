# The Last Light of Evergreen

An original top-down Sprite2D action-adventure prototype based on the Evergreen
story: a wanderer, Pip, five forgotten regions, and a guardian afraid to remember.
All sprites are locally authored Rune vector shapes; no external assets are needed.

## Visual presentation

The title opens on a moonlit clearing with layered woods, moving reflections and
fireflies around the Mirsklight tree. Its ink-and-brass frame carries into the in-game
journal. In the village, a timber bridge spans a cracked, stony riverbed that
fills with blue-green water and moving ripples when the valley memory returns.

When you can interact, the journal shows what E or the touch **Interact** button
will do. Nearby puzzle controls get a gold outline. Touch movement
and actions have separate pads below the game, and the control guide lists
keyboard and gamepad bindings.

The game uses shaded, hand-authored vector sprites rather than external pixel
atlases. Larger directional character sprites have alternating walking poses;
the wanderer turns through eight directions and eases between a stride and
breathing at rest. Movement responds immediately, and dodges and attacks face
their committed direction. Sword swings finish with a low sweep, and dodges
land in a crouch that eases into the next step or idle. Trees, stonework,
cottages and enemies use layered shapes and baked gradients.
Willows, reflective pools, scorched trees and crystals distinguish the regions,
and each dungeon guardian has its own regional appearance.
Living root barriers, flooded stonework, ember masonry and reflective pillars
give the dungeons different visual identities. Each now spans three connected
chambers: a puzzle vestibule, a regional memory gallery and a guardian sanctum.
Village building placements and
collision footprints match the revised artwork without hiding arches or villagers.

Scenery, characters and lanterns share a depth-ordered draw list so the wanderer
can pass behind foreground objects. Blade and leaf attachments now share their
owner's draw depth: the blade remains in front of the wanderer, but foreground
Pip can cover it. Sword trails draw below actors instead of over Pip.
Water ripples, foliage sway, floating motes,
marsh mist, warm window light, Pip's glow and lantern halos animate independently.
Sword swings use attack poses, a shaded blade pivoting around the hand, alternating
sweeps and a fading trail. A swing has five startup ticks, eight active ticks and
eleven follow-through/recovery ticks; each enemy can be hit once per swing.
The blade is scaled to 55% of its authored size, with a matching compact trail.
The 28-tick cooldown and reduced movement during a swing give strikes weight.
The two-tick impact pause holds the current swing pose. Aim locks at startup,
and a dodge can cancel the swing even during that pause. Hits release fading
particles and brief camera shake.

Tap sword or dodge just before it becomes available to queue the action for up
to eight ticks. Holding sword still repeats swings. A ready dodge takes priority
over a sword press on the same tick, and the full 12-tick dash keeps sword and
tools locked out. The HUD shows the dodge's 50-tick cooldown refilling.

The outdoor world is one connected **5760 x 4320** map, with smooth camera following
and viewport-culling of terrain and depth-ordered actors. The journal, controls and
small world map stay screen-fixed. Dungeons are entered at actual landmarks in
the world, not selected through village portals. Leaving a dungeon returns beside
its entrance; restoring a memory still returns to the village.
Each region spans 1440 x 1080, with village landmarks and dungeon approaches
surrounded by additional woodland and trails. Ground colors blend through
approximately 560-pixel-wide, gently winding transition zones, including places
where four biomes meet. Ground texture continues across the whole map, and
vegetation mixes across the borders instead of changing at a straight tile edge.
Existing story-landmark collision footprints are unchanged;
optional bomb-opened entrances lead to separate rocky cave interiors.
The south trail and the Crown road both reach Lantern Reach. Cross Reedwater
Causeway to explore its shore, read two new waystones and find the surveyor's
chest, which pays 30 gold once. Look for smaller trails leading to Mossbound
Camp, the Fox Orchard, Stormwatch Ruin and Lanternwreck. Clear each site's
echoes to open its supply cache. Each pays gold once and holds a short note
about the people who used to pass through. The atlas adds a square marker and
the trail when you approach, then records when the cache has been collected.

## Dungeons

Each dungeon is a **2880 x 640** horizontally scrolling interior, with a small
three-chamber map and culled terrain. Each dungeon has a puzzle that opens its gallery seal. Settle both smaller echoes and solve the gallery tool trial to open the
guardian sanctum. Hollow Grove and the Root Cathedral use the boomerang,
the Drowned Temple and Mirror Sanctuary use the bow, and the Ember Fortress and
Crown use bombs. Each trial requires your own tool and ammunition. The gallery
reliefs explain where to find or buy what you need. Hollow Grove's hidden
stairs descend into a root cellar guarded by a snake and two bats. Walk onto
the stairs from the front to descend. Defeat all
three to open the boomerang chest, then climb back to the gallery. The Grove
winds around staggered roots, the Temple skirts long flooded pools, and the
Fortress alternates lanes around machinery. The Mirror Sanctuary threads
between paired screens, the Root Cathedral splits around a root bed, and the
Crown winds through broken stonework. Each guardian sanctum has its own
obstacle placement and room to circle behind the guardian. Approach the carved
relief and press E for a region-specific memory of the people who lived here.

The material pass adds shaded masonry, chipped and mossy paving, beveled pools,
copper-and-iron memory engines, polished mirror beds and engraved arena mosaics.
Each relief has its own picture: forgotten roads, submerged names, the experiment,
the Keeper and Pip, or the final offering. Braziers flicker and cast colored pools
of light; shafts and moonbeams break up the stonework. The mirror sanctuary shows
faint, inverted reflections of the moving wanderer and Pip.

The spring has a carved basin and animated droplets; its water and magical glow
dim when used. Opening root seals releases memory petals and a fading light bloom
for 30 ticks. Walking and dodging leave brief dust puffs, and charging enemies
leave soft trails. These effects are cosmetic; collision footprints and puzzle
timings are unchanged.

The gallery spring restores up to half your light capacity, rounded up, once per
visit. At full health the spring stays available. Guardians charge faster at half
health. Their health bars turn warm orange, their windup
shortens from 45 to 36 ticks, and charge speed increases from 4.5 to 5.2 pixels
per tick. A charge into a wall leaves a longer opening for a counterattack.
Special patterns wait until the guardian finishes its charge and recovery.
The guardian rises to cast, then slumps when the hazards clear.

After every echo rests, press **E** at the sanctum altar to restore the memory.
Each regional memory plays a short illustrated scene, then returns you to
Mirsklight. Press **E**, **Enter**, or tap to continue early. The entrance
remains available for retreat. Springs, relief-reading and seals reset on
re-entry, and permanent memories and keepsakes persist.
The sixth dungeon, **The Crown of Remembering**, is open from the start.
Follow the south trail out of Mirsklight, then head east. After the fifth
regional memory, Pip, the journal and the atlas point toward the Crown.
Match the memory carvings in pairs to reach the final guardian. The Keeper's
conversation and the ending choice happen here.

The Root Cathedral gallery hides a door to the **Chamber of Riz**. Push the
sun and moon stones onto their matching sockets to open the inner seal. A
lever west of the stones resets them. The chest holds the **Necklace of Riz**.
Once you own it, pressing Sword starts a normal slash. Keep holding after the
slash until the charge ring shines, then release for a more powerful spin
that reaches in all directions. Solid cover blocks the spin, and dodging or taking a hit cancels
the charge.

The **Stillwater Vault** opens off the Mirror Sanctuary gallery. The chest on
the near bank holds the **Whip**. Equip it with **4**, cycle to it with **Q**,
or select it in the satchel. Face a distant echo or loose item and press
**X / ITEM** to strike or pull it in. The whip can reel the pond's life
crystal to shore, leaving small ripples behind it. A boomerang can tug life
crystals a short distance before dropping them. In the pond that makes a
splash, and Pip gives a hint.

South of the Moonlit Marsh, follow the track to **Mire Hollow**. Settle the
three echoes around the bog, then use the whip from the bank to pull the
trapped horse free. Press **E** beside it to mount or dismount. Riding moves
about 2.6 times as fast as walking, and combat controls dismount you. Once
rescued, call your horse outdoors with **L**, **D-pad Up**, or **Whistle** on
the touch controls. The rescue is saved.

A purple ward marks enemy-locked chests, doors, and rescue targets. It fades
after their last guard falls. Other seal requirements can still apply.

## Combat, village life and music

Regional encounters mix charging prowlers, retreating seed spitters and orbiting
wisps, with tide, ember, moon and root palettes. Prowlers crouch and lean into
charges, spitters brace and gather a seed, and wisps fold their wings as they
aim. Front, profile, rear and diagonal poses show the direction locked at the
start of each attack. Walls block enemy projectiles. Guardians draw their
orbiting pieces inward as they cast and fling them outward as the attack begins.
Between attacks, enemies turn through intermediate directions and ease into
their strides or wingbeats. They ease back into breathing or hovering when
they stop. Faces, feet and wings use their enemy's regional palette.
Shots snap forward and settle, charges lean into a skid, and guardians' orbiting
pieces settle as they finish casting. Recovery eases back into idle or movement.
Hits briefly brighten and squash the target as it recoils away from the blow,
with a slash, expanding ring, floating damage number and impact sound. A
two-tick impact pause adds weight without delaying a ready dodge. Settled
echoes stop guarding the altar immediately, then drift away from the final
blow and fade in their last facing for 24 ticks (guardians 72). Player damage has
a directional hurt pose and a fading screen-edge cue. Damage values, reach,
invulnerability and the one-hit-per-swing rule remain unchanged.

Five original villagers walk individual routes, pause to work or read, face
you during conversations and offer rotating chatter. They stay still while you
talk, and keepsake sharing uses their current positions. Only Mara and the
Child remain in Mirsklight at the start. People return as memories are
restored, alongside repairs, gardens and decorations. Conversations shift from
loss to hope and then celebration. The central tree heals
through six saved-memory stages: scarred branches, buds, young leaves, a full
canopy, luminous leaves and flowers. Its light and drifting foliage grow with it.
Interact nearby to rest and refill your light.

Layered synth scores distinguish village life, regional trails, dungeons,
guardian battles and the Crown. The village arrangements use two new modeled
voices for felt keys and muted plucked strings.
Tracks continue without restarting when you stay in the same
musical setting; guardian music lasts through the encounter rather than flickering
as you move closer or farther away.
Outdoor theme changes use a two-second crossfade, keeping the outgoing notes
and effects connected while the new theme fades in. Dungeon changes use
1.2 seconds and guardian entrances 0.65 seconds; starting the game has no fade.
The village music zone has a 160-pixel buffer on each side of its borders, so
walking back and forth near a boundary does not repeatedly restart the themes.
Other regional changes wait approximately two seconds in the new region, preventing
rapid switches at biome borders.
Explicit travel and dungeon entrances still select their appropriate music.
The music uses actual reverb, damped delay and gentle chorus effect buses:
shorter/drier effects outdoors and in combat, longer reverberation in dungeons.
Bells receive most of the echo; strings receive chorus. Bass bypasses the sends
to keep the mix clear. The guardian score is quieter and drier so its warning
sounds can come through.

Footfalls follow distance traveled, with soft earth outside and a sharper tap
in dungeons and caves. Dodge, sword and heavy guardian impacts have distinct
attacks. A charge or projectile windup sounds once as the warning begins;
ranged enemies also have a release sound. Each guardian pattern has its own
warning, including when the Crown cycles through them.

Bombs plop on contact and hiss shortly before detonation. Lanterns chime as they
light and fall in pitch when a puzzle resets. Seals open with a low rustle,
healing plays a soft rising figure, and memory rewards use a longer chime.

`voices.rune` models the flute with sine-wave harmonics, a breath-noise envelope
and delayed vibrato. The strings layer three slightly detuned sawtooths with a
soft fundamental, bow noise, a slow onset and a warming lowpass sweep.
The bass combines a rounded sine foundation with soft triangle harmonics and
a brief pluck that darkens after the attack. The bell uses inharmonic sine
partials, a short strike and faster-decaying upper overtones above its ringing
fundamental. Neither adds pitch wobble to the bass or bell.
Browser and native PCM music hosts support the voice engine. The
reverb, delay and chorus effects remain
browser Web Audio effects. See the
[voice language guide](../../../../knowledge/runtime/music-voices.md).

The woods and Heart use brighter reed, quicker strings and plucked harp accents;
the valley adds an original harp/flute/choir arrangement, highlands marimba/horn,
and marsh glass/choir/bell. Dungeons use glass and choir; guardian battles use
a filtered, detuned horn and quicker strings. Mirsklight opens in a sparse minor key on felt keys and muted plucked strings.
The first memory brings back a warmer variation. After the third, wooden
mallets add a pulse, and the fifth brings out the fullest version. The sunny
opening scene introduces the same motif.
The added eastern and southern country includes woodland roads, a moonlit
orchard, readable waystones and the Crown's approach. Roads use continuous
rounded ribbons with five feathered edge bands, subtle worn grain and aligned
chunk connectors, rather than flat rectangles or overlapping footprints.

Pip now blinks, breathes, turns, sings and reacts to memories, with a scarf,
independently fluttering leaves and a fading trail of tiny lights. The larger
village tree has a luminous hollow, hanging seed lanterns and breathing branches.
Every restored root releases a four-second bloom of light, leaves and expanding
rings. A new journey opens on a lively Mirsklight. The Keeper descends,
the river drains, and the wanderer walks through the aftermath to meet Pip
at the dry bridge. The introduction runs about 25 seconds, plays once per
save, and can be skipped with Enter or by moving. Roadside memories use timed
story vignettes.
The Keeper's final scene waits for a confirm or advances
automatically. All three endings have a village epilogue and scrolling credits.
Villager chatter, keepsake replies, and Pip's dungeon greetings use small
speech bubbles above the speaker. Conversations stay non-modal. Villager
bubbles close after five seconds or when you walk away.

See the [expanded adventure guide](../../../../knowledge/examples/evergreen.md)
for the final trial, regional attacks and save compatibility.

The five entrances have distinct root, bell, furnace, mirror and living-tree
silhouettes. Guardians are a branching stag, floating tide bell, cinder engine,
mirror apparition and living root heart. Their additional attacks are warned
before becoming dangerous: seed traps, expanding waves, falling embers,
mirror beams and root sweeps. The Crown guardian cycles through all five patterns
and attacks more often below half health. Ordinary charge and sword-poise rules
remain in place.

```sh
cargo build --bin vectrune
target/debug/vectrune examples/games/sprite2d/evergreen/evergreen.rune
# Open http://localhost:3032
```

Export a standalone browser build:

```sh
target/debug/vectrune examples/games/sprite2d/evergreen/evergreen.rune -o html > evergreen.html
```

Keep the included `LICENSE.txt` beside exported builds. This game, including its
art, music, documentation and builds, uses the **Vectrune Games Source-Available
License**, not the compiler's MIT license. See [LICENSE.txt](LICENSE.txt).

## Play

WASD/arrows move; Space/J swings the sword; E/Z interacts; Shift/K dodges.
X / ITEM uses the equipped exploration tool; 1/2/3 equip bombs/boomerang/bow,
and Q / CYCLE cycles owned tools. Gamepad top face button uses a tool and
left shoulder cycles. H / POTION / right shoulder drinks a healing potion.
Enter begins or continues, P pauses, U mutes, F toggles fullscreen. Touch buttons
and gamepad movement, bottom face button (sword), right face button (interact),
and left face button (dodge) are supported.

Talk to the shopkeeper at **Mirsklight Outfitters**, the striped cart at the
village's south trailhead, for a clue about the lost ruby. Find it in the
surveyor's chest across Reedwater Causeway in Lantern Reach and bring it back
to unlock bomb sales. The bomb kit then costs 12 gold and comes with three bombs.
Refills cost 6 gold for 3 bombs or 8 for 12 arrows. Healing potions cost 10 gold,
restore four crystals and fit five to a satchel; full health does not consume one.
The shop has a larger canopy, roadside sign, cleared approach and SHOP map marker.
Approach and press E; arrows or tapping a catalog row select, the item panel
shows details/ownership, and Enter/sword or BUY purchases. E/Escape leaves;
keys 1–3 quick-buy.
Read the missing blacksmith sign on the south trail or talk to the child in
Mirsklight. The Seed Vault is east of town. Bomb its entrance, defeat the
troll, then free the blacksmith in the east alcove. His forge opens in a
clearing east of the south trail. It
sells a bow with twelve arrows for 28 gold, a mirror shield for 32, and blue
armor for 650 gold. Hold **B**, **SHIELD**, or left-stick click while facing an attack
to reflect incoming shots and counter frontal contact attacks. Reflected shots
kick the shield back with a metallic clang and a bright spark, then track the
shooter with a short glowing trail. They burst into sparks and knock the enemy
back on impact. Blue armor
changes the wanderer’s appearance, lets Pip fire at nearby enemies with a
short cooldown, and extends boomerang throws so they can carry loose gold and
life crystals back to you.
You begin with 12 gold; ordinary echoes drop 4 and guardians 20. Walk near drops
to collect them. Gold and purchased gear/ammunition persist.
Look for the violet diamond at the **Wizard Tower** off the southern road
(3970, 2965). **Pip's Flash** costs 26 gold and damages nearby echoes, stuns
ordinary enemies, and disperses incoming bolts. **Root Ward** costs 34 gold
and absorbs one hit within five seconds. Each spell includes three glowdust
charges, and the wizard sells three more for 8 gold. Carry up to nine charges.
Press **C**, the left trigger, or **Cast** to use a charge. Press **V** or tap a
spell in the satchel to select it. The HUD shows the equipped tool and spell.
Open the satchel with **I**, the right trigger, or the **Satchel** button.
Browse the grid with the arrows or tap an item to see its artwork, use, and
stock. Tools can be equipped with **Equip & Return**. Tapping a spell selects
it. The satchel includes supplies, worn gear, relics, and carried quest items.
Open **Memories** with **G** or tap the tab for an illustrated collection of
restored memories and each dungeon’s progress. Combat pauses while the satchel
is open.

Bombs fuse for 1.3 seconds, deal 3 damage within 96 pixels without friendly fire,
and open naturally fractured stone without a bomb-icon marker. A placed bomb
drops with a soft plop, bounces once and settles. It flashes and ticks faster as
the fuse burns. Detonation adds a brief camera shake, flash, shockwave and
embers. Cracked rock covers the full mouth of a sealed cave. Nearby optional
caves appear in blue on the map. After clearing the rock, walk straight into
the cave from the front to enter. Each
scrolls across 1440 x 640, with rocky obstacles, lanterns,
three guarding enemies and an eastern chest worth 24/36/48 gold. Enemies drop
gold too; each chest pays once. The west exit returns to the actual entrance.
Arrows deal 2 damage and stop at a wall or enemy. Bow use has directional
draw/nock poses, an eight-tick windup, release animation/sound and a flight trail;
dodging before release returns the arrow to the quiver.
The boomerang follows a curved outbound arc with spin afterimages, returns with
a catch pose/sound, deals 1 damage per enemy per throw, stuns ordinary echoes
for one second and uses no ammunition.

Player life starts with **three crystals**, not a bar. Each unique dungeon boss
drops a collectible life crystal that permanently adds one capacity and fully
heals, up to **nine crystals** across all six bosses. The wanderer raises newly
found gear and life crystals overhead as a jingle plays. Life crystals glow,
fly to the HUD, and pop into the new slot. Each upgrade is collected
once; an uncollected upgrade drops again when its boss is defeated on a later
visit. Memory restoration heals but does not increase capacity. On defeat, the
wanderer spins three times and falls to a descending wah-wah-wah cue. Pip
loses light and disperses into motes over two seconds. Continue brings both
characters back at the active restoration stone or Mirsklight with a pillar of light and a rising four-note
cue. The camera zooms in briefly, then eases back as the light fades. Your
crystals refill. Defeat takes a quarter of your gold, rounded up and capped at
30. The defeat screen shows the loss and remaining balance.

The animated title screen appears on launch and reload. Choose Begin / Continue
with Enter, sword or a canvas tap. **Title / T** returns to it without clearing
your saved journey. Continue uses the saved restoration point, or starts in
Mirsklight if you have yet to select one.
**New game / R** opens a confirmation panel with Cancel selected by default.
Choose Reset explicitly to clear memories, keepsakes, shared connections and
endings and begin in the unhealed village. E or Escape cancels without losing
progress; gameplay and story timers freeze while confirming. Only Evergreen's
save is replaced, not other games or browser data.

Head northwest from Mirsklight for the Hollow Grove. Walk the paths between
regions. Dungeon, cave, shop and other landmark markers appear as you approach
them, and discoveries save with the journey. **M** shows or hides the map in the
upper right. Click or tap the minimap, press **N**, use the **Atlas** button,
or click the right stick to open the
full-screen map, where you can select discovered places to see details. Cleared
dungeons have a checkmark on the map and a **Cleared** label at their entrances
and in the atlas list. Gold diamonds mark dungeons with memories still waiting. All outdoor
regions and **all six dungeons are unlocked immediately**, including the Crown.
Restore regional memories in any order; each changes its own region and enables
the matching villager's keepsake sharing. Repeating an altar adds no extra memory.
Solve the room puzzle, clear the vestibule and gallery echoes, then face the
guardian before using the eastern sanctum altar. Yellow or orange rings and lines
telegraph a charge; dodge and attack during the recovery. The third memory
strengthens the sword.

The **Warp Stone** is hidden below the Drowned Temple. Find the stairs in the
vestibule and defeat the echoes in the Sunken Reliquary to claim it. Outdoors,
open the atlas, select a discovered waystone or an activated restoration
stone, and press **Enter** or tap **Warp**. Travel costs no gold and leaves
your active respawn point as selected.

| Northwest | North | Northeast |
|---|---|---|
| Whispering Woods | Sunken Valley | Ashen Highlands |
| Moonlit Marsh | Mirsklight | Evergreen Heart |

The Hollow Grove lies in the northeastern woods; the Drowned Temple in the
southeastern valley; the Ember Fortress in the northeastern highlands; the
Mirror Sanctuary in the southwestern marsh; the Root Cathedral in the eastern
Evergreen Heart. Walk into an entrance from the front to enter. A short
walk-in animation leads into the dungeon.

| Region | Puzzle | Restored memory |
|---|---|---|
| Whispering Woods / Hollow Grove | West, north, east lantern sequence | Forgotten roads; the locked house recognizes you |
| Sunken Valley / Drowned Temple | Turn sluice wheels to swap the north bridge and south causeway, then ring a bell at each water level | River, crossing and abandoned village return |
| Ashen Highlands / Ember Fortress | Pump the furnace and open both steam valves within eight seconds | The human experiment |
| Moonlit Marsh / Mirror Sanctuary | Turn two mirrors to route a beam of light to the eastern receiver | The Keeper's sacrifice |
| Evergreen Heart / Root Cathedral | Push a stone seed onto its socket, with a reset lever to the west | Your connection to Pip's original sacrifice |
| Crown of Remembering | Match the River, Hearth, and Seed carvings across two chambers | The Keeper’s final choice |

In the Drowned Temple, turning a wheel starts a soft water rush. The floating
bridge moves with the tide, and the stone causeway emerges as water drains.
Wait for the water to settle before crossing.

Search the keepsake stone in the southeastern part of **each outdoor region**: interact once to reveal
the keepsake and again to collect it. Bring each keepsake to its corresponding
villager after restoring that region. All five shared memories unlock the third
ending. The final choice supports clicking, keys 1/2/3, or arrows and sword;
E or the canvas's return button goes back to the village without choosing.

Preserve the incomplete world with Pip, restore everything and let Pip go, or
share the burden so both the world and Pip survive. Continue after an ending
allows revisiting the world and choosing again. An early Restore Everything
ending heals the tree and restores every region without awarding uncollected
boss life crystals. Returning to the Crown of Remembering
requires solving its room puzzle and tool trial and settling its echoes again.

Progress autosaves in browser storage: restored memories, keepsakes, shared
memories, collected capacity crystals, final-trial completion, gold, gear,
ammunition, opened and claimed caches, potions, restoration checkpoints and the
last ending. Room position, combat and puzzle state reset when
continuing. Learned spells, tools, collected crystals and memories survive
defeat. Use the same browser origin
to retain saves. The runtime reports unavailable storage rather than guaranteeing
persistence in private browsing.

Approach a restoration stone to refill your light and set where you respawn.
Dungeon stones cover the full walk-in approach, so entering a dungeon sets
its checkpoint. There are also stones beside Mirsklight Outfitters and the Mirsklight Tree. After defeat, press Enter to respawn at your active stone. The last
selected stone glows gold and becomes your starting point when you continue. Activated stones appear on the atlas, which
opens with the current respawn point selected and outlined in gold.

This is a compact, complete playable prototype, not a production-length RPG:
one expanded scrolling world, six three-chamber dungeons, detailed vector
scenery, village routines, original synth arrangements, text storytelling and
three endings and credits. Existing saves retain the same key; the optional
`final_complete` profile flag records the new trial. Older completed endings
are recognized as completed when continuing. Missing economy fields migrate
to the starter purse and unowned tools. Confirmed reset clears gear/economy too.
Tree stages
derive from restored memories. The teaching-site build includes an Evergreen
showcase and a standalone browser build that share save progress on the same origin.

```sh
target/debug/vectrune check examples/games/sprite2d/evergreen/evergreen.rune
target/debug/vectrune test examples/games/sprite2d/evergreen/evergreen.test.rune --type logic --timeout 120
python3 tests/browser/evergreen.py
python3 tests/browser/evergreen.py --browser webkit
# Capture regions, dungeon chambers, outdoor entrances, sword phases and tree stages:
python3 tests/browser/evergreen.py --screenshot evergreen.png
```

The longer timeout accommodates multi-region walking and full-campaign
regressions in the headless logic interpreter, not a delay in browser gameplay.

## Formatting the source

```sh
target/debug/vectrune fmt examples/games/sprite2d/evergreen --line-width 100
target/debug/vectrune fmt examples/games/sprite2d/evergreen --line-width 100 --check
```

The formatter wraps supported collections, calls inside expressions, conditions
and ternary assignments, and checks that the parsed document retains its meaning.
The width is a target: quoted strings and compact SVG shape lines stay intact.
Long SVG path strings currently need to remain on one line; arbitrary source
newlines inside a quoted path or a nested path-command block are not supported.
Do not split one filled contour into separate shapes just to shorten its source:
that can change its fill and stroke.

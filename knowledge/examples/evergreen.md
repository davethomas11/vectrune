# The Last Light of Evergreen

An original Sprite2D adventure. The teaching site builds it at `/evergreen/`
with a standalone browser build at `/assets/games/evergreen/index.html`.
Both views on the same site share saves in that browser. Source, sprites,
music and exports use the included Games Source-Available License.

```sh
cargo build --bin vectrune
target/debug/vectrune examples/games/sprite2d/evergreen/evergreen.rune
# http://localhost:3032
```

## World and presentation

The title screen uses a Rune vector illustration of a moonlit clearing with
animated reflections and fireflies. Its palette carries into the screen-fixed
journal frame. Mirsklight's bridge and riverbed are terrain sprites, with
cracked earth before the valley memory and rippling water after restoration.

The journal previews the action available through E or the **Interact** button.
The preview and action share the same reach and target priority. Available
puzzle controls are highlighted and named when the player comes within reach.
The browser shell groups movement and action buttons into separate touch pads
and provides a collapsible keyboard and gamepad reference.

The connected world is 5760 x 4320. A new southern region, Lantern Reach, links
the village's south trail and the Crown approach. Reedwater Causeway crosses its
river, two new waystones mark the route, and the surveyor's chest awards 30 gold
once. Paths use continuous,
rounded ribbons with five translucent edge bands and subtle worn grain, rather
than overlapping ellipse footprints or hard road rectangles. Core trail ends
align with chunk connectors; eastern/southern trails lead to the waystones and
Crown approach. Floor colors blend across the old and new biome
boundaries. Immutable floor geometry is cached; viewport culling remains active.
Four offshoots lead to Mossbound Camp, the Fox Orchard, Stormwatch Ruin and
Lanternwreck. Each has three regional echoes, a one-time supply cache and a
readable note. The full atlas reveals each trail and its cache status after
discovery. Claimed caches and their notes persist across saves.

The six dungeon layouts give each gallery and guardian sanctum its own layout.
Pools force detours in the Drowned Temple, machinery alternates the approach
through Ember Fortress, and paired screens frame a central passage in Mirror
Sanctuary. A spring and readable relief stay accessible in every gallery.
Each dungeon also has a gallery puzzle. Hollow Grove uses an ordered lantern
sequence. Drowned Temple wheels toggle water height, changing which crossing is
walkable and which bell can ring. A 48-tick transition lifts or lowers the
floating bridge and sweeps the waterline across the stone causeway. A soft
filtered rush plays when a wheel turns. The crossings open once the water
settles. The water level and bells persist when
returning from the Temple’s hidden cellar. Ember Fortress uses two timed steam
valves, Mirror Sanctuary uses a visible two-mirror beam, and Root Cathedral uses
a movable stone seed with a reset lever. The Crown links three pairs of carvings
across its first two chambers. The owned-tool trials still control access to the
sanctums, and restoring the guarded memory ends the dungeon visit.

Mirsklight starts with a sparse minor-key arrangement on felt keys and muted
plucked strings at 80 BPM. The first memory introduces a warmer variation
at 92 BPM. The third adds wooden mallet accents at 100 BPM, and the fifth brings
in the fullest version at 104 BPM. The opening village scene uses the same
motif. Outdoors, the woods and Heart use the sixteen-bar reed, strings and harp melody. The valley uses harp,
flute and choir at 92 BPM, the highlands use marimba, horn and quick strings
at 112 BPM, and the marsh uses glass, choir and bell at 80 BPM. Ordinary
dungeons use glass and choir, and guardians use horn and quicker strings.
Two-second outdoor crossfades and 160-pixel village-zone hysteresis remain;
regional changes wait approximately 120 stable ticks at the new region before
switching. Dungeon changes use 1.2 seconds and guardian starts 0.65 seconds.
The guardian track uses a lower mix level and shorter reverb to leave room for
attack cues. Synthesized effects sit outside the music buses.

Footsteps follow actual travel distance, with separate earth and stone
surfaces and a separate dodge sound. Charges and ranged attacks play a warning
at windup, and projectiles sound on release. Each guardian pattern plays one
distinct warning when its hazards appear, including the Crown's rotations.
Bombs hiss shortly before detonation. Lantern lighting, puzzle resets, opening
seals, healing, and memory rewards have separate cues.

Pip blinks, breathes, turns and reacts to memories, with a scarf, separately
animated leaf attachments and fading motes. The larger central tree has hanging
seed lights and a glowing hollow. Each newly restored memory starts a 240-tick
growth animation with leaves, expanding light and branch motion.
Only Mara and the Child are present at the start, among boarded cottages and
a broken well. Other residents return as the village heals. Restoring a
region also brings its keepsake recipient home, regardless of dungeon order.
Ordinary conversations turn hopeful after the first memory and celebratory
after the fourth. Repaired buildings, gardens, bunting and lanterns appear as
the tree heals.

Villager chatter and keepsake replies appear in word-wrapped bubbles above
the speaker. E talks again, and the bubble closes after five seconds or when
the player walks more than 110 pixels away. The speaker stays still while
talking. Villager speech takes priority over ambient Pip vignettes.

The blade and Pip's leaf wings are attached at their owner's draw depth in the
ordered actor layer. The blade stays in front of the wanderer, but foreground
Pip or scenery can occlude it. The sword trail draws below actors; it no longer
paints over Pip when facing north.

The wanderer has eight directional poses, including front and rear diagonal
walking, dodging, sword, bow and hurt poses.
The north-diagonal poses show the back of the cloak, a partial profile and
offset feet so the facing reads clearly in motion.
Player and villager strides advance with actual movement. Alternate footing
shares a ground anchor across frames. The player turns through intermediate
poses and blends between walking and idle breathing over six ticks. Position,
combat aim and dodge direction use the immediate input. The sword follows its
drawn arc, and impact, bomb and restoration particles spread around their source.
When hit, the wanderer faces the impact and visually recoils away. The hurt
pose eases back into idle or walking without changing the player's position.

New saves begin with Mirsklight on the map. Dungeons, caves, shops,
waystones and other landmarks are recorded as you approach. Discoveries persist
with the save. **M** toggles the top-right minimap. Click or tap the visible
minimap to open the full-screen atlas with trails, names, status and coordinates
for discovered places. Cleared dungeons have checkmarks on the map and a
**Cleared** label at their entrances and in the atlas list. Walk into a dungeon
entrance from the front or approach it diagonally to start a brief entry
animation. A short sidestep at the doorway also works. **N**, the **Atlas**
button and a right-stick click also open the atlas. **U** toggles sound.

The **Warp Stone** is a permanent satchel treasure in the Sunken Reliquary
beneath the Drowned Temple. Walk down the hidden vestibule stairs and clear
the chamber to open its chest. From outdoors, select a discovered waystone
or an activated restoration stone in the atlas and press **Enter**, the
gamepad sword button, or tap **Warp**.
Travel costs no gold and preserves the active restoration checkpoint.
The Warp Stone glows before the wanderer and Pip vanish in a swirl of light.
They reappear beside the selected stone as the arrival chime plays.

Sword and dodge taps are buffered for up to eight ticks. Holding sword repeats
swings. The two-tick impact pause holds the current swing pose, and a ready
dodge can cut through the pause. It cancels the swing and takes priority over a
simultaneous sword press. The sword carries through in a low, extended pose
before easing back into a stride or idle. The wanderer braces at the end of a
dash and rises out of the landing crouch over six ticks. Sword and tool use
stay locked out for the 12 dash ticks and resume during the landing. The HUD meter refills
over the 50-tick dodge cooldown.

## Creatures, light and exploration tools

Outdoor encounters mix charging prowlers, retreating seed spitters and orbiting
wisps. Windups face the locked aim in eight directions with front, profile,
rear and diagonal poses. The pose carries through the charge or shot. Spitters
and wisps aim during a 35-tick warning before firing projectiles that collide
with walls. Enemies use the same directional views as they travel, with step
and wing cycles tied to distance moved. Spitters use the same shell and head
palettes in every direction. Their legs pivot from the shell and stay planted
at rest. Enemies turn through intermediate
directions and ease between walking and idle over six ticks. Grounded enemies
breathe at rest and wisps hover. Attack poses face the locked direction as soon
as windup starts. Shots settle after a forward snap, charges lean through a skid,
and casting guardians settle their orbiting pieces on release. These poses ease
through recovery into idle or movement. Directional faces, feet and wings share their enemy's regional
palette. Guardians also turn toward their cast target and gain
animated antler seeds, bell droplets, forge gears, mirror shards or root/Crown
orbitals; their existing vulnerability and warning rules are unchanged.
Hits recoil away from the impact. On defeat, the body and directional face
drift away from the final blow and fade together. Ordinary echoes dissolve for
24 ticks, guardians for 72.

Player light starts with three filled or empty faceted crystals, rather than a
bar. Each of the six unique guardians drops a life crystal: collecting it adds
one permanent capacity crystal and fully heals. The Stillwater Vault holds one
more life crystal, for a maximum of ten. The wanderer
lifts the crystal overhead with a jingle before it glows, flies to the HUD and
pops into its new slot. Killing a
boss or restoring a memory alone does not expand capacity. Collected upgrades
cannot be earned twice; leaving an uncollected drop lets that boss drop it again
on a later visit. At zero HP, Pip collapses, dims and
disperses into twelve motes over 120 ticks. The wanderer spins through four
directions and falls while a three-note descending cue plays. Continue
restores both the wanderer and Pip at the current restoration stone or in Mirsklight, with a pillar of light,
rising motes and a four-note chime. The camera eases in to 1.12× zoom and returns
to normal as the light fades. Defeat deducts 25% of the current gold
balance, rounded up, capped at 30. The defeat screen shows the amount lost and
the remaining balance.

**Mirsklight Outfitters** at (2153, 2176), at the village's south trailhead, sells tools.
Its larger stall, sign, cleared approach, floating label and gold SHOP map marker
make it visible from the village. The shopkeeper's first conversation points
to a lost ruby in the surveyor's chest across Reedwater Causeway. Returning the
ruby unlocks bomb kits and refills. Saves with a bomb kit keep access, and
reopening an already-looted survey chest can recover the ruby without paying
out gold again. Up/down or tapping a catalog row selects an item; its preview
shows price, description and ownership.
Enter/sword or the BUY button purchases. E, Escape, and LEAVE exit the shop.
Keys 1–3 quick-buy the cart's products. The starter purse contains
12 gold.

| Purchase | Gold | Included |
|---|---|---|
| Bomb kit | 12 | Tool and 3 bombs |
| Bomb refill | 6 | 3 bombs; capacity 20 |
| Arrow refill | 8 | 12 arrows; capacity 99 |
| Healing potion | 10 | Restores up to 4 HP; carry at most 5 |

Owned permanent tools, bowless arrow purchases, insufficient gold and full-pack
bundles are rejected visibly without spending gold. Settled ordinary echoes
drop 4 gold; guardians drop 20. Walk within 28 pixels to collect it.

Read the missing blacksmith sign on the south trail or ask the child in Mirsklight about the abduction. The Seed Vault troll guards the blacksmith east
of town. Bomb the cave entrance, defeat the troll and press **E** at the east
alcove to free him. His forge opens at
(2450, 2240), east of the south trail. Rescue and purchases persist. The forge
sells the bow and twelve arrows (28 gold), the mirror shield (32) and blue
armor (650 gold). Hold **B**, **SHIELD**, or left-stick click to guard a 90-degree
arc in front of the player. The shield kicks back with a metallic clang when
it reflects a frontal shot, and a bright spark marks the bounce. The shot tracks
its shooter with a short glowing trail and bursts into sparks on impact.
Frontal contact attacks can be countered. Blue armor changes all player poses, lets Pip fire at
nearby enemies about every 1.2 seconds, and extends the boomerang's outbound
flight from 28 to 44 ticks. It carries loose drops back to the player.

In play, **X / ITEM / top gamepad face button** uses the selected tool.
**I / Satchel / right trigger** pauses the game and opens the equipment panel.
Browse the grid with the arrows or by tapping an item. The detail pane shows
its enlarged artwork, use, stock, and equipped or selected status. The grid
contains owned tools, learned spells, supplies, armor, relics, and carried
quest items. Tools use **Equip & Return**. Selecting a spell leaves the
satchel open. Press **G** or tap **Memories** to see each dungeon's status and
illustrations for recovered memories.

The **Wizard Tower** (3970, 2965) is marked by a violet diamond on the southern
road. Pip's Flash costs 26 gold and deals one point of damage within 100 pixels,
stuns ordinary echoes, and clears hostile bolts in range. Root Ward costs 34
gold and blocks one hit within five seconds. Each purchase includes three
charges. Refills cost 8 gold for three, with a shared capacity of nine.
**C / Cast / left trigger** spends a charge. **V** or the satchel switches
spells. The HUD shows the equipped tool, selected spell, and charge count.
Known spells, the selected spell and glowdust save with the journey.
**1/2/3** equip bombs/boomerang/bow; **Q / CYCLE / left shoulder** cycles owned tools.
**H / POTION / right shoulder** drinks a potion. Full crystals and an empty
satchel show a message without consuming anything. Potions cannot be used
in menus or after defeat.
Bombs are placed 32 pixels in the facing direction, fuse for 78 ticks, deal
3 damage within 96 pixels and open cracked cache walls in that radius; they do
not hurt the player. Arrows deal 2 damage and stop at the first wall or enemy.
The boomerang deals 1 damage per enemy per throw and stuns ordinary echoes for
60 ticks; its outbound flight bends, leaves fading spin afterimages, turns back
after 28 ticks and returns through walls with a catch pose/sound. Only one
boomerang can be out at a time. Arrows and boomerangs sample movement in three
substeps to avoid skipping narrow collisions.
Bombs drop with a soft plop on contact and bounce once. A soft tick plays with
each flash as the fuse speeds up. The 36-tick explosion adds a flash, shockwave,
smoke and embers, with camera shake over the first 12 ticks of the blast.
Cracks show natural fractured stone,
not a bomb symbol. Bow use locks aim at startup, slows movement and draws/nocks
for 8 ticks before launching; a separate release tail and sound follow.
Dodge cancels a pending draw and refunds its reserved arrow. Travel/Continue
also cancel pending draws; confirming reset clears inventory rather than
refunding into the fresh profile. Sword/tool use do not overlap.

Blue map markers identify three caches once discovered: Seed Vault (2740, 1880; 24 gold),
Ferryman's Cache (2750, 1350; 36 gold), and Eastern Watch (4730, 2430; 48 gold).
Bomb the cracked slab covering the full entrance, then walk into the opening
from the front to enter a 1440 x 640 cave. Each has three regional echoes, rocky obstacles, lanterns
and an eastern chest; settle all three before searching the chest. Enemies
drop ordinary gold in addition to the 24/36/48-gold chest reward. E at the west
opening returns beside the actual outdoor entrance. Cave enemies respawn per
visit; walls remain open and each chest pays once. Old claimed treasure remains
claimed. Caves have no story altar or lantern puzzle and cannot restore memories.
The six story dungeons have tool seals in their galleries. Hollow Grove and
Root Cathedral require a boomerang hit, Drowned Temple and Mirror Sanctuary an
arrow, and Ember Fortress and the Crown a bomb blast. Each trial uses owned gear
and ammunition. The boomerang is in Hollow Grove's root cellar. Walk onto the
hidden stairs from the front, defeat the snake and two bats, and open the chest.
The lid creaks upward and spills golden light as the camera eases closer. The wanderer
raises the boomerang overhead with a jingle, then the camera eases back out.
The chest stays open after saving.
Clear both
smaller echoes to open the sanctum once the tool seal responds.

## Progression

All six dungeons are open from the start, including the Crown. The five regional
dungeons restore their own memories in any order; repeating a restored region
does not add another memory. The starting journal points northwest to Hollow
Grove, whose guardian has the lowest health. Each region's restored flag
controls its world changes and its villager's keepsake sharing. The total
controls tree healing and the third-memory sword improvement. Their
entrances use different silhouettes, and guardians have different models and
additional attacks with animated windups:

| Guardian | Additional pattern | Warning ticks |
|---|---|---|
| Roadless Stag | Three seed traps | 60 |
| Bell Beneath | Expanding ring; dodge through or stay inside | 60 |
| Cinder Engine | Targeted ember strikes | 55 |
| False Sunrise | Two vertical mirror beams | 70 |
| Unshared Heart | Horizontal root sweeps | 65 |

The guardian rises and draws its orbiting pieces inward during casting. Moving
motes gather at the affected spots before the attack erupts. The Mirror
Sanctuary's vertical attack burns with animated blue fire. Guardians finish their
charge and recovery before they can start a special
pattern. They hold their casting stance until the hazards clear, then recover
for 50 ticks above half health or 38 ticks at half health and below. A charge
into a wall leaves a longer opening than a completed charge. Guardians slump as
they recover. The gallery spring restores up to half of the
player's light capacity, rounded up, once per visit. Using it at full light
leaves it available.

A concealed door in the Root Cathedral gallery leads to the Chamber of Riz.
Push its two marked stones onto the matching sockets. The west lever resets
the puzzle. Opening the chest saves the Necklace of Riz to the satchel.
After acquiring it, pressing Sword starts one regular slash. Holding Sword
for 42 ticks after the slash finishes and then releasing performs a spin with
a 148-pixel reach and three damage
(four after the third memory). Each enemy can be hit once per spin, and walls
block it. Dodging or taking a hit cancels the charge.

The Mirror Sanctuary gallery opens onto the Stillwater Vault. Its west-bank
chest holds the Whip. Equip it with 4, Q, or the satchel, then press X to lash
a distant echo or pull a loose item to you. The whip crosses the pond to
retrieve its life crystal, leaving short-lived ripples in the water as it
reels in. Solid walls block the lash. A boomerang tugs life crystals briefly
before dropping them, even with blue armor. Dropping the pond crystal plays a
soft splash and sends up droplets as Pip warns that the crystal is too heavy. Blue armor still lets the boomerang fetch gold.

Mire Hollow, south of the Moonlit Marsh, holds a horse trapped in the bog.
Defeat its three guards and lash the tangled reins from shore with the whip.
The horse pulls to the bank and becomes a permanent mount. Press **E** to hop
into the saddle or swing back to the ground. Both animations finish in about
a sixth of a second while movement responds immediately. Riders move about
2.6 times as fast as they walk and dismount to use
combat controls or enter a dungeon. The horse turns through eight directions
and eases between idle and a gallop with distinct reaching, planting, and
gathering poses. The rider moves and stops as soon as you press or release a
direction. Press **L**, **D-pad Up**, or the
**Whistle** touch button outdoors to call the rescued horse. It gallops
toward the hero and catches up beside them if terrain blocks the route.
The horse waits beside the hero after continuing or returning to the overworld.
The atlas records the rescue once Mire Hollow is discovered.

Purple monster wards mark treasure, rescue targets, and sanctum gates that
are still guarded. The effect fades when the last required echo falls.
A remaining puzzle or tool seal can still block the way.

The Crown of Remembering at (5100, 2700) can be entered before any restoration,
although exploring the regions first improves life capacity and the sword.
After the fifth regional memory, Pip, the journal and the atlas point down the
south trail and east toward the Crown. The entrance still follows normal atlas
discovery. Match the first pair of carvings to open the gallery, then match the
other two pairs, use the tool trial and settle the smaller echoes to open the
sanctum. Its 20-HP guardian cycles all five regional patterns, more often below
half health.

The final altar plays the Keeper reveal, then opens the three ending choices.
Sharing all five keepsakes with villagers still unlocks the third ending.
Choosing Restore Everything at an early Crown visit restores all five regional
memories and the tree, but grants no uncollected boss capacity upgrades.
Returning from the choice makes no decision. Villagers, Pip's dungeon greetings,
and the blacksmith's rescue use compact bubbles above the speaker. Waystones
use timed, non-modal story vignettes. Each regional altar plays a distinct
illustrated memory and returns the player to Mirsklight. The west entrance
allows retreat, and the sanctum uses the altar to finish the dungeon. The
opening shows Mirsklight alive before the Keeper descends and drains the
river. The wanderer approaches the dry bridge and meets Pip in the aftermath.
The roughly 25-second scene is skippable and plays once per save. The Keeper reveal
is modal, advances automatically or with E/sword/click, and freezes combat.
Each ending returns to an animated village epilogue, then scrolling credits.
Continue returns to normal exploration.

## Saves and validation

An animated title screen appears on launch and reload. Begin / Continue, Enter,
the selected action button or a canvas tap starts the journey. During exploration,
Enter leaves the soundtrack playing from its current position. Title / T returns
to the title without clearing permanent progress. Walk up to a restoration
stone to restore health and set your checkpoint. Stones are outside each
dungeon and beside Mirsklight Outfitters and the Mirsklight Tree. Dungeon stones have a
wider radius that covers the walk-in approach. Entering a dungeon automatically
selects its stone. Activated stones stay lit, and the active checkpoint glows
gold. Press Enter on the defeat screen to respawn at the latest chosen stone,
with Mirsklight as the initial spawn.
Activated stones are marked on the atlas. The atlas opens with the current
respawn point selected and marks it with a gold ring.
Dungeon positions and unfinished conversations are not resumed.

New game / R opens a confirmation panel with Cancel selected by default. Choose
Reset explicitly with the canvas button or right arrow followed by Enter/sword.
E or Escape cancels. Opening or canceling the panel preserves progress and
freezes gameplay/story timers; confirming replaces the saved profile, clears
combat/presentation state and begins in the unhealed village. Reset affects only
Evergreen's existing save key, not other games or browser storage.

Save key `last-light-evergreen-v1` is unchanged. Independent `restored[5]` memory
flags and `boss_crystals[6]` collected-upgrade flags persist. Legacy saves without
these flags infer restored regions from the old ordered memory count and credit
their guardians' upgrades, plus the Crown's upgrade for a completed final trial
or saved ending. Existing memories, keepsakes,
threads and endings remain. The optional `final_complete` flag records the new
trial; old saved endings are treated as complete when continuing. Position,
puzzle, hazard and cinematic state are not persisted. Missing tool/economy
fields in old saves migrate to the starter purse, no owned gear/ammunition,
three unopened/unclaimed caches and zero potions. Collected gold, gear,
ammunition, opened caches, claimed treasure and potion stock persist;
projectiles, uncollected drops, explosions and defeat animation do not.
Confirmed reset also resets the economy and gear.

```sh
target/debug/vectrune test examples/games/sprite2d/evergreen/evergreen.test.rune --type logic --timeout 120
python3 tests/browser/evergreen.py
python3 tests/browser/evergreen.py --browser webkit --screenshot evergreen.png
```

Sources: `examples/games/sprite2d/evergreen/adventure.rune`, `adventure_art.rune`,
`overworld.rune`, `world.rune`, `logic.rune`, `presentation.rune`, `sound.rune`,
`voices.rune`, `region_music.rune`, `menus.rune`, `items.rune`, `items_art.rune`,
`creatures.rune`, `evergreen.test.rune`, and `tests/browser/evergreen.py`.
The cave interior/return flow is in `caves.rune`.

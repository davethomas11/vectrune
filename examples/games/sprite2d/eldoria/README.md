# The Chronicles of Eldoria

*The Sword and the Soul* is a 2D sprite JRPG with top-down exploration and side-view, turn-based battles. The prologue opens above Reedbank as the town’s lights go out. Rowan overhears the warlocks, walks to the table, and takes the Book of Binding when you press E or tap the prompt. Play begins in Rowan’s cabin over the dock. Mara rows in before Rowan leaves for Clover Run and Alder Path. Three sparring encounters introduce combat, and a frost scroll on Alder Path teaches Ice Chains before Rowan meets Elara.

## Play the prologue

From the repository root, run `vectrune examples/games/sprite2d/eldoria/eldoria.rune` and open `http://127.0.0.1:3046`. The game can also be exported as a standalone HTML file.

```sh
vectrune examples/games/sprite2d/eldoria/eldoria.rune -o html > eldoria.html
vectrune test examples/games/sprite2d/eldoria/eldoria.test.rune --type logic
```

- Walk with arrows or WASD, or tap along the path. Press E or tap the interaction prompt when it appears. Touch an enemy to start a battle.
- Press Enter or tap the dialogue panel to reveal the current line or advance the conversation.
- In battle, use **1–5**, move the selection with the arrow keys and press Enter, or tap a command. Read the enemy’s next move before committing. The first Sunskip spar introduces enemy tells, Strike, and Guard. E reads the frost scroll after the Bellcap yields. Ice Chains becomes available then and spends one focus per cast. After Elara gives Rowan the Bloom, it heals once per encounter. The Book of Binding can bind the elemental at 12 HP or below if you have at least one focus.
- Press M to mute. If Rowan falls, press Enter or tap the retry panel to retry the current encounter. This prologue has no save checkpoints between sessions.

The game owns its story, combat, rendering and music in Rune. [story.rune](story.rune) contains the prologue dialogue. [journey.rune](journey.rune) handles exploration, interactions and scene transitions. [opening.rune](opening.rune) stages the blackout, tower, cabin, and ferry arrival. [duel.rune](duel.rune) handles the battle transition, turns, and commands. The artwork and music are included in the game source.

Rowan has front, back and side walking poses with a distance-driven gait, bent knees, heel-to-toe contact, and a scarf that swings with each step. Rowan’s arms are attached at the shoulders, with separate elbow joints and a sword that follows the hand. Pyrope trots on alternating diagonal pairs, plants his paws in world space, and carries the motion into his folded wings and two-part tail. [character_art.rune](character_art.rune) defines the layered character sprites and their shared palette. [animation.rune](animation.rune) draws their movement, battle windups, impact effects and the binding transformation. Player commands resolve before the enemy winds up, and damage lands on the impact frame. Rowan and Elara animate between speaking and resting portraits as their lines appear. Rowan, Elara, Mara, and the tower warlocks have distinct synthesized dialogue cues. Mara, Vale, and Seren have animated dialogue PNGs. Sunskip and Bellcap have vector field and battle sprites with their own chirp poses. Their painted PNG portraits appear in dialogue alongside Mara and the warlocks, with mouth overlays for all five. Pyrope gets a portrait in his nonverbal story beats.

[voices.rune](voices.rune) contains the seven modeled instruments. [music.rune](music.rune) keeps the Shadowed Glen’s 68 BPM lead and bass and adds an eight-bar bowed-glass and copper-bell arrangement. The Glen sends the reed and bell to a damped eighth-note delay, gives the glass chorus, and keeps the bass dry. The forest adds felt keys and a light bell answer. The Sunskip spar has its own playful track. The Briar Wisp and elemental share the more urgent bowed lead, glass harmony, and frame drum of the battle score.

The game's source, drafts, artwork, music and builds are covered by the [Vectrune Games Source-Available License](../../LICENSE.txt). Keep the license with any authorized published build.

## Story and campaign draft

The [prose draft](<The Chronicles of Eldoria The Sword.txt>) supplies the three trials and the ending. The [play transcript](story.txt) adds the discovery of the hive, the warlock's use of Ice Chains and Lava Moat together, and the young Bee Lion who asks Elara who will take Goldinela's place.

**Rowan is a working name.** Rowan grew up tending the ferry lanterns at Reedbank with their older sister, Mara. Their warlock training started with small practical spells for mending wicks and holding a light steady in rough weather. When a fog puts out every lantern and no flame will relight, Mara keeps rowing the crossing by ear. Rowan steals the Book of Binding after overhearing the warlocks and takes it upriver, looking for something powerful enough to bring a working flame home. At the Stone Door, alone with an elemental too strong to take safely, Rowan uses it.

**Pyrope's affection comes through his behavior.** He finds warm places to sleep, needles Rowan when bored, and puts himself between his companion and something that frightens them. At the lantern, his first small act of kindness is a flame Rowan never commanded. The ritual still holds him there. At the Starheart, Rowan gives up the power they came all this way to find and breaks the binding. Let Pyrope leave the screen afterward. Give Rowan enough time to believe he has gone. His return is the first time he can choose to travel with Rowan.

| Chapter | Playable story |
| --- | --- |
| Reedbank Ferry to the Shadowed Glen | Rowan checks on Mara after the blackout and takes the lantern upriver. A Sunskip steals the wick and invites a spar at Clover Run. Over the Alder Path bridge, Rowan spars with a Bellcap, learns Ice Chains from a frost scroll, and tries it on a Sunskip runner. Elara gives Rowan the Bloom, and a Briar Wisp blocks the route through Lantern Hollow. At the Stone Door, Rowan binds Pyrope, and the two share a quiet moment beside the lantern. Playable now. |
| Trial of the Hive | Follow the hum down into the amber settlement, survive the Bee Lions' swarm with Lava Moat, and use Ice Chains to win a parley with Goldinela. The Starheart frees Pyrope. Let the pair spend a night in the Village of the Sun before the next descent. |
| Chamber of Echoes | Travel with Elara and Goldinela. The Crystal Colossus forces the party to coordinate its turns. Goldinela saves Rowan, and the remaining party refracts Elara's light through Rowan's shield using Pyrope's heat. Return to the hive for the funeral. Elara stays to guide Goldinela's young successor. |
| Mirror of the Void | The mirror offers Rowan power and shows Pyrope a return to captivity. The pair walk through together and reach the Sword of Light. |
| Roads beyond the trials | Send Rowan and Pyrope back to Reedbank and put the Sword of Light to use. Build outward from that homecoming through towns linked by river and trade routes. Give each region a reason to revisit earlier communities and a moment in which Pyrope chooses how to help. |

The next chapter introduces two active party turns and distinct targets, so Pyrope can hold the perimeter while Rowan picks openings. Lava Moat and Ice Chains already have a place in the story. The hive is the first place to see whether those abilities, the first camp, and Pyrope's release work together before expanding equipment, progression and the world map.

### Portrait prompts

The portraits were made with built-in ImageGen and are saved in the [portraits folder](portraits/). The generation prompts combine this shared direction with one subject description.

> Original high-fidelity hand-drawn anime dialogue portrait for a painterly fantasy JRPG called Eldoria. Clean expressive linework, richly painted cel shading, subtle grain, cool teal-violet shadows and warm golden rim light. Square composition for a 126-pixel display frame, strongly readable silhouette, centered head fully visible with generous side and top padding, chest-up bust visible to the lower edge. Standalone cutout on genuine transparent alpha. No text, border, UI, scenery or effects beyond the character.

- **Rowan**. Rowan, an androgynous young adult warlock and ferry lantern keeper. Warm tan skin, short uneven dark plum-brown hair, gray-green eyes, worn teal traveling tunic, rust-red scarf, leather strap with a small brass clasp. Three-quarter angle facing right, speaking quietly with a guarded, determined expression and gently parted lips. Grounded and kind, no armor or elaborate jewelry.
- **Elara**. Elara, an adult forest guardian with warm brown skin, leaf-green eyes, silver-white hair tucked beneath an ivory linen hood, layered ivory robes, sage-green mantle and small green crystal clasp. Three-quarter angle facing left, gently parted lips as she speaks, observant, wise and quietly amused. Subtle age and lived-in fabric. No staff, no crown.
- **Pyrope**. Pyrope, a small fire elemental drake companion with charcoal obsidian scales, a ruby-amber expressive eye, ember fissures on his cheek, folded red-orange leathery wings, a stout animal muzzle and small angular horns edged with ember glow. Three-quarter angle facing left, alert and curious, gentle dog-like body language, animal proportions, closed mouth. Deep charcoal-violet and copper-red colors, strong shapes. No floating flames or smoke.

The two resting frames were generated by editing the speaking portraits with these prompts.

- **Rowan**. Precisely edit only the mouth of this original anime dialogue portrait. This is the closed-mouth animation frame for Rowan. Close their lips gently in a neutral, listening expression. Make a minimal local lip change. The character, expression around the eyes, hair, chin, proportions, camera, chest-up crop, lighting, texture, colors and transparent alpha silhouette must line up exactly with the input. Keep all pixels outside the mouth as stable as possible, and preserve the exact square composition. No text.
- **Elara**. Precisely edit only the mouth of this original anime dialogue portrait. This is the closed-mouth animation frame for Elara. Close her lips gently, keeping a slight warm expression. Make a minimal local lip change. The character, expression around the eyes, hood, hair, chin, proportions, camera, chest-up crop, lighting, texture, colors and transparent alpha silhouette must line up exactly with the input. Keep all pixels outside the mouth as stable as possible, and preserve the exact square composition. No text.

### Reedbank and Alder Path PNG prompts

Built-in ImageGen produced [Mara](portraits/mara.png), [Vale](portraits/vale.png), and [Seren](portraits/seren.png) using the existing [Elara portrait](portraits/elara.png) as a style reference. Each generation used this prompt followed by its subject description.

> Original illustration for Eldoria, a hand-painted anime fantasy JRPG. Match the supplied Eldoria portrait reference in expressive ink lines, richly painted cel shading, subtle grain, and warm rim light against cool muted shadows. The reference is for art style only. Square, centered chest-up dialogue portrait on genuine transparent alpha. Keep the entire head and shoulders inside the frame. No text, props behind the character, scenery, logos or frame.

- **Mara**. Mara, Rowan’s older sister, a capable young adult ferrywoman. Warm tan skin, dark plum-brown hair in a short low braid, level grey-green eyes, weathered rust-mauve work shirt, ochre scarf knot and sleeves rolled for rowing. A quiet, brave half-smile and calm bearing, three-quarter view facing left. Plain practical clothes and no armor.
- **Vale**. Warlock Vale, middle-aged watchful man with deep brown skin, dark cropped curls with grey at the temples, narrow olive eyes, and a layered dark teal robe with a pale moss-lined shoulder mantle. He faces left with a worried, questioning expression, one brow raised. Understated brass fastenings and hints of rain on the fabric.
- **Seren**. Warlock Seren, elderly woman with a reserved face, weathered warm skin, silver-brown hair and long wisps under a plum hood, violet-grey robes with pale embroidered hems and a simple bronze triangular clasp. She faces right, looking measured and grave, sides of the hood kept clear of her eyes. One warm candle-edge highlight.

Built-in ImageGen also produced the full-body [Sunskip](creatures/sunskip.png) and [Bellcap](creatures/bellcap.png) dialogue portraits. Each generation used this prompt followed by its creature description.

> Original full-body creature sprite for Eldoria, a hand-painted anime fantasy JRPG with a woodland setting. Expressive clean ink outlines, painted cel shading, warm woodland colors and a readable silhouette at small gameplay scale. Square isolated composition, entire body including tips of ears and paws, facing left in three-quarter side view, feet on the same baseline with little empty space beneath them. Genuine transparent alpha, no ground shadow, background, halo, lettering, UI, border or watermark.

- **Sunskip**. Sunskip, a joyful round little meadow creature, tawny golden coat, soft cream muzzle and belly, two springy grass-leaf ears, moss-green leaf tail, four tiny expressive paws, crescent laughing eyes and a small open smile. Clear fox-rabbit fantasy hybrid silhouette, no clothing, no accessories. Bright but natural colors, legible against grass.
- **Bellcap**. Bellcap, a small jaunty woodland creature shaped like a russet mushroom cap over a squat sandy pear-shaped creature. Two amber eyes, beaming cheeky smile, leaf-green scarf-like frill that grows naturally from its body, and two broad beige feet. A few warm cream spots on the cap, no clothing, no accessories. Clear rounded cap and distinct feet, a playful fighting stance.

#### Mouth overlays

Built-in ImageGen edited the five PNGs described above using the shared instruction and each specific change below. The saved mouth regions are [Mara](portraits/mara-mouth.png), [Vale](portraits/vale-mouth.png), [Seren](portraits/seren-mouth.png), [Sunskip](creatures/sunskip-mouth.png), and [Bellcap](creatures/bellcap-mouth.png). These small overlays use the same draw transform as the base sprite.

> Precisely edit only the mouth of the supplied original Eldoria JRPG artwork. This is the closed-mouth partner frame for sprite animation. Preserve the exact square frame, subject position, head shape, jaw, pupils, expression around the eyes, skin or fur color, clothing, body pose, texture, lighting and transparent alpha silhouette. Keep all pixels outside the small lip area as stable as possible. Minimal local change, no added text or scenery.

- **Mara**. Close Mara's lips gently into a natural, almost-smile listening pose.
- **Vale**. Close Vale's lips gently in a concerned listening pose.
- **Seren**. Make a second mouth frame for Seren by gently parting her lips as she speaks softly. The supplied original already has closed lips, so this edited frame should be the open-mouth frame. Keep her grave expression.
- **Sunskip**. Close the Sunskip's wide laughing mouth into a small cheerful curved smile. Keep this identical full-body creature, with the same outlines, whiskers, cheek shapes and paws.
- **Bellcap**. Close the Bellcap's open mouth into a small mischievous smile. Keep this identical full-body mushroom creature and exact pose, feet and hat.

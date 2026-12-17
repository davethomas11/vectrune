# Pixel 3D block models

`@Model/<name>` describes a pixel-style solid model as a small collection of
colored boxes. It reuses `@Palette`, requires no mesh editor or external asset,
and renders genuine top/side faces in both browser and native pixel-3d hosts.
Rune Crypt's enemies, loot, dungeon props, combat markers, projectiles and
stairs use this format; its first-person sword remains a screen-space sprite.

## Authoring

```rune
@Palette/stone
colors = {"s":"#514958","l":"#786b75"}

@Model/stairs
palette = stone
unit = 0.25
blocks:
    {"from":[-2,-2,0],"size":[4,1,1],"color":"s"}
    {"from":[-2,-1,0],"size":[4,1,2],"color":"l"}
    {"from":[-2,0,0],"size":[4,1,3],"color":"s"}
    {"from":[-2,1,0],"size":[4,1,4],"color":"l"}
```

Coordinates are **`[x, y, z]`**, with `x/y` matching map coordinates and `z`
pointing up from the floor. `from` is a box's minimum corner; `size` is its
width, depth, and height. Values are grid integers; `unit` converts one grid
unit to world tiles. The example has a centered, one-tile footprint, rises
along local `+y`, and reaches one tile high.

`unit` defaults to `0.125` and must be greater than zero and at most one.
`from` components must be integers from -32 to 32; `size` components must be
integers from 1 to 32. A model contains 1-256 boxes. Colors are single ASCII
symbols from the selected palette; unknown or transparent colors are errors.
Boxes may touch or overlap; nearest visible surfaces are rendered. Each block
or shape also accepts an optional integer `order` (`-1000` to `1000`, default
`0`) to control coplanar rendering order: parts render in ascending `order`,
falling back to their authored load order on ties, so flush details (such as a
helmet visor, belt buckle, or shield emblem) render deterministically on top
without Z-fighting at any camera angle. Texture mapping, mesh triangles, and
translucent boxes are not part of this format.

## Placement and rotation

Use a model instead of a sprite in a scene's existing `things` state:

```rune
@Scene/dungeon
things = ["landmarks"]
# Other required scene properties omitted.

@Logic/dungeon
state:
    landmarks = [{"x":11.5,"y":11.5,"model":"stairs","angle":90,"scale":0.7,"visible":true}]
```

`x/y` place the model's local origin. Optional `z` lifts it above the floor
(default zero), `angle` rotates around the vertical axis in degrees (default
zero; positive rotation turns local `+x` toward map `+y`), and `scale` multiplies
all dimensions (default one, finite and positive). `visible = false` hides it.
A thing cannot declare both `model` and `sprite`. Model names and transforms
are validated by the shared runtime, including the native host.

Experimental native Guppie also accepts opaque blocks and sphere, cylinder,
and ramp shapes, including surface `order`, from these assets
through fixed arrays or bounded dynamic model collections and `@Scene things`; see its
[3D profile and explicit restrictions](../runtime/vectormetal-graphics.md#pixel-3d-models-in-guppie).

### Pixel dissolve

Optional instance `dissolve` is a finite number from 0 to 1: zero (default)
renders the solid model; one renders nothing. Intermediate values discard
progressively more two-pixel screen-space fragments using a deterministic mask.
Discarded fragments do not write depth, so the scene behind shows through;
remaining faces keep their normal shading. This is not alpha blending or
world-space geometry erosion. The mask stays fixed on screen as the camera moves.
It applies only to models, not sprites.

```rune
remains = [{"x":3.5,"y":1.5,"model":"enemy/skeleton","dissolve":0.5}]
```

Bind `remains` through `@Scene things` as with any other model array. Animate
`dissolve` in game logic, then remove the instance at one. Invalid values
report a runtime error. Rune Crypt uses sinking and dissolving models for
one-second enemy death animations; combat/rewards resolve before the visual
effect finishes.

Keep `from` coordinates centered around zero if you want rotation about the
middle of a prop. Unlike a billboard sprite, a model keeps its world-facing
orientation when the camera moves. Faces receive simple axis-based shading:
top/bottom full color, local x faces 80%, local y faces 65%.

## Rendering and behavior boundaries

Models share perspective and per-pixel depth with walls and sprites. A stair
can cover a sprite's feet while leaving its head visible. Floors and indoor
ceiling planes clip model geometry; outdoor sky has no ceiling plane. The
grid-map camera eye remains fixed at half a tile above the floor.
`@Map ceiling_height` raises both the ceiling clipping plane and wall tops;
see [room heights](../runtime/pixel3d.md#room-height).

Opt-in [voxel scenes](../runtime/voxel-worlds.md) instead use player feet
elevation plus a 1.25-tile eye offset and pitched camera rays. Place model
origins at the appropriate terrain elevation using instance `z`; models share
voxel depth occlusion but remain visual, non-colliding props.

For moving creatures, face the model's authored forward axis toward its
target by updating `angle`. Rune Crypt authors enemies facing local `+x`.
Its attack warnings select yellow models with raised weapons, preserving
readability from any camera angle. Loot and wraiths animate through instance
rotation/elevation, and chests and spikes swap between authored model states.
These are ordinary logic updates, not animation rigs. Keep pickup origins at
ground level and lift projectiles explicitly (`z = 0.5` in Rune Crypt).

Models are **visual props only**: they do not change wall collision, line of
sight, raycast combat, player height, or stair interaction. Rune Crypt still
descends via E near cleared stairs; players do not physically climb steps.
For solid obstacles, pair a prop with existing map wall collision. Very large
or numerous block models increase CPU rendering cost; start with a handful of
boxes per prop.

## Model animations (`@Animation`)

Declare reusable multi-frame animations for Pixel-3D models (or billboard
sprites) with `@Animation/<name>` — using hierarchical names like
`@Animation/knight/idle`, `@Animation/knight/walk`, and
`@Animation/knight/slash` for multiple clips per character:

```rune
@Animation/knight/idle
fps = 4
frames = ["knight_f1", "knight_f2"]

@Animation/knight/slash
fps = 10
mode = "once"
interpolate = true
frames:
    {"model": "knight_f1", "label": "Windup", "z": 0.04, "angle": -18, "pitch": -4}
    {"model": "knight_f2", "label": "Strike", "x": 0.14, "angle": 24, "pitch": 6, "scale": 1.04}
    {"model": "knight_f1", "label": "Recover"}
```

- `fps`: playback rate from `(0, 60]` (default `8`).
- `mode`: `"loop"` (default), `"pingpong"`, or `"once"`.
- `interpolate`: boolean (default `false`); when `true`, smoothly tweens keyframe
  transforms (`x`, `y`, `z`, `angle`, `pitch`, `scale`, `dissolve`) between
  adjacent frames.
- `frames`: either a `frames = [...]` list or a `frames:` series of 1–128
  entries. Each entry is a `@Model` (or `@Sprite`) name string or a keyframe
  object with `model` (or `sprite`) plus optional `label`, `x`, `y`, `z`,
  `angle`, `pitch`, `scale`, and `dissolve`.

Bind an animation to a scene thing with no per-tick animation `@Logic`:

```rune
# Drop-in binding (mirrors 2D Pixel entity.sprite):
enemy.model = "knight/walk"

# Or explicit clip + timing controls:
enemy.animation = "knight/slash"
enemy.anim_start = tick_count   # restart "once" clips from frame 0
enemy.anim_speed = 1.0          # optional playback multiplier (default 1)
enemy.anim_time = 0.25          # optional explicit playback time in seconds
```

During rendering (in both browser and native desktop Pixel-3D hosts), keyframe
transforms compose onto the actor's world transform: local `(x, y)` offsets
rotate by the actor's `angle` and scale with `scale`, `z`/`angle`/`pitch` add,
`scale` multiplies, and `dissolve` takes `max(actor.dissolve, frame.dissolve)`.

Sources: [compiler](../../src/apps/pixel3d/mod.rs),
[animation sampler](../../runtime/rune-web/src/pixel3d/animation.ts),
[browser model renderer](../../runtime/rune-web/src/pixel3d/model.ts),
[native model renderer](../../src/apps/pixel3d/model.rs),
[example stairs](../../examples/games/pixel-3d/rune_crypt/models.rune),
[browser tests](../../runtime/rune-web/tests/pixel3d.test.ts),
[compiler/native tests](../../tests/pixel3d_app.rs).

## Visual authoring with Rune Model Studio

[Rune Model Studio](../../examples/rune-web/tools/model_studio/model_studio.rune) is a
Rune-Web editor and animator hosted on the teaching site at `/model-studio` (with
a `/models` alias). It renders live previews using the shared analytic Pixel-3D
`renderModel` and `EnhancedLighting` bloom pipeline.

- Sculpt with all four Pixel-3D primitives (`box` blocks plus `sphere`,
  `cylinder`, and `ramp` shapes), edit `@Palette` colors and `emissive` glow
  flags, adjust `unit` and `contact_shadow`, and use the 6-mode 3D Viewport
  Toolbox (Select, Move, Resize, Place, Paint, Erase) with undo/redo.
- Author **multiple named `@Animation/<model>/<clip>` clips per model** (such as
  `idle`, `walk`, and `slash`), copy and paste poses across clips, configure
  per-clip `fps`, `loop` / `pingpong` / `once` playback, transform tweening,
  and onion skinning. Identical pose geometry is deduplicated across all clips
  when exporting `@Model` sections.
- Paste existing `@Palette`, `@Model`, and `@Animation` declarations into
  **Import .rune** to inspect or animate game models, save projects to browser
  storage, and export ready-to-use `.rune` files directly for Pixel-3D games.

```sh
vectrune examples/rune-web/tools/model_studio/model_studio.rune
vectrune test examples/rune-web/tools/model_studio
python3 tests/browser/model_studio.py
```

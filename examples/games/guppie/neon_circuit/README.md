# Neon Circuit for Guppie (experimental)

This experimental entry point reuses Neon Circuit's existing models, audio,
stage data, and campaign/combat logic from
[`pixel-3d/neon_circuit`](../../pixel-3d/neon_circuit/). It does not duplicate
those rules. It is not yet runnable: the native Guppie logic profile does not support all of Neon Circuit's state and voxel-world
operations, and Guppie's browser preview currently supports 2D scenes only.
The entry point is retained as the composition target for the full port; its
campaign and presentation must remain feature-complete.

The Guppie controls profile extends the original Pixel 3D `controls.rune`
profile instead of duplicating its device mappings. Native Guppie currently
projects keyboard inputs and game actions only; it retains the inherited
mouse, gamepad, and touch mappings in the profile for browser use and future
native device adapters. Inputs used only by those other devices do not need
extra keyboard bindings and remain inactive in the current native runtime.

Native parity work currently covers split logic imports, string-keyed campaign
maps, nullable scalar state, fixed-shape nullable records with nested arrays
and records,
nested fixed arrays (including empty HUD arrays), checked whole literal
record/array updates, scalar and flat-record action locals, restricted
local/state-record and dynamic-element aliases, scalar `match`, scalar literal-list loops,
dynamic-length range loops, string/boolean/number concatenation, and `&&`/`||`.
Non-escaping local collections can hold flat scalar objects with optional
fields, including fields added after construction, bounded construction,
literal replacement, and checked access; they
cannot yet represent `pieces`.
State-record aliases can remain in scope across calls when those actions cannot
replace the aliased record. A called action may receive one top-level state or
flat local record by reference. Top-level dynamic collection elements can also
be passed by reference when the called action cannot resize collections. State
records and dynamic elements can be forwarded to further supported actions.
Mixed scalar/record signatures and nested record arguments remain unsupported.
Scalar-only actions can be inlined with multiple arguments. Dynamic collection
loops can nest up to eight levels and may mutate collections other than those
being iterated. Native model loops snapshot shared model references when a
nested action resizes the active model collection; resizing an active generic
collection remains rejected.
Compatible top-level generic collections can now share the same objects,
including by transferring loop elements, and GPU bindings see those mutations.
Top-level 3D model collections can also share instances with each other, and
native 3D snapshots render their current values. A local collection or model
record can transfer model objects with optional renderer fields omitted into a
3D collection; the renderer defaults are added when the object enters it.
Native SideLevel `entities` transfer into scene-bound models while preserving
their gameplay fields. Scalar gameplay fields added during stage setup can be
read and updated on those models, including numeric compound assignments.
Ordinary scene-bound dynamic models also support inferred custom scalar fields,
including shared updates through local model records; missing-field reads fault
in native builds, so this does not yet cover every variable-shaped game object.
Model-literal arrays can initialize scene-bound collections, while generic
dynamic arrays retain fixed inferred scalar record shapes. Local model-array
aliases now share the array as well as its objects and preserve identity across
rebinding. A nullable record can store a shared model array and later actions
can access or iterate it directly, including through record aliases and
arguments. Sharing between generic and 3D collections is not yet supported.
A local model collection can hold optional references to shared local model
records, with mutations visible in the scene and across record capture.
Neon Circuit caches its pause HUD until a
displayed value changes instead of rebuilding it on every refresh.
The native compiler embeds declared `@SideMap` data and supports
`side_level(...)` results for dimensions, plane height, spawn coordinates, the
voxel world, and the optional boss entity. Typed `barriers`, `hazards`,
`ladders`, and `boss_doors` transfer into generic state arrays; `scenery`,
`entities`, `checkpoints`, and `pickups` transfer into scene-bound model
collections. SideLevel entity gameplay fields are preserved, and the optional
boss's entity fields can be read and updated through action-local aliases or
stored in initially null or flat-object state. Nullable numeric fields support
arithmetic, but 3D scene bindings for shared host objects remain unsupported. The focused
[`SideMap probe`](../../../guppie/sidemap-probe.rune) builds successfully.
New model and generic collection objects can copy present nullable scalar values,
with an explicit native error for null or missing values. Calls can pass a
read-only SideLevel spawn record alongside scalar and read-only two-string array
arguments. Other mixed record calls remain unsupported.
Dynamic model and generic collections support assigning a slice of themselves,
preserving shared object identity.
The compiler supports directly pushing a restricted implicitly created model
state record into a scene collection, retaining identity across actions and
rebinding. Restricted implicit model arrays can also share their objects with
scene collections and retain existing scene objects after array replacement;
fixed-shape implicit flat scalar records can also hold camera snapshots.
Implicit arrays can hold fixed-shape flat scalar snapshots of scene models or
SideLevel entities, including initialization and replacement with matching
object literals and use within their creating action. Their entries may also
contain literal string or numeric arrays, currently accessible only by length.
Field inference follows supported loop indices, element aliases, and scalar
locals. An
implicit record can retain a shared reference to such an array across array
rebinding; access through the record is currently limited to its length.
Nested HUD records and other structured state remain unsupported.
The imported stage catalog retains its existing `light_colors` arrays. The
full Neon Circuit entry point remains experimental and does not yet build.
`return_challenge.pieces` can now be inferred and accessed as a shared model
array, and its optional nested references and scalar fields retain their shared
identity. The current native build stops at unsupported property
`@Model/nc/hero_idle`. Variable-shaped HUD records and full voxel-world operations also remain
unsupported. The native 3D model renderer alone does not provide
the game's complete Pixel 3D presentation.

Guppie also supports restricted `voxel_world`, `voxel_fill`, `voxel_get`, and
`voxel_move` logic. `voxel_world` accepts a nonempty, read-only local string
array for its materials. Direct indexing of nonempty string-array literals is
supported with checked numeric indices. Implicit numeric state can now be reset
in one action and self-updated in another, including `master_dragon_break`.
The compiler can also infer and copy numeric state assigned from another
numeric state variable, including `master_target_max_hp`. Inferred numbers
can also be assigned directly to fixed numeric state, as with `master_angle`
and `camera.angle`; a missing source faults. The restricted SideLevel scenery
filter in `build_select_arena` and 2D `distance` calls over supported point
records now compile. Bracket-indexed homogeneous state objects support
computed map keys even when their initial keys are identifiers, including
`campaign.weapons[st.unlocks]`. Music playback supports the escape score's
start beat and crossfade and its live tempo changes. A nullable host record's
numeric field can be copied into fixed numeric state, as in
`player.z = boss_entity.z`; missing or null sources fault before the write.
Nullable host numeric fields can also be passed through scalar action
parameters, including the `burst` call in `on_boss_defeated`. Local string
arrays now support the `key_slots` pushes, slices, and joins, and the
conditional string-array initializer for `choices`. Guppie also compiles the
conditional local action-record array. Guppie now infers the optional `cinema`
record, including its variable-length string array and omitted inner scalar
fields, and the added `reticle` scalar. Its `wheel` field now retains a
reference to the separately created record and its shared array. Checked
computed indexing now supports `room_names[master_room]`. The initially empty
`ui.meters` field now supports variable-length flat records with optional
fields. The separate implicit `meters` array now infers omitted scalar fields
such as `emptyIcon` across its record variants. Scoped scalar inference now
supports the added `ui.countdown` field. The separately created `meters` array
can now be stored in `ui.meters` by reference alongside literal replacements.
Local record fields now support literal string and flat-record arrays, so the
`["NEW GAME"]` initializer compiles. Guppie can now transfer the exclusively owned `title_panel` into
`ui.panel` without copying. Nullable record array inference also merges
compatible literal lengths across actions and branches. The added `ui.grid`
record can capture the implicit `grid_items` array by reference. The added
`ui.slots` field can now hold an empty array while remaining absent in other
replacements. The missing `avatar.pitch` renderer field is inferred from its
direct assignments. `sound.play` now accepts the computed local `cue` in
`fail_escape`. Local model arrays can collect scene objects by reference, and
the added `camera.backdrop` record can retain that array across actions.
Optional custom scalar fields in captured local model arrays now include the
`real` property. Native scalar and flat-record actions can now be invoked
through the host's checked `command_with_args` API; `redeem_super_code(fields)`
uses an optional `code` field. Native Guppie routes a mapped Escape key to the
game and treats command targets that name only logic inputs as held inputs.
The current build stops at the unbound `dash` input. The imported Pixel 3D
presentation also remains outside Guppie's supported UI.
`refresh_master_gate_ui` now compiles its variable-length
`choices` and `choiceActions` assignments, subject to the Guppie guide's
restrictions on nested arrays.
Scene binding for the boss record and other variable-shaped
game records still need integration. Native and browser
Guppie do not render voxel terrain, so successful SideMap loading is not a
complete Neon Circuit port.

Native Guppie 3D now supports animated colored point lights on model surfaces.
Model instances also support Pixel 3D-style screen-space dissolve.
Neon Circuit's existing `lighting.rune` remains the source of its lighting
logic, but the current Guppie scene does not bind that light state. Voxel
terrain lighting and enhanced effects such as bloom remain to be implemented.

The shared campaign logic can be tested independently of this Guppie entry:

```sh
vectrune test examples/games/pixel-3d/neon_circuit/neon_circuit.logic.test.rune
```

This example and its imported game files are covered by the
[Vectrune Games Source-Available License](../../LICENSE.txt).

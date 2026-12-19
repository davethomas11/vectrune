# Neon Circuit for Guppie (experimental)

This experimental entry point reuses Neon Circuit's existing models, audio,
stage data, and campaign/combat logic from
[`pixel-3d/neon_circuit`](../../pixel-3d/neon_circuit/). It does not duplicate
those rules. It is not yet runnable: the native Guppie logic profile does not support all of Neon Circuit's state and voxel-world
operations, and Guppie's browser preview currently supports 2D scenes only.
The entry point is retained as the composition target for the full port; its
campaign and presentation must remain feature-complete.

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
being iterated; resizing a collection currently being iterated remains
rejected.
Compatible top-level generic collections can now share the same objects,
including by transferring loop elements, and GPU bindings see those mutations.
Top-level 3D model collections can also share instances with each other, and
native 3D snapshots render their current values. A local collection or model
record can transfer model objects with optional renderer fields omitted into a
3D collection; the renderer defaults are added when the object enters it.
Native SideLevel `entities` transfer into scene-bound models while preserving
their gameplay fields. Scalar gameplay fields added during stage setup can be
read and updated on those models, including numeric compound assignments.
Model-literal arrays can initialize scene-bound collections, while generic
dynamic arrays retain fixed inferred scalar record shapes. Local model-array
aliases now share the array as well as its objects and preserve identity across
rebinding. A nullable record can store a shared model array and later actions
can access or iterate it directly, including through record aliases and
arguments. Sharing between generic and 3D collections is not yet supported.
A local model collection can also hold consistently present references to
shared local model records, with mutations visible in the scene. The game's
`base` reference occurs only on some pieces, which remains unsupported.
Neon Circuit caches its pause HUD until a
displayed value changes instead of rebuilding it on every refresh.
The native compiler embeds declared `@SideMap` data and supports
`side_level(...)` results for dimensions, plane height, spawn coordinates, the
voxel world, and the optional boss entity. Typed `barriers`, `hazards`,
`ladders`, and `boss_doors` transfer into generic state arrays; `scenery`,
`entities`, `checkpoints`, and `pickups` transfer into scene-bound model
collections. SideLevel entity gameplay fields are preserved, and boss scalar
fields can be read from the optional result. The focused
[`SideMap probe`](../../../guppie/sidemap-probe.rune) builds successfully.
The imported stage catalog retains its existing `light_colors` arrays. The
full Neon Circuit entry point remains experimental and does not yet build.
`return_challenge.pieces` can now be inferred and accessed as a shared model
array, but its variable-shaped contents and optional nested references still
need native support. Variable-shaped HUD records and full voxel-world operations
also remain unsupported. The native 3D model renderer alone does not provide
the game's complete Pixel 3D presentation.

Guppie also supports restricted `voxel_world`, `voxel_fill`, `voxel_get`, and
`voxel_move` logic. Assigning the optional SideLevel boss to a state record and
variable-shaped game records still need integration. Native and browser
Guppie do not render voxel terrain, so successful SideMap loading is not a
complete Neon Circuit port.

Native Guppie 3D now supports animated colored point lights on model surfaces.
Neon Circuit's existing `lighting.rune` remains the source of its lighting
logic, but the current Guppie scene does not bind that light state. Voxel
terrain lighting and enhanced effects such as bloom remain to be implemented.

The shared campaign logic can be tested independently of this Guppie entry:

```sh
vectrune test examples/games/pixel-3d/neon_circuit/neon_circuit.logic.test.rune
```

This example and its imported game files are covered by the
[Vectrune Games Source-Available License](../../LICENSE.txt).

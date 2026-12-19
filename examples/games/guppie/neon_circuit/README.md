# Neon Circuit for Guppie (experimental)

This experimental entry point reuses Neon Circuit's existing models, audio,
stage data, and campaign/combat logic from
[`pixel-3d/neon_circuit`](../../pixel-3d/neon_circuit/). It does not duplicate
those rules. It is not yet runnable: the native Guppie logic profile does not
support all of Neon Circuit's state and voxel-world operations, and Guppie's
browser preview currently supports 2D scenes only. The entry point is retained
as the composition target for the full port; its campaign and presentation
must remain feature-complete.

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
Nested records, scalar arguments, and multiple arguments remain unsupported.
Dynamic collection loops and element aliases can call supported actions
that cannot resize a dynamic collection, including through their callees.
Compatible top-level generic collections can now share the same objects,
including by transferring loop elements, and GPU bindings see those mutations.
Top-level 3D model collections can also share instances with each other, and
native 3D snapshots render their current values. A local collection or model
record can transfer model objects with optional renderer fields omitted into a
3D collection; the renderer defaults are added when the object enters it. Local
model-array aliases now share the array as well as its objects and preserve
identity across rebinding. A nullable record can store a shared model array
and later actions can retrieve it through a local alias. Direct record-array
access, extra local model fields, and sharing between generic and 3D collections
are not yet supported.
A local model collection can also hold consistently present references to
shared local model records, with mutations visible in the scene. The game's
`base` reference occurs only on some pieces, which remains unsupported.
Neon Circuit caches its pause HUD until a
displayed value changes instead of rebuilding it on every refresh.
The current build stops while inferring the nullable voxel `world` state.
`return_challenge.pieces` can now be inferred as a shared model array, but its
variable-shaped contents, optional nested references, and direct access patterns
still need native support. Variable-shaped HUD records and voxel-world operations
also remain unsupported. The native 3D model renderer alone does not provide
the game's complete Pixel 3D presentation.

The shared campaign logic can be tested independently of this Guppie entry:

```sh
vectrune test examples/games/pixel-3d/neon_circuit/neon_circuit.logic.test.rune
```

This example and its imported game files are covered by the
[Vectrune Games Source-Available License](../../LICENSE.txt).

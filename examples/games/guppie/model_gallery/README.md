# Guppie model gallery

This standalone game example is licensed under the [Vectrune game license](../../LICENSE.txt).
Its models are imported unchanged from Rune Crypt, which uses the same license.

```sh
vectrune examples/games/guppie/model_gallery/gallery.rune
# Or build a standalone executable:
vectrune build examples/games/guppie/model_gallery/gallery.rune -o model-gallery
./model-gallery
```

The unchanged stairs and the ramp, cylinder, and sphere exhibit rotate through
game logic. The sphere uses `order` to layer its surface over the cylinder.
Use the left and right arrow keys to turn
the camera; Escape exits. Preview requires a compatible GPU and a binary built
with the default `guppie-preview` feature. Standalone builds also require Cargo
and the target platform SDK. The [3D profile](../../../../knowledge/runtime/vectormetal-graphics.md#pixel-3d-models-in-guppie)
documents the supported subset and limits.

The language-level movement and controls test runs with
`vectrune test examples/games/guppie/model_gallery/gallery.logic.test.rune --type logic`.

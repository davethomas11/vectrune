# Dynamic Gallery

Press Space to add a green model behind the rotating red model; Backspace
removes the nearest model. Escape exits.

```sh
vectrune build examples/games/guppie/dynamic_gallery/gallery.rune -o dynamic-gallery
./dynamic-gallery
vectrune test examples/games/guppie/dynamic_gallery/gallery.logic.test.rune --type logic
```

The native build needs Rust/Cargo, the platform SDK, and a compatible GPU.
This standalone example is covered by the
[Vectrune Games Source-Available License](../../LICENSE.txt).

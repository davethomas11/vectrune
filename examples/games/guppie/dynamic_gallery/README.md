# Dynamic Gallery

Press Space to add a rotating green model behind the rotating red model; Backspace
removes the nearest model. The Rune tick loops over all current exhibits.
Removal uses `remove_at` to create the updated collection. Escape exits. The example limits itself to eight
models; Guppie itself supports up to 1024 live scene instances and 8192 live
model parts, with storage growing as needed.

```sh
vectrune examples/games/guppie/dynamic_gallery/gallery.rune
# Or build a standalone executable:
vectrune build examples/games/guppie/dynamic_gallery/gallery.rune -o dynamic-gallery
./dynamic-gallery
vectrune test examples/games/guppie/dynamic_gallery/gallery.logic.test.rune --type logic
```

Preview needs a compatible GPU and a binary built with the default
`guppie-preview` feature. The native build also needs Rust/Cargo and the platform SDK.
This standalone example is covered by the
[Vectrune Games Source-Available License](../../LICENSE.txt).

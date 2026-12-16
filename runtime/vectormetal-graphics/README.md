# VectorMetal graphics host

Reusable native GPU/window host embedded by the VectorMetal build command.
The compiler stages this manifest, lockfile, host sources and generated
`app.json` into a temporary crate. Do not add application shaders or private
app state here: they belong in the application's Rune declarations.

The `web` target embeds `web.js` and a validated program into a standalone
JavaScript module with a reusable `mount(canvas, options)` interface. It uses
WebGPU; it does not interpret Rune or provide a Canvas 2D fallback.
`web-loader.js` is an optional declarative integration that lets the
application supply its own fallback. Rune-Web pages can declare
`@VectorMetal/name` sources or include it with `vectormetal = true`; it can
also be exported separately for other pages.

This runtime uses the repository's [MIT license](../../LICENSE). See the
[graphics guide](../../knowledge/runtime/vectormetal-graphics.md) for its
declaration contract, platform requirements and integration tests.

# VectorMetal graphics host

Reusable native GPU/window host embedded by the VectorMetal build command.
The compiler stages this manifest, lockfile, host sources and generated
`app.json` into a temporary crate. Do not add application shaders or private
app state here: they belong in the application's Rune declarations.

This runtime uses the repository's [MIT license](../../LICENSE). See the
[graphics guide](../../knowledge/runtime/vectormetal-graphics.md) for its
declaration contract, platform requirements and integration tests.

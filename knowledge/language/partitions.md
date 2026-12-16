# Document Partitions & Partials

Document partitions let large Vectrune applications and games declare contextual
loading boundaries with `@Partition/<name>`. Unlike top-level `import "..."`,
partitioned `.rune` files are **not** loaded eagerly when the root document is
parsed: they remain on disk until the running application loads them, or until a
static site build exports them to partial `.json` files.

## Declaring a partition

Declare `@Partition/<name>` in your root `.rune` document (or any imported file):

```rune
@Partition/hive
source = "chapters/hive/hive.rune"
label = "Chapter 1: The Hive"
preload = false
```

- `source` (required): path to a `.rune` file or directory, resolved relative to
  the declaring file. Inside that partition file, normal `import "..."`
  declarations work as usual when the partition is loaded.
- `label` (optional): human-readable title exposed to loading screens via
  `partition.label(name)`.
- `preload` (optional, default `false`): when `true`, web runtimes may idle-preload
  the partial in the background.
- `path` / `url` (optional): overrides the default `/partials/<name>.json` URL
  (or `@Optimizer partials_path` / `chunk_path` when configured).

## What a partial can contain

A partition is a normal `.rune` document (plus its own imports) that can declare:

- `@Logic/<name>` (`state`, `actions`, `helpers`, `derived`, `computed`, `watchers`)
- `@Sprite/<name>` (SVG vector and PNG raster sprites, inheriting root `@Defs`)
- `@Atlas/<name>`, `@Animation/<name>`, `@Cutscene/<name>`
- `@Sound/<name>` and `@Music/<name>` (inheriting root `@Voice` definitions)
- `@Style/<name>` (injected into `<head>` on load and removed on unload)
- `@Map/<name>`, `@SideMap/<name>`, and `@Data/<name>`

## In-document partials (`@Partial`)

While `@Partition/<name>` loads an external `.rune` file on demand,
`@Partial/<name>` creates a lazy boundary around **one or more sections already
declared in the main document**. The compiler excludes controlled sections from
the eager root bundle and serves or exports them on demand.

```rune
@Partial/PyropeRowanFire
control = friends_fire
type = lazy_image_loader
label = "By the Fire"
preload = false

@Sprite/friends_fire
type = png
src = "scenes/pyrope_rowan_fire.png"
origin = [0, 0]
```

You can also control multiple sections with a list:

```rune
@Partial/CampfireScene
control = [fire_bg, fire_embers]
type = lazy_image_loader
```

- `control` (required): a section name or list of section names in the document
  (e.g. `friends_fire`, `[fire_bg, fire_embers]`, or explicit `Sprite/friends_fire`).
- `type` (optional, default `section`):
  - `lazy_image_loader` (aliases: `lazy_image`, `image`): serves and exports
    controlled raster `@Sprite`/`@Atlas` files as **raw binary images**
    (`/partials/<name>.png`, or `/partials/<name>/<key>.png` for lists) instead
    of base64-in-JSON. The browser runtime decodes them via `Image` +
    `img.decode()` before firing the ready callback, and `partial.unload(...)`
    evicts them from `SpriteCache`.
  - `section` (default): compiles the controlled in-document sections into a
    `/partials/<name>.json` partial payload using the same format as `@Partition`.
- `label`, `preload`, `path`, `url`: same options as `@Partition`.

## Runtime API in `@Logic`

Applications control loading screens, transitions, error recovery, and unloading
directly in `@Logic` using either `partition.*` or `partial.*` (both share the
same runtime registry):

```rune
action enter_chapter_hive:
    loading_partition = "hive"
    mode = "loading"
    call refresh_stage
    partition.load("hive", "on_hive_loaded", "on_partition_error")

action leave_hive:
    partition.unload "hive"

action start_campfire_cutscene:
    mode = "cutscene_loading"
    partial.load("PyropeRowanFire", "on_campfire_ready", "on_campfire_error")

action end_campfire_cutscene:
    partial.unload "PyropeRowanFire"
```

### Statements
- `partition.load(name [, on_ready_action [, on_error_action]])` / `partial.load(...)`
- `partition.unload(name)` / `partial.unload(name)`

### Expressions
- `partition.loaded(name)` / `partial.loaded(name)` — `true` if currently loaded
- `partition.loading(name)` / `partial.loading(name)` — `true` while fetch/load is in flight
- `partition.status(name)` / `partial.status(name)` — `"unloaded"`, `"loading"`, `"loaded"`, or `"error"`
- `partition.error(name)` / `partial.error(name)` — last error message or `null`
- `partition.label(name)` / `partial.label(name)` — declared `label` (or name)
- `partition.list()` / `partial.list()` — all declared partition and partial names
- `partition.active()` / `partial.active()` — currently loaded partition and partial names
- `partition.data(name)` / `partial.data(name)` — `@Data` payload for a loaded partition/partial

When `partition.unload(name)` is called, the runtime removes partition-owned
actions, helpers, state keys introduced by the partition, sprites (evicting baked
canvases/images from `SpriteCache`), audio definitions, cutscenes, styles, and
maps without disturbing core application state.

## Serving, static export, and testing

- **Dev server (`vectrune app.rune`)**: mounts lazy `/partials/<name>.json` routes
  that read and compile each partition from disk on demand.
- **Static site export**:
  ```sh
  vectrune examples/games/sprite2d/eldoria/eldoria.rune -o html --partials-dir dist/partials > dist/index.html
  ```
- **Headless logic tests (`vectrune test ... --type logic`)**: provides an
  on-disk host loader so tests verify partitions start `"unloaded"`, load on
  demand, and unload cleanly (`partitions.<name>.status`).

Runnable example: [`examples/games/sprite2d/eldoria/eldoria.rune`](../../examples/games/sprite2d/eldoria/eldoria.rune)
and [`examples/games/sprite2d/eldoria/chapters/hive/hive.rune`](../../examples/games/sprite2d/eldoria/chapters/hive/hive.rune).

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

## Runtime API in `@Logic`

Applications control loading screens, transitions, error recovery, and unloading
directly in `@Logic`:

```rune
action enter_chapter_hive:
    loading_partition = "hive"
    mode = "loading"
    call refresh_stage
    partition.load("hive", "on_hive_loaded", "on_partition_error")

action leave_hive:
    partition.unload "hive"
```

### Statements
- `partition.load(name [, on_ready_action [, on_error_action]])`
- `partition.unload(name)`

### Expressions
- `partition.loaded(name)` — `true` if currently loaded
- `partition.loading(name)` — `true` while fetch/load is in flight
- `partition.status(name)` — `"unloaded"`, `"loading"`, `"loaded"`, or `"error"`
- `partition.error(name)` — last error message or `null`
- `partition.label(name)` — declared `label` (or partition name)
- `partition.list()` — all declared partition names
- `partition.active()` — currently loaded partition names
- `partition.data(name)` — `@Data` payload for a loaded partition

When `partition.unload(name)` is called, the runtime removes partition-owned
actions, helpers, state keys introduced by the partition, sprites (evicting baked
canvases/images from `SpriteCache`), audio definitions, cutscenes, styles, and
maps without disturbing core application state.

## Serving, static export, and testing

- **Dev server (`vectrune app.rune`)**: mounts lazy `/partials/<name>.json` routes
  that read and compile each partition from disk on demand.
- **Static site export**:
  ```sh
  vectrune examples/games/eldoria/eldoria.rune -o html --partials-dir dist/partials > dist/index.html
  ```
- **Headless logic tests (`vectrune test ... --type logic`)**: provides an
  on-disk host loader so tests verify partitions start `"unloaded"`, load on
  demand, and unload cleanly (`partitions.<name>.status`).

Runnable example: [`examples/games/eldoria/eldoria.rune`](../../examples/games/eldoria/eldoria.rune)
and [`examples/games/eldoria/chapters/hive/hive.rune`](../../examples/games/eldoria/chapters/hive/hive.rune).

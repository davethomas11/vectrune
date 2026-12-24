# Vectrune CLI Runtime

This page summarizes the current CLI surface visible from `src/main.rs` and user-facing docs.

## Primary usage

Common entrypoints include:
- `vectrune <script.rune>`
- `vectrune <script.vect>`
- `vectrune <script.vectrune>`
- `vectrune -` to read a script from STDIN
- `vectrune <script.rune> --calculate <expr>`
- `vectrune <script.rune> --transform <spec>`
- `vectrune <script.rune> --merge-with <spec>`
- `vectrune --ai <prompt>`

## Local web previews

`vectrune SOURCE -o web` starts a server until Ctrl-C. Rune-Web and
Rune-Mobile-Web sources use their normal application server. A VectorMetal
graphics source is compiled and displayed in a full-window canvas, with an
error message if WebGPU is unavailable. For example:

```sh
vectrune examples/vectormetal/graphics/header-starfield.rune -o web
```

Open `http://127.0.0.1:3000/`. Other Rune documents and JSON, XML, or YAML
inputs (selected with `-i json`, `-i xml`, or `-i yaml`) are shown as a
readable, escaped document; `?format=json`, `?format=xml`,
and `?format=yaml` return the same converted document as the corresponding CLI
output. VectorMetal previews also support these query formats. Unknown formats
return HTTP 400. This viewer exposes the document contents, including any
secrets in it: use `--host`/`--bind` to expose it beyond localhost only when
that is intended. `--port` changes the port and `--watch` reloads changed
sources in watched directories. Rune-Web retains its normal host and port
configuration. The `.vect` and `.vectrune` prototype script formats do not
support this document output mode.

## Rune-Web and game HTML exports

`-o html` embeds the browser runtime in the HTML by default. Pair
`--runtime-dir DIRECTORY` with `--runtime-url URL_PATH` to write a separate,
content-hashed runtime file and reference it from each exported page. See the
[Rune-Web guide](../language/rune-web-guide.md#share-the-runtime-across-html-exports)
for a runnable example and subpath hosting instructions.
Rune-Web `@VectorMetal/name` sources are compiled at server startup or HTML
export. Their generated modules are embedded by default, or written as
content-hashed program modules importing a shared VectorMetal engine when these
flags are set.

Sprite2D, Pixel, Pixel 3D, ASCII Animator, and Guppie exports use the same flags. For example,
`vectrune examples/games/sprite2d/evergreen/evergreen.rune -o html --runtime-dir _site/assets/runtime --runtime-url /assets/runtime/ > _site/evergreen.html`
writes Evergreen's HTML and the shared Sprite2D and Rune-Web bundles. Create
`_site` before redirecting the HTML into it.

For a Pixel 3D HTML export, add `--game-bundles` to the shared runtime options to publish separate content-hashed scene and game logic scripts. Standalone games and embedded sessions can share these files. Both runtime options are required.

For Guppie Pong, include the fallback and alternate renderer switches:

```sh
mkdir -p _site
vectrune examples/games/guppie/pong/pong.rune -o html \
  --show-web-fallback --show-alternate-renders \
  --runtime-dir _site/assets/runtime --runtime-url /assets/runtime/ > _site/pong.html
python3 -m http.server 8000 --bind 127.0.0.1 --directory _site
```

Deploy every referenced runtime asset at the matching URL. Shared Guppie
exports separate the host, worker, audio, shared input adapter when used, and selected renderer engines from
game-specific logic and configuration. VectorMetal program modules share the
same engine as Rune-Web exports. Without the paired flags, HTML remains
self-contained.

`--preview-map JSON_FILE` maps preview source paths to prebuilt, root-relative
URLs in Rune-Web HTML and exported route chunks. Omit the flag to embed the
preview HTML. Paths in the map are relative to the JSON file unless absolute.

## Tiny Rune

`vectrune tiny check app.rune` checks the Tiny Rune compiler profile. `vectrune tiny build app.rune` writes a Docker context with a Linux executable, a macOS executable with `--target macos`, a Windows x64 executable with `--target windows`, or an ARM64 QEMU kernel with `--target kernel`. Both commands default to Linux ARM64. Use `--arch native` to select the CPU architecture of the running Vectrune binary and `-o DIR` to set the build output directory. See [Tiny Rune](tiny-rest.md) for build commands and the supported profile.

## VectorMetal

`vectrune build examples/vectormetal/sum.rune` detects the VectorMetal app type
and builds for the current host OS and architecture. The output defaults to
the source path without its extension; use `-o PATH`, `--target`, or `--arch`
to select another output or target. Existing output is rejected unless `-f`
or `--force` is supplied; replacement happens only after a successful build.
The source file itself cannot be the output.
VectorMetal and experimental Guppie are supported; other app types produce an
explicit error.

## Guppie

```sh
vectrune examples/games/guppie/pong/pong.rune
# Browser preview or self-contained 2D HTML:
vectrune examples/games/guppie/pong/pong.rune -o web
vectrune examples/games/guppie/pong/pong.rune -o web --show-web-fallback --show-alternate-renders
vectrune examples/games/guppie/pong/pong.rune -o html > pong.html
vectrune examples/games/guppie/pong/pong.rune -o html --show-web-fallback > pong-with-fallback.html
# Preview a 3D model scene:
vectrune examples/games/guppie/model_gallery/gallery.rune
# Preview dynamic model collections:
vectrune examples/games/guppie/dynamic_gallery/gallery.rune
# Or build a standalone game:
vectrune build examples/games/guppie/pong/pong.rune -o pong
# Equivalent: vectrune guppie build examples/games/guppie/pong/pong.rune -o pong
./pong
```

Native Guppie builds report validation, logic, UI, scene/shader, and native
compiler stages on stderr. Existing output paths are rejected before game
logic compilation unless `-f` or `--force` is supplied. For example, rebuild
with `vectrune build examples/games/guppie/pong/pong.rune -o pong --force`;
the old executable remains in place if the build fails. If a local checkout uses newer features than the executable on your
PATH, rebuild the executable from that checkout before building the game.

Browser output defaults to WebGPU in a secure context. Both web preview and
HTML export require `--show-web-fallback` to expose the declared Canvas 2D
fallback, or `--show-alternate-renders` to expose named alternate renderers.
Alternates may supply state-dependent keyboard and gamepad overrides; the Pixel
3D Pong view maps Left/Right and the horizontal stick to paddle movement while
playing. Browser Guppie also supports touch; native remains keyboard-only.
Guppie web preview reports compilation and packaging stages on stderr before
the server starts; HTML export remains suitable for redirecting to a file.
The GPU 3D alternate also requires WebGPU; ASCII and Pixel alternatives can
be selected manually if it is unavailable.
Guppie browser output supports experimental 2D and 3D scenes; 3D requires
WebGPU and has no Canvas 2D fallback. `--watch`
and native runtime/target options are not supported. Audio starts after a user
gesture. See [GPU graphics](vectormetal-graphics.md#guppie-experimental).

The direct command runs the experimental 2D and 3D Guppie profiles in process using
interpreted logic and the native GPU/audio host; it does not invoke Cargo or
write a game executable. It requires a compatible GPU and a Vectrune binary
built with the default `guppie-preview` feature. It reports validation, logic,
scene, and interpreter setup progress on stderr before opening the window.
Dynamic 3D collections use the
same bounded native profile as standalone builds. Preview accepts one file,
not stdin or `--watch`.

Both commands default to the host OS/architecture and source path without its
extension (or `.exe` on Windows). `--target linux|macos|windows` and `--arch x86_64|arm64` select other
targets, subject to the installed Rust target, linker and platform SDK. They
never overwrite an existing output. The executable contains ahead-of-time
compiled game logic and a wgpu/winit window; its audio uses QuickJS. Run
`./pong --licenses` for the embedded font notice. The native profile and its
limitations are described in [GPU graphics](vectormetal-graphics.md#guppie-experimental).
The native [3D model gallery](../../examples/games/guppie/model_gallery/README.md)
uses the same build command; its state-bound camera and Pixel 3D model
subset are documented in the [3D profile](vectormetal-graphics.md#pixel-3d-models-in-guppie).
For a playable example, build
`examples/games/guppie/crystal_run/game.rune`; its README documents controls and
the current fixed-instance limitation.

`vectrune vectormetal check app.rune` validates the experimental portable
integer instruction profile. `vectrune vectormetal build app.rune --arch
x86_64 -o app` compiles a Linux executable using an external C compiler.
Use `--target macos` to build a macOS executable with Clang and the macOS SDK.
For either target, `--arch arm64` selects ARM64; `--arch x86_64` selects Intel.
Linux remains the default target. See [VectorMetal](vectormetal.md) for
semantics, toolchain requirements, and a runnable example.

Documents with `@Window` select the experimental GPU graphics profile:
`vectrune vectormetal build examples/vectormetal/graphics/starfield.rune
--target macos --arch arm64 -o starfield`. Graphics builds require Cargo and the
selected Rust target/platform SDK, not `--cc`; `check` validates their
declarations and WGSL without a GPU. See [GPU graphics](vectormetal-graphics.md).
`vectrune vectormetal web app.rune -o app.js` validates a graphics document and
exports a standalone WebGPU ES module. It requires a WebGPU-capable browser
and does not include a Canvas 2D fallback. `vectrune vectormetal web-loader
-o loader.js` exports the optional declarative Rune-Web loader; the page supplies
its own fallback element or module.

Both build profiles report stages on stderr using the AI thinking spinner,
including compilation/linking and (for graphics) waiting for the cache lock.
When animation is unavailable, plain messages replace the spinner. Compiler
diagnostics are preserved; stdout still ends with `Built OUTPUT` on success.

## Editor workflow

Install syntax highlighting for `.rune` documents and
[`.vect` scripts](../language/vect-scripts.md#editor-support) from the
[VS Code extension](../../rune-vscode/README.md) or
[IntelliJ IDEA plugin](../../intellij_plugin/README.md). IntelliJ IDEA also
lists sections and their unindented assignments in the Structure tool window.
Both editor builds read `editor_keywords` from the
[language reference](../reference/library.json) and generate builtin and alias
lists from the same reference inventory that feeds the teaching site.

Open [the sample REST app](../../examples/testing/app.rune) to try the editor
support. With the CLI on your PATH, run these commands from the repository
root in the editor terminal.

```sh
vectrune check examples/testing/app.rune
vectrune test examples/testing/api.test.rune
vectrune examples/testing/app.rune --watch
```

The server uses loopback and port 3000 by default. Visit
`http://127.0.0.1:3000/health` and stop the server with Ctrl+C.

## Local add-on testing

From the consuming project, link a directory that contains a `vectrune.toml`.
The alias defaults to the native owner, the package name, or the directory name.
Use `--name ALIAS` to choose another alias.

```sh
vectrune deps install ../my-addon
# In app.rune: import "pkg:my-addon/helpers.rune"
vectrune deps info my-addon
vectrune deps remove my-addon
```

The next run reads Rune files from the checkout, including uncommitted changes.
If the checkout declares Git dependencies, install those dependencies from the
checkout so its own lockfile and cache are ready.

For a native add-on on macOS or Linux, supply the built library. Either form
below registers the package and asks you to approve the library in one step.

```sh
vectrune deps install ../my-addon --library ../my-addon/target/debug/libmy_addon.dylib
vectrune deps install ../my-addon/target/debug/libmy_addon.dylib --manifest ../my-addon/vectrune.toml
```

Use `--sha256 DIGEST` for non-interactive approval. Rerun the install command
after rebuilding the library. The direct-file form resolves package-relative
paths from the containing directory of the supplied manifest.

Vectrune keeps links and their native approvals in the user's Vectrune data
directory. An install by path leaves the consuming project's `vectrune.toml`
and `vectrune.lock` untouched. Use `--override` to use a local checkout under an
already pinned alias. Removing that local record restores the pinned package.
Remove local records before using `deps install --locked` or a signature policy.

Add `--global` (or `-g`) to install into the user-wide scope. A package with a
declared tool can then be invoked from any directory. Rune `pkg:` imports use
the consuming project's scope.

```sh
vectrune deps install ../my-addon --global
vectrune deps global list
vectrune deps global remove my-addon
```

`deps remove ALIAS` acts on the current project. Both removal forms accept a
local or versioned alias and leave the add-on checkout and library on disk.
`deps list PACKAGE` continues to list catalog versions.

Try a Rune link with a scaffolded add-on and a new consumer.

```sh
demo="$(mktemp -d)"
vectrune deps init demo-addon --project "$demo/demo-addon"
mkdir "$demo/app"
cd "$demo/app"
vectrune deps install ../demo-addon
printf 'import "pkg:demo-addon/demo-addon.rune"\n@App\ntype = REST\n' > app.rune
vectrune check app.rune
vectrune deps remove demo-addon
```

## Package commands

On macOS and Linux, add a `[command]` table to a Rune package to wrap an
existing executable. This table can live alongside ordinary Rune exports.
One package alias can select either `[command]` or `[native.tool]`.
Here is the [print-message example](../../examples/packages/print-message/vectrune.toml).

```toml
[command]
program = "printf"
description = "Print one message as plain text"
args = ["%s\n", { option = "message" }]
timeout_ms = 2000
max_output_bytes = 4096
```

Run from a consuming project next to the `print-message` checkout.

```sh
vectrune deps install ../print-message
vectrune command approve print-message /usr/bin/printf
vectrune print-message --message "Hello from an add-on"
vectrune command status print-message
vectrune command revoke print-message
```

`program` identifies the expected executable for review. The operator selects
its absolute path. `args` contains up to 128 literal strings or inline tables
with one `option` key. Each option becomes a required long flag and is passed
as one argument at its declared position. Option names start with a lowercase
letter. Values cannot start with a dash. Vectrune passes the argument vector
directly to the executable. The process inherits the caller's working
directory and permissions, receives no stdin, and starts with only
`PATH=/usr/bin:/bin` in its environment.

The wall-clock deadline is 1–300,000 ms. The combined stdout and stderr cap is
1–8,388,608 bytes. On successful collection, both streams are written and the
exit code is forwarded. A timeout, interrupt, or output error stops the
process group and discards buffered output. Executables and their own
dependencies run with the operator's permissions. Protect the approved path
against replacement.

Use `--global` on the install and approval commands for a user-wide alias.
The project alias takes precedence. Approval is local, pins the selected
executable's SHA-256, and binds the installed package and command declaration.
Changes require fresh approval. For non-interactive approval, pass a reviewed
digest with `--sha256 DIGEST`. `vectrune command inspect /absolute/executable`
reports the digest without launching the executable.

## Git dependencies (experimental)

The native CLI installs direct and transitive Git dependencies. Git is required.
Use a short name from the [official catalog](https://vectrune.com/artifacts/):

```sh
vectrune deps add health
vectrune deps add kafka --version 0.1.0 --global
```

A catalog install records the Git URL and exact commit in the manifest,
installs the package, and updates the lockfile while preserving previously
locked revisions. The default catalog is
`https://vectrune.com/artifacts/index.json`. Select another v1 catalog for
a command with `--repository INDEX_URL`. The default version comes from
the selected catalog. A locked restore uses the recorded Git sources.
`deps list PACKAGE` lists available versions newest first and marks the
catalog default. It uses the same `--repository INDEX_URL` option and works
outside a project.

For the official catalog, submit each package as
`teaching_website/artifacts/packages/<id>.json`. Copy an existing entry as
a starting point, match the filename to the lowercase package ID, and list the
published release's exact commit. Run
`python3 teaching_website/artifacts_metadata.py` before opening the pull
request. The Pages build produces the public v1 index and catalog cards from
these files.

For a direct Git URL, declare the dependency first and then install it:

```sh
vectrune deps add https://github.com/davethomas11/vectrune-health.git --tag v0.1.0
vectrune deps install
```

`deps add` writes `vectrune.toml`. Pass a tag or full commit (`--rev`). The
default alias comes from `[native].owner`, then `[package].name`, then the
lowercase Git repository basename without `.git`. Use `--name` to override it.
For Git URLs without `--name`, `add` fetches the selected revision to read
its metadata. Catalog packages use their catalog ID as the default alias.
`deps install` creates `vectrune.lock` if absent, or installs the exact locked
commits. `deps install --locked` requires an existing matching lockfile.
After editing dependencies or deliberately moving a tag, run `vectrune deps
update` to resolve **all** declared tags and revisions again. The project
cache lives at `.vectrune/packages/` next to `vectrune.toml`. Commit the
manifest and lockfile and ignore the cache. `deps` uses the nearest parent
manifest by default, or the current directory for a new project. `--project`
selects a directory explicitly. Cached files are checked against the lockfile's
SHA-256 tree digest when imported; installation and compilation fail on
integrity errors. Package archives use LF by default across hosts and respect
line endings explicitly set by package attributes. Git sources support `https://`, `ssh://`, and `file://`;
URLs must not contain passwords. Git credentials are supplied by the user's
Git configuration, not the manifest. Git terminal prompts are disabled.
Query strings and fragments are not accepted; `file://` is local only.

Rune files can import a package with `import "pkg:vectrune-health/health.rune"`.
Package names do not namespace section names. Two different installed package
instances defining the same section cause an error; local sections can still
override package sections under the normal import merge rules. A package's
`pkg:` imports use the aliases in its own manifest. Package-relative imports
cannot escape the package. Graphs are limited to 32 levels and 256 package
instances and cycles fail. Lockfile version 2 records each dependency path;
version 1 direct-dependency locks continue to work and `deps update` upgrades
them. Package imports currently use Git and the native Rune loader. Bare
`import "pkg:alias"` loads a declared native package contribution on supported
REST CLI hosts. `.vect` and WASM do not resolve package imports.
Installed Rune code should be trusted before running it: no sandbox is
provided for application code.
Formatting project files skips the installed package cache.
Native REST and GraphQL servers support scheduled
[`@BackgroundJob`](background-jobs.md) declarations. REST also supports
receiver jobs and operator-approved [native packages](native-extensions.md)
in single- and grouped-app mode. `vectrune native approve ALIAS LIBRARY`
shows the digest and prompts for approval. Use `--sha256 DIGEST` for scripts
and CI. `native status ALIAS` and `native revoke ALIAS` use the same scope. Output
and inspection modes can read imported declarations without loading a library.
An installed native dependency with a tool can run as
`vectrune <dependency-alias> <options>` from its consuming project.
`vectrune <dependency-alias> --help` lists the package's options.
The CLI opens the tool on loopback using the project's native approval.
Installing a native package from a catalog installs its Rune sources and
manifest. Obtain the library from the matching release or build it locally,
then approve it for the selected project or global scope.

To start an add-on, run `vectrune deps init my-addon`. The starter includes
a manifest, a sample Rune route, a README, a smoke test, a Rune-Web usage
guide, and GitHub workflows for guide publishing and catalog updates.
Pass `--project DIR` to name the new directory explicitly or
`--mit-license "Your Name"` to add an MIT license with that copyright holder.
See the [package authoring steps](packages.md#authoring-a-package) to run the
test and preview the guide.

Use `--global` (`-g`) with `deps add`, `deps install`, `deps update`, and
`deps info` to manage a separate user-wide project. Its manifest, lockfile,
and cache live under `~/.vectrune/global/` (under `%USERPROFILE%` on Windows).
Use `--global` with `native approve`, `native status`, and `native revoke`
for those packages. The CLI discovers global package tools from any directory.
Core commands, existing files, and project dependency aliases take precedence.
Rune `pkg:` imports resolve through the importing project's lockfile.

Packages may optionally include author, version, compatibility and export
metadata in their `vectrune.toml`; inspect installed metadata with
`vectrune deps info health` or a transitive path such as
`vectrune deps info outer/inner`. Inspection checks cached integrity and the
selected declaration chain, not signatures. Compatibility and exports are currently
informational, not enforced. See the [package metadata guide](packages.md) for
the format, validation rules, and authoring example.
Optionally add `--signer FULL_PRIMARY_KEY_FINGERPRINT` to require an OpenPGP
signature. The author key must already be independently verified and present
in the local GnuPG keyring. Signed dependencies are fetched and reverified on
every install, including cached installs; see the [signature guide](packages.md#optional-openpgp-signature-verification)
for tag and commit rules, transitive trust limitations, and offline behavior.
Use `vectrune deps install --locked --require-signed` or
`vectrune deps update --require-signed` to require a signer and verify the
signature for every dependency edge. The flag is per invocation and does not
provide a consumer-approved transitive signer allowlist.
For a consumer-controlled graph-wide allowlist, supply one or more
`--trusted-signer FULL_PRIMARY_KEY_FINGERPRINT` flags to `deps install` or
`deps update`. This also requires every edge to be signed. The flags apply
only to that invocation and do not authorize native code.

For a runnable local example on macOS or Linux:

```sh
demo="$(mktemp -d)"
mkdir "$demo/library" "$demo/app"
git -C "$demo/library" init -q
printf '@Config/shared\nvalue = hello\n' > "$demo/library/shared.rune"
git -C "$demo/library" add shared.rune
git -C "$demo/library" -c user.name=Example -c user.email=example@example.invalid commit -qm initial
git -C "$demo/library" tag v1
cd "$demo/app"
vectrune deps add "file://$demo/library" --name shared --tag v1
vectrune deps install
printf 'import "pkg:shared/shared.rune"\n@App\nname = Example\n' > app.rune
vectrune app.rune -o json
```

Experimental persistent storage commands are `vectrune db` and `vectrune events`.
They support direct files, named datasource configuration and remote standalone
servers. See [Rune DB and Vect Event](storage.md) and
[`examples/data/storage/`](../../examples/data/storage/README.md).

## Mobile Web (source builds)

`vectrune examples/rune-mobile-web --build android|ios` packages a
`rune-mobile-web` frontend into a debug APK or unsigned iOS Simulator app.
`--export android|ios --build-dir <directory>` hands off an editable native
project without installing dependencies or requiring SDKs. `--prepare-only`
with `--build` skips native tooling. See [Rune Mobile Web](mobile-web.md) for
platform prerequisites, generated-directory protections and signing limitations.

## Apple TV tooling (experimental)

`vectrune tvos` wraps a Pixel-3D game for Apple TV. `check`, `init` and `icon`
run on any OS; everything else needs macOS, Xcode, the Rust targets
`aarch64-apple-tvos` and `aarch64-apple-tvos-sim`, and (to run on hardware) a
paired Apple TV. Commands run from a Vectrune checkout unless
`--runtime-source` or `--runtime-libs` points at the TV runtime.

```sh
vectrune tvos doctor                       # verify Xcode, targets, signing, pairing
vectrune tvos check game.rune              # can the TV runtime run this game?
vectrune tvos init game.rune               # write tvos.toml (team and device auto-detected)
vectrune tvos deploy                       # check, bundle, build, install, launch
vectrune tvos watch                        # redeploy whenever .rune files change
vectrune tvos stats --seconds 20           # fps, frame timings and memory from the TV
vectrune tvos logs                         # stream the game's console output
vectrune tvos pull-saves -o saves          # copy saved progress from the TV
vectrune tvos reset-saves                  # delete saved progress and relaunch
vectrune tvos package                      # archive and export for App Store Connect
vectrune tvos icon art.png -o Assets.xcassets
```

`tvos.toml` (beside the game or in the working directory, or `--config FILE`)
holds `game`, `name`, `bundle_id`, `team`, `device` (name or identifier), `icon`,
`build_dir`, `runtime_source` and `runtime_libs`; unknown keys are rejected,
relative paths resolve against the file, and command-line flags override it.
Without `team` the only keychain signing team is used; without `device` the
only paired Apple TV is used. Generated output lives in `build/tvos`
(`project/`, `derived/`, and a cached `runtime/` that is built once).
If the native runtime source changes, refresh the cache with
`vectrune tvos build-runtime --source native/tvos/runtime -o build/tvos/runtime`
before deploying again.

- `bundle GAME [-o DIR]` writes only the Xcode project (host, `game.js` from the
  compiled game, asset catalog, runtime libraries) without building it.
- `icon` produces a tvOS brand-asset catalog (layered app icon, App Store icon,
  top shelf images) from one image; `bundle`/`deploy` use `icon` from
  `tvos.toml` or a placeholder tile.
- `stats` and `logs` relaunch the app attached to the console. The host logs
  `Rune stats: fps=… sim_ms=… native_ms=… memory_mb=…` every three seconds.
  `Rune detail` also reports ticks per frame and scheduler, simulation-step,
  scene-transfer and HUD timings; `Rune audio` reports output and dropped commands.
- Saves live in the app's `Library/Caches/RuneSaves`, which tvOS may purge under
  storage pressure; they are flushed whenever the app leaves the foreground.
  `reset-saves` launches with `RUNE_TV_RESET_SAVES=1`.
- `package` archives, then exports with the `app-store-connect` method; export
  needs an App Store Connect record and distribution profile for the bundle ID.
- A sleeping Apple TV refuses launches; wake it and rerun.

The lower-level commands remain for existing projects: `devices`,
`build --project P --scheme S [--device D] --derived-data DIR` and
`run --app APP [--device D]` (device defaults to `tvos.toml`, then the only
paired Apple TV). `build-runtime --source DIR -o DIR` builds the device and
simulator runtime libraries. See the
[Apple TV discovery](../../documents/feature/apple_tv/discovery.md); declare TV
navigation with the [`@TV` profile](pixel3d.md).

Native TV music uses the selected song's reverb, delay and chorus settings.
Omitted parameters use defaults; omitted effects remain off. The TV effects are
native approximations, not identical to Web Audio: effect tails are cleared on
track changes, and some browser parameters and crossfade behavior are not
implemented. Unsupported native effect ranges are reported as errors.

## ASCII Animator (v0.3.12)

`vectrune ascii generate --text "Hello!" -o animation.rune` creates a runnable
starter animation. `vectrune ascii image photo.png --width 80` converts an image
to ASCII, and `vectrune ascii text "Hello"` renders a character banner.
For GIF playback use `ascii image animation.gif --play` (Space pauses;
Q/Esc/Ctrl-C exits). Use `ascii image animation.gif --rune -o animation.rune`
to export a self-contained runnable app with composited frames and 60 Hz
quantized GIF delays. Both modes loop continuously; animation limits are
120 frames, 80 output rows and 8 MiB ASCII frame data. Default GIF output
remains the first frame. `--play --frames N` bounds simulation ticks and
cannot be combined with `--rune` or file output.
Text accepts `--font bitmap|compact|double`, `--char` for filled pixels,
and `--background` for empty pixels/spacing (single printable ASCII characters).
Generators write to stdout unless `-o <new-file>` is provided; existing files
are never overwritten. These commands need no example directory.
Example apps remain ordinary Rune files, not embedded assets; there is no
`ascii demo` or `ascii list` command.
`vectrune ascii run <entry.rune>` runs a custom terminal app;
`vectrune <entry.rune>` also launches `@App type = ascii-animator` directly.
Q, Esc and Ctrl-C restore the terminal and exit.

`ascii run` accepts `--frames N` for bounded playback and
`--plain` to print only the final frame without ANSI codes or delays
(default one tick). `--keys Enter,ArrowLeft` supplies one key per tick and
requires plain mode. Interactive output requires a real terminal; redirected
execution must use plain mode. `--mute` disables declared synth tones without
opening an audio device, and also works for direct ASCII file execution.
Plain mode is always silent. See [ASCII Animator](ascii-animator.md).
Command-mode apps declare `@AsciiAnimator command = action`; Enter submits typed
text, Backspace edits, Ctrl-U clears, and Esc/Ctrl-C exits (Q is ordinary text).
Plain captures can repeat `--commands "text"` once per tick; this requires a
command-mode app and cannot be combined with `--keys`.
Try the complete [Borrowed Mornings adventure](../examples/borrowed-morning.md).

## Offline manuals

Release archives include `man/man1/vectrune.1` and
`man/man7/vectrune-language.7`. The Homebrew formula installs them for
`man vectrune` and `man vectrune-language` on macOS and Linux. Older releases
without bundled pages remain installable, but do not provide these manuals.
Windows archives contain the same pages; Windows does not include a man viewer.
CLI/runtime behavior is unchanged.

The renderer is `teaching_website/generate_man_pages.vect`. Its Python launcher
only collects the shared inventory through `reference_inventory.py`, queries
the release binary for version/help, and creates output directories. Formatting,
content selection and roff escaping execute in `.vect`. The language manual
uses `knowledge/reference/library.json` plus extracted frontend command metadata;
the CLI manual uses the binary's recursively collected help. Runtime labels,
examples, parameters, defaults and limitations are retained.

`man vectrune-language` includes portable object property shorthand, replication
and grid generators, local templates, `with`/`all` overlays, `objects[]id`
lookup/update syntax and compound assignments. The website's **Language and
documents** library chapter uses the same entries and examples, including runtime
availability, independent-copy behavior and missing-match rules.

From a checkout with a built CLI:

```sh
python3 teaching_website/build_man_pages.py --binary target/debug/vectrune --output dist/man
man ./dist/man/man1/vectrune.1
man ./dist/man/man7/vectrune-language.7
```

Release CI generates once on a native Linux host from the checked-out release
tag, then bundles identical pages with every platform binary. It does not execute
cross-compiled binaries for documentation generation. No generation tools are
required during Homebrew installation. The public website may describe a newer
version; the bundled manuals describe the installed release. Tests:
`python3 tests/browser/test_man_pages.py`.

## Local development install helpers

The repository includes checked-in install helpers for repeat local development installs:
- `install-dev.sh` — zsh-oriented local install for macOS/Linux-style environments
- `install-dev.ps1` — Windows PowerShell local install

Current `install-dev.ps1` behavior:
- builds the local repository in release mode with Cargo
- copies `target/release/vectrune.exe` into `$HOME\.local\bin`
- adds `$HOME\.local\bin` to the user's Windows `PATH` unless `-NoPathUpdate` is supplied
- creates a `v.cmd` shim in the same directory so `v` works as a short command in PowerShell and `cmd.exe`

Example Windows usage:

```powershell
Set-ExecutionPolicy -Scope Process Bypass
.\install-dev.ps1
vectrune --version
v --version
```

## Common flags

Current top-level flags include:
- `-i`, `--input` — input format
- `-o`, `--output` — output format
- `--path` — request path to render when using `-o html` (defaults to `/`)
- `--calculate` — run a calculation expression
- `--transform` — run a transform expression
- `--merge-with` — merge another input/document
- `-l`, `--log-level` — set log level
- `--ai` — send a prompt to local AI integration
- `--model` — select the model for `--ai`
- `--env <PROFILE>` — select a declared `@Environment` profile for a single Rune app.
- `--env-file <PATH>` — load a dotenv file relative to the working directory, overriding any profile. File values override the inherited process environment. See [environment variables](../language/core-language.md#environment-variables).
- `--host <HOST>`, `--bind <HOST>` — override the listen address for server runtimes. Use `0.0.0.0` to listen on all IPv4 interfaces.
- `--lan-invites[=<IPV4>]` — with `--bind 0.0.0.0`, print the LAN URL at startup and use it for StaticMesh links generated from `0.0.0.0` or a loopback address over HTTP. Supply an IPv4 address after `=` to override discovery. Applies to a single served Rune-Web app.
- `-p`, `--port` — override app port for server runtimes
- `--secondary-app <RUNE_PATH>` — launch an independent HTTP app alongside the primary; repeat for more apps. Each uses its configured port. Host/port overrides apply only to the primary. Ctrl-C stops the group; `--watch` reloads it. Export/transform/script execution flags cannot be combined with this option.
- `-w`, `--watch` — watch for file changes and automatically restart the server (development mode)

## Merging documents with `--merge-with`

`--merge-with '<base-file>@<selector>'` applies values from the primary input document to a base Rune, JSON, YAML, or XML document. Input and output formats remain independently selectable with `-i` and `-o`.

Selectors use dot-separated object paths, `(a|b)` alternatives, `[]` wildcards for array items or object values, and merge instructions:

```text
(KEY_FIELD=TARGET on VALUE_FIELD from SOURCE_PATH)
(VALUE_FIELD from SOURCE_PATH)
```

`SOURCE_PATH` is a root-relative dot path in the input document. For example:

```bash
vectrune -i yaml ips.yaml \
  --merge-with 'config.yaml@environment.(preview|prod).[].(name=allowedIps on value from Ips)' \
  -o yaml
```

Wildcards can be chained to traverse nested arrays, for example `services.[][].(name=selected on value from data)`. Direct field instructions such as `config.(keys from api.keys)` copy the source value to the selected object. Updates replace values rather than append. Existing destinations must have the same JSON type as the source; absent destination fields are created. Missing source paths, malformed selectors, type conflicts, and selectors with no matching targets fail explicitly. Nonmatching alternatives/items are skipped if another target matches; empty source arrays are valid. A root-level instruction can populate an empty object base, for example `(settings from settings)`.

XML documents use the outer element as a wrapper. Repeated sibling elements become arrays, leaf text becomes strings, empty elements become null, attributes are represented as `@name` fields, and mixed element text is stored in `$text`.

## Rune file loading behavior

For Rune input, the CLI now performs an import-aware pre-parse load step.

Current behavior:
- a script path may point to a single `.rune` file or a directory of `.rune` files
- top-level `import "..."` declarations inside Rune files are resolved before parsing
- imported directories load direct child `.rune` files in sorted filename order
- imports are resolved relative to the importing file
- when sections overlap, imported content is merged first and the importing file is merged after it

## Testing multiple apps

`vectrune test [PATH]` treats a directory as one project and merges its
Rune files. Omit `PATH` to use the current directory.

To keep independent apps' routes, constants, and fixtures separate, repeat
`--app PATH` once per app. Each path can be an app directory or a Rune entry
file. Relative paths resolve from the current directory.

```sh
vectrune test --app examples/testing --app examples/language/objects/objects-api.test.rune --json
```

The command checks each selected project before it runs tests. It runs the
suites in the supplied order and emits one combined report with test names
in the form `PATH::TestName`. Use `--filter` to match the test name within
each suite. `--list`, `--type`, and `--watch` apply to all selected apps.

## Formatting Rune files

`vectrune fmt <entry-or-directory>` formats the entry and its imports;
`--check` reports changes without writing and exits 1 when formatting is needed.
`--line-width <characters>` defaults to 100 and accepts integers of at least 20.
Long top-level JSON object assignments are expanded into four-space
indented fields, recursively wrapping nested objects and arrays to fit the target.
Top-level arrays that contain objects or arrays (for example `@TV` `modes = [...]`)
wrap one element per line too, including when written across several lines; arrays
of scalars stay inline. Object keys keep their source order.
Logic objects, arrays and calls containing collections also wrap, including
dynamic values such as HUD meters and enemy definitions. Balanced logic
expressions continue across lines; quoted brackets do not affect continuation.
Long `@Logic` ternary assignments and `if` conditions may also wrap at
ternary or boolean operators. When the right-hand side fits, a long assignment
may wrap after `=`. Continuation lines are indented beyond the original line.
Formatting checks the parsed document and logic tokens before writing, preserving
quoted text, ordered brace declarations and executable expressions. Brace
blocks, including headers with attributes, remain verbatim. Long strings, scalar expressions and
opaque view/style/source blocks can exceed the target width.
For example, format Rune Crypt's touch controls with:

```bash
vectrune fmt examples/games/pixel-3d/rune_crypt --line-width 100
vectrune fmt examples/games/pixel-3d/rune_crypt --check
```

The limit is a target, not a hard cap: individual strings, comments, expressions
without supported break points, views, styles and embedded source are not split.
Existing multiline JSON assignments and supported logic expressions are
reformatted to the selected width. Line endings are preserved. Every changed file
is reparsed and compared before any writes; semantic differences fail explicitly.
Implementation: [`src/cli/formatting.rs`](../../src/cli/formatting.rs).
Rust callers of `format_source` must handle its `Result<String, ParseError>`;
incomplete continuations are reported instead of silently consuming lines.

## Development mode: hot reloading with `-w` / `--watch`

When running a Vectrune app in server mode (REST, GraphQL, etc.), the `-w` flag enables automatic file monitoring:

**Usage:**
```bash
vectrune app.rune -w -p 3000
vectrune app.rune -w -l debug --host 0.0.0.0
```

**Behavior:**
- A background file watcher monitors the app directory and subdirectories
- Detects changes to `.rune`, `.json`, and `.yaml` files
- When changes are detected, logs "Changes detected. Preparing to restart..."
- User must manually restart the server (Ctrl+C and re-run the command) to apply changes

**Implementation:**
- Cross-platform file system monitoring via `notify` crate (FSEvents on macOS/Linux, ReadDirectoryChangesW on Windows)
- Background thread spawned during server startup
- Non-blocking notifications to allow server to continue handling requests while monitoring

**Common workflow:**
```bash
# Terminal 1: Start app with watch mode
vectrune ./app.rune -w -p 3000

# Terminal 2: Edit files
# Edit app.rune, routes, schemas, etc.

# Back in Terminal 1: See "Changes detected..."
# Press Ctrl+C
# Run the command again to restart with new code
```

## `.vect` prototype script behavior

The CLI now supports a separate prototype script format for interactive execution:

- a single `.vect` file can be run directly with `vectrune <script.vect>`
- `.vect` files do **not** go through the Rune document loader
- `.vect` execution is currently interactive and has direct access to stdin/stdout
- current prototype syntax includes:
  - `stdio -> "text"`
  - `.. "continued text"`
  - `name <- stdio`
  - `stdio -> "Hello {name}"`
  - `if ...:`, `else if ...:`, `else:`
  - `repeat from line N`

Current prototype constraints:
- `.vect` execution currently supports one file at a time
- `.vect` does not support `--input`, `--output`, `--calculate`, `--transform`, or `--merge-with`
- `.vect` is intentionally separate from `.rune` app/runtime loading

## `.vectrune` prototype behavior

The CLI also supports a higher-level prototype natural-language surface:

- a single `.vectrune` file can be run directly with `vectrune <script.vectrune>`
- `.vectrune` files compile through a deterministic language engine into executable statements for the shared runtime
- the current engine is English-only and rule-based
- the current supported intent is a weight-timeline survey that asks for birth year, collects `age=weight` points, and renders an ASCII graph

Current prototype constraints:
- `.vectrune` execution currently supports one file at a time
- `.vectrune` does not support `--input`, `--output`, `--calculate`, `--transform`, or `--merge-with`
- unsupported natural-language requests fail with an explicit compiler error

## Output formats

The current CLI parser advertises these output format values:
- `text`
- `json`
- `rune`
- `xml`
- `yaml`
- `curl`
- `html`

### `-o html` frontend rendering

When a loaded Rune document includes `@Frontend type = rune-web` or `@Frontend type = static`, the CLI can print HTML instead of starting a server:

```bash
vectrune app.rune -o html
vectrune app.rune -o html --path /docs/
vectrune app.rune -o html --path /app
```

Current behavior:
- `--path` defaults to `/`
- for `@Frontend type = rune-web`, the CLI renders the mounted page for the requested frontend path
- for `@Frontend type = static`, the CLI resolves the requested path under the configured static `src` directory and prints the matching `.html` file
- if the requested `--path` does not match the configured frontend mount path, the CLI returns a clear error instead of guessing
- if `-o html` is used without a detected `rune-web` or `static` frontend, the CLI returns an error

## Lambda subcommands

Current lambda tooling includes:
- `vectrune lambda launch`
- `vectrune lambda package`

The package command includes options such as:
- `--rune`
- `--config`
- `--binary`
- `--mode` (`zip` or `container`)
- `--output`
- `--image-name`

## SAM subcommands

Current SAM tooling includes:
- `vectrune sam generate`
- `vectrune sam local`

## Audio, video recording, and media pipelines

Vectrune provides offline deterministic audio rendering, headless video/frame capture, and manifest-driven montage assembly directly from the CLI:

### `vectrune audio`

List or render `@Music` and `@Sound` definitions offline to WAV or raw PCM using the shared Rune-Web synthesizer and native Rust PCM mixer:

```sh
vectrune audio list examples/games/guppie/pong/pong.rune --json
vectrune audio render examples/games/guppie/pong/pong.rune --track pong_theme -o pong_theme.wav
vectrune audio render examples/games/guppie/pong/pong.rune --sound pong_paddle -o paddle.wav
```

### `vectrune record`

Capture fixed-timestep RGBA8 frames headlessly from a Guppie game or standalone VectorMetal graphics scene (requires the default `guppie-preview` feature), piping raw RGBA frames (`--raw-pipe` / `-o -`) or encoding directly via FFmpeg (`.mp4`, `.webm`, `.mov`, `.mkv`):

```sh
vectrune record examples/games/guppie/pong/pong.rune -o pong.mp4 --fps 60 --duration 10 --with-audio
vectrune record examples/games/guppie/pong/pong.rune -o pong_views.mp4 --renderer vectormetal --switch-at 180:gpu3d,360:ascii --command 10:start
```

Supports `--width`, `--height`, `--fps`, `--frames`, `--duration`, `--renderer`, `--switch-at FRAME:RENDERER,...`, `--command FRAME:NAME`, `--script timeline.json`, `--audio PATH`, `--with-audio`, `--crf`, and `--ffmpeg`.

### `vectrune media build`

Run a manifest-driven (`.toml` or `.json`) batch pipeline that renders the clock-locked soundtrack via `vectrune audio render`, records clips via `vectrune record`, generates styled ASS lower-third captions, and emits (or runs with `--assemble`) an FFmpeg montage script:

```sh
vectrune media build montage.toml --out-dir build/media --assemble
```

## Knowledge subcommands

Current knowledge tooling includes:
- `vectrune knowledge export`

This command regenerates starter docs and AI export artifacts from `knowledge/` into:
- `language/docs/data/`
- `documents/ai/vectrune-llm-pack/`

Optional usage:
- `vectrune knowledge export --root <workspace-path>`

Use this command after updating shared knowledge/reference files so the served docs data and AI pack stay aligned.

## MCP subcommand

`vectrune mcp` runs a local, read-only Model Context Protocol (MCP) server over `stdio` backed by Vectrune's static reference index (`docs-index.json`).

Options:
- `--index <PATH>` (`VECTRUNE_DOCS_INDEX`): load a local `docs-index.json` file instead of fetching remotely.
- `--url <URL>` (`VECTRUNE_DOCS_INDEX_URL`, default `https://vectrune.com/docs-index.json`): remote index URL to fetch and cache with `ETag` and `Cache-Control`.
- `--cache-dir <DIR>`: override the local cache directory.
- `--offline`: serve from the local file or cached index without network requests.
- `--refresh`: revalidate the remote index even when the local cache is still fresh.

Exposed read-only tools:
- `search_vectrune_docs(query, runtime?, chapter?, limit?)`
- `get_vectrune_entry(name)`
- `list_vectrune_guides()`
- `get_vectrune_guide(route)`

The static docs build (`teaching_website/build_api_docs.py` / `teaching_website/build_ai_docs.py`) generates `/docs-index.json`, `/llms.txt`, and `/llms-full.txt` at the site root. An optional Cloudflare Worker (`tools/mcp-worker/`) serves the same read-only MCP tools over Streamable HTTP (`POST` JSON-RPC 2.0) for `mcp.vectrune.com`.

## AI integration notes

The repository README currently describes environment variables for AI integration:
- `VECTRUNE_OLLAMA_URL`
- `VECTRUNE_AI_MODEL`

These should stay aligned with the runtime implementation and user guidance.

## Docs maintenance notes

When CLI behavior changes:
- update this page
- update examples in `README.md` or `examples/` if common workflows changed
- update `language/docs/` if public docs nav or wording should change
- add tests for changed parsing/default behavior where practical

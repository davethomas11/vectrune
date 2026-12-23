# Rune-Web UI framework guide

Rune-Web compiles pages, reusable views, state, actions and styles from Rune into HTML and a reactive browser runtime. The teaching site's **Rune-Web guide** group sits below REST API tutorials. It extends the application-type overview; the existing counter page remains available.

The teaching site's Games menu groups Guppie Pong separately from examples
ordered by increasing implementation complexity: VectRaiders, VectWorms,
Monster City, Vect Breach, then Rune Crypt. This progresses from Rune-Web
arcade games to the pixel engine, first-person Pixel 3D, and a dungeon RPG. The shared
[`SidebarLayout`](../../teaching_website/parts/components/layout.rune) preserves
this order across locales and mobile navigation; routes remain unchanged.

## Share the runtime across HTML exports

`-o html` creates a single HTML file with the Rune-Web runtime embedded by
default. For a static site with multiple pages, opt in to a shared runtime:

```sh
mkdir -p _site
vectrune examples/beginner/counter.rune -o html \
  --runtime-dir _site/assets/runtime --runtime-url /assets/runtime/ \
  > _site/index.html
python3 -m http.server 8000 --bind 127.0.0.1 --directory _site
```

`--runtime-dir` is the filesystem directory for the generated JavaScript.
`--runtime-url` is the root-relative or page-relative URL directory the
browser uses to load it. For a site hosted under `/guide/`, use
`/guide/assets/runtime/` as the URL. Supply both flags on each export that
should share the runtime, and deploy the generated `.js` file alongside the
HTML. Vectrune reuses an existing bundle with the same SHA-256 filename, so
pages and locales can share it and hosts can cache that URL across releases.
Page state, compiled actions, and HTML still come from each page's export.

The flags apply to `rune-web`, `rune-mobile-web`, Sprite2D, Pixel, Pixel 3D,
ASCII Animator, and Guppie HTML exports. Games share bundles per engine. A
game with a Rune-Web shell uses the same Rune-Web bundle as a regular page.
Guppie exports share their host, worker and audio, plus the selected alternate
renderer engines; VectorMetal program modules share their engine with Rune-Web
`@VectorMetal` exports. Deploy every generated asset referenced by the HTML.
By default the game configuration and actions remain in the game HTML. Running
a server or exporting a standalone HTML file uses the embedded runtime by default.

For Pixel 3D, add `--game-bundles` to share the compiled scene and logic too.

```sh
vectrune examples/games/pixel-3d/neon_circuit/neon_circuit.rune -o html \
  --runtime-dir _site/assets/runtime --runtime-url /assets/runtime/ \
  --game-bundles > _site/game.html
```

The compiler writes `pixel3d-assets.<hash>.js` for scene configuration, models,
textures and maps, and `pixel3d-game.<hash>.js` for the bootstrap, actions,
initial state and audio. Keep the generated script order. The standalone page
starts normally. A playtest shell adds `data-session` to the script tagged
`data-pixel3d-game` so it waits for the host to supply edits. Both pages load
the same scripts. Use long-lived caching for hashed URLs and revalidate entry HTML.

Pass `--preview-map previews.json` when exporting HTML to link selected
`{preview ...}` references to prebuilt pages. The JSON object maps source file
paths, relative to the map or absolute, to root-relative browser URLs. Export
the preview HTML separately and deploy it at the mapped URL. The same map
applies to route chunks from `--chunks-dir`; preview references missing from
the map still embed their HTML.

## Pages and components

`@Frontend type = rune-web` selects a named `@Page` with `page = workshops`. The page's `view:` composes elements and `@Component` views. A component declares inputs with `props: [title, level, note?]`; a trailing `?` marks an optional prop. Named values at the call site supply each instance's content. `note ?? 'Bring your curiosity.'` provides a fallback.

`@Frontend/rune-web` is shorthand for `@Frontend` with `type = rune-web`.

[Workshop cards](../../examples/rune-web/guide/components.rune) render two instances of the same component with different required and optional inputs. Components reuse view structure; they do not declare server routes or imply independent state stores.

A page may instead select `view = greeting` and place its tree directly in
`@View/greeting`, with or without a `view:` block. Multiple pages can share the named view, each using its own
state and logic. Views do not accept props; components within them can.
See the [small view examples](../../examples/rune-web/view/README.md), including
brace trees and path-based `@Html` fragments. The
[language guide](core-language.md#brace-trees-and-html-paths) describes their
syntax and current limits.

## Reactive state and forms

State values are declared under `state:` on a page or referenced `@Logic`. Interpolation reads state in text and attributes. A named action updates state and the reactive runtime renders the resulting view.

Translation keys can contain hyphens. `%i18n.Common.app-title%` and
`{i18n.Common.app-title}` resolve the same key during server and browser
rendering. A dotted key refers to that property even when a component prop uses
the same name. Use brackets for a key from state, as in `{i18n.Common[label_key]}`.
Use spaces around subtraction operators in expressions to make the intent clear.
Run `vectrune examples/rune-web/i18n_demo.rune` and use the
language links for `/`, `/es/`, and `/fr/`. The demo uses `locale_paths` to
serve three translated bundles with ordinary links, including without JavaScript.
Static hosts need an exported HTML file for each locale path.

[Workshop RSVP](../../examples/rune-web/guide/forms.rune) uses `change="setGuest(this.value)"` and `change="setSession(this.value)"`. Event arguments can read the event element through `this`. The action assigns its argument to state. Text `change` commits when the user leaves the field; the preview explains this behavior. This example deliberately uses named actions rather than inline assignment of `this.value`.

`<->` is a selection/class binding in the current compiler, not a general input-value binding. Use explicit form events rather than promising automatic two-way form synchronization. The pass is a browser-local preview, not a persisted booking or backend validation flow.

## Actions and repeated views

For shared server memory, configure `@Frontend reactivity = websocket` and
use a `get-memory` view binding. The runtime injects an `emit` action if the
page does not define one; it preserves other actions and defaults the endpoint
to `/ws`. [`reactivity-contract-rune-web.rune`](../../examples/rune-web/reactivity-contract-rune-web.rune)
shows sending a named payload, updating memory, and broadcasting a
`memory_update` object to connected pages. See
[WebSocket communication](javascript-runtime.md#integration-with-server).

Browser actions can request a device position using
`location.current then located catch locationFailed`. The success action
receives `{ latitude, longitude, accuracy, timestamp }`; `accuracy` is in
metres and `timestamp` is milliseconds since the Unix epoch. Failure receives
`{ code, message }`, with `denied`, `unavailable`, or `timeout` as the code.
`location.if-granted then located catch locationFailed` checks browser
permission first and never prompts; it also reports `prompt` when permission
has not yet been requested. Use `location.current` from a user gesture to ask
for permission. Browser location generally requires HTTPS or localhost. This
command does not itself send coordinates to another service, but an app that
uses them in a request must tell users which service receives them. Because
location is asynchronous, actions should guard against a late result replacing
a newer user choice. Run
[`examples/rune-web/location.rune`](../../examples/rune-web/location.rune) for
a permission-based example that does not transmit the coordinates.
Callbacks retain a snapshot of the calling action's local bindings, allowing
the app to compare a request token against current state before accepting a
result. The `location.if-granted` form requires the Permissions API; when it
is unavailable, it reports `unavailable` without requesting location.

```rune
action useMyLocation():
    location.current then showLocation catch locationFailed

action showLocation(position):
    latitude = position.latitude
    longitude = position.longitude

action locationFailed(error):
    message = error.message
```

### Peer messaging on static pages

Declare `@StaticMesh/<name>` and set `static_mesh = <name>` on `@Page` to enable a
single WebRTC connection between two browsers. Rune embeds the client in the
page, including with `-o html`. Use localhost, HTTPS, or a trusted local
network with a browser that supports WebRTC data channels on LAN HTTP.

| `@Logic` statement | Effect |
| --- | --- |
| `staticmesh.invite` | Create an offer link. Keep the creator tab open. |
| `staticmesh.join [link]` | Create an answer from a full offer URL. Omit `link` to use the invitation that opened the page. |
| `staticmesh.accept link` | Apply the answer URL in the original creator tab. |
| `staticmesh.send value` | Send a JSON value once connected. |
| `staticmesh.close` | Close the connection and allow a new invitation or join. |

The section's optional callbacks name actions in the page's `@Logic`.
`on_link(url, kind)` receives the share URL and `offer` or `answer`.
`on_connected()` and `on_disconnected()` report channel transitions.
`on_reconnecting()` and `on_reconnect_failed(error)` report handshake recovery.
`on_message(value)` receives decoded JSON, and `on_error(error)` receives an
object with `message`. Incoming links are read from the URL fragment. The
runtime restores the page's prior fragment before initializing `@Navigator`.

`stun_servers` defaults to `[]`, so the example uses local ICE candidates.
Declare a list such as `stun_servers: [stun:stun.example.com:3478]` with a
trusted STUN server to allow public address discovery. Some networks require
a TURN relay, which this integration does not configure. Exchange invitation
and response links privately.

Export the [message exchange example](../../examples/rune-web/staticmesh.rune)
and serve the directory with a static server:

```sh
mkdir -p /tmp/vectrune-staticmesh
vectrune examples/rune-web/staticmesh.rune -o html > /tmp/vectrune-staticmesh/index.html
python3 -m http.server 8000 --bind 127.0.0.1 --directory /tmp/vectrune-staticmesh
```

Open `http://127.0.0.1:8000/` in browser A and create an invitation. Open the
invitation in browser B, select **Join invitation**, then paste the response
link into browser A and select **Accept response**. Once both display
**Connected**, send a message in each direction.

### Short invitations from the Rune REST server

Set `handshake = true` in the page's `@StaticMesh` section to serve the page
and its signaling endpoint from one Rune REST app:

```rune
@App
type = REST

@Frontend/rune-web
page = exchange

@StaticMesh/peer
handshake = true
on_link = shareLink
```

Run [the handshake example](../../examples/rune-web/staticmesh_handshake.rune)
with `vectrune examples/rune-web/staticmesh_handshake.rune --port 8000`.
In browser A, open `http://127.0.0.1:8000/` and create an invitation. Open the
short link in browser B and select **Join invitation**. Browser A polls for
the answer automatically. Once both browsers connect, messages travel over
the WebRTC channel.

Rune mounts `/_staticmesh` on the same origin. Keep both tabs and the Rune
server running. After a connection drop, the browsers try to recover for up
to two minutes using the original session. The example displays **Reconnecting…**
and enables sending again when both browsers reconnect. A reload, server
restart, or failed recovery requires a new invitation.

Rune holds up to 1,000 sessions in process memory, with a 128 KiB request
body limit. Sessions expire after five minutes without a successful recovery
poll. An HTML export still needs the same-origin endpoint to use this mode.

### Try either example on your local network

Bind Rune to all IPv4 interfaces and opt in to LAN invitations:

```sh
vectrune examples/rune-web/staticmesh_handshake.rune --bind 0.0.0.0 --port 8000 --lan-invites
```

Rune prints the selected LAN URL at startup. Open `http://localhost:8000/`
or `http://0.0.0.0:8000/` on the host computer and create an invitation. The
link uses the LAN address and keeps the page's path and query. Browser A still
uses its local address for signaling, while browser B uses the address in the invitation.
On a machine with several active network interfaces, pass your chosen address
as `--lan-invites=192.168.1.42`.

With `--bind 0.0.0.0` alone, open the site by its Wi-Fi or Ethernet address
before creating an invitation. In that mode, links use the browser's address.

You can use the same command with `staticmesh.rune` for manual links. Use
the link field to copy manually if your browser blocks clipboard access on HTTP.
Both devices need to be on a network that allows peer connections.

Use `@VectorMetal/name` with `source = "./scene.rune"` and reference `name`
in `data-vectormetal-module` to compile the scene at server startup or HTML
export. Alternatively, set `vectormetal = true` on `@Page` to load a separately
compiled module. The application chooses its own fallback; see
[VectorMetal GPU graphics](../runtime/vectormetal-graphics.md#rune-web-integration-and-optional-fallback).

### Startup and interactive maps

Set `on_mount = initialize` on `@Page` to invoke a named `@Logic` action once
after the browser's initial render. The action must exist; it does not run
during server rendering or static export. It can use `location.if-granted`
without prompting, leaving an explicit button to call `location.current`.

The [weather example](../../examples/rune-web/weather_web.rune) uses a
Leaflet map with OpenStreetMap tiles:

```rune
div .map data-rune-map=weather data-latitude="{latitude}" data-longitude="{longitude}" data-map-select=chooseMap tabindex=0 aria-label="Map: pan with arrows and press Enter to select"

action chooseMap(point):
    latitude = point.latitude
    longitude = point.longitude
```

Give each map a unique `data-rune-map` key, a CSS height, valid numeric
coordinates and a named `data-map-select` action. A click supplies
`{ latitude, longitude }`; keyboard users can pan with arrow keys and press
Enter to select the center. Map state survives reactive renders, and changing
the coordinates recenters the marker. Map tiles load on display, including
before a place is selected. Tile requests disclose the visitor's IP address
and viewed area to OpenStreetMap, which requires visible attribution and a
valid browser Referer. Its public tile service is best-effort, capacity-limited,
and subject to the [tile usage policy](https://operations.osmfoundation.org/policies/tiles/);
production apps must evaluate an appropriate provider and its terms. For
another provider, set `data-map-tiles="https://tiles.example/$z/$x/$y.png"`
and `data-map-attribution="Provider attribution"` on the map. Only HTTPS
tile URLs without embedded credentials are accepted; attribution is plain
text and must meet the provider's licensing requirements. Search and weather
use Open-Meteo and disclose the query or selected coordinates.

Use `url_encode(value)` to encode one query-string component, not a whole
URL. The example uses request tokens to prevent old searches, location results
and weather results from overriding a newer choice. If tiles cannot load,
search and the device-location button remain available.

[Weekend packing list](../../examples/rune-web/guide/packing.rune) demonstrates a complete small app instead of another counter:

- Named `@Logic` actions receive parameters.
- `items.push(...)` adds a record with a stable ID.
- An action `for` loop and `if` condition update the matching record.
- `items.filter it.id != id` removes a record.
- A view `for item in items:` renders each card.
- A view `if items.length == 0:` handles an empty list.
- Conditional expressions choose packed text and a presentation class.

The input updates the draft through a named `change` handler; the Add button calls `addItem()`. IDs advance independently of list length so removing an entry does not reuse an existing ID. Data lives in the browser and resets on preview reload. The small example only guards against an empty string; production input rules and persistence need application logic.

## Selection bindings and view switching

[Trip planner](../../examples/rune-web/guide/navigation.rune) declares:

```rune
state:
    tab = "summary"
bindings:
    .active <-> tab
```

A button with `{.active when 'schedule'}` receives a conditional `active` class and a click assignment to `tab`. `match tab:` selects the summary or schedule component.

## URL Navigation State Synchronization (`@Navigator`)

Rune-Web supports two-way browser URL synchronization using the `@Navigator` section:

```rune
@Navigator
url bound to activePage
```

Options:
- `bind`: Name of the reactive state variable bound to the URL (e.g. `activePage`).
- `mode`: Navigation mode. Use `auto` (the default), `path`, `query`, or `hash`.
- `param`: Query parameter or hash prefix name (defaults to `"page"`).

Features:
- **Direct Link & Refresh**: When opening `https://vectrune.com/?page=documents` or hitting refresh, `activePage` is initialized directly from the URL.
- **Browser History**: Mutating `activePage` (or clicking links with `navigate('target')`) updates the URL using `history.pushState`.
- **Back / Forward Support**: Clicking browser Back or Forward automatically triggers `popstate` to update reactive state and re-render the view.

### Section links

In path or query mode, bind the URL fragment to a separate state property. The property holds the decoded section ID without the leading `#`, or an empty string when the URL has no fragment. Opening a direct link, refreshing, following a native anchor, or using Back and Forward updates that property.

```rune
@Navigator
url bound to activePage
mode = path
fragment = activeSection

@Logic/guide
state:
    activePage = "home"
    activeSection = ""

action openSection(page, section):
    activePage = page
    activeSection = section
```

Updating both properties in one action creates one history entry. Route and fragment state are independent. Pass an empty string as the section to clear the fragment when opening a page overview. The [teaching header](../../teaching_website/parts/components/header.rune) uses `activeSection` to mark its current section with `aria-current="location"`. Focus and scroll after a lazy route loads are handled by the site shell.

## State Replication & Grid Generators

State declarations support concise object generation syntax to eliminate repetitive collections (such as game enemy formations, board grids, or table rows):

### 1D Object Replication & Local Templates:
```rune
state:
    local alien_batch = { "x": 50, "start_x": 50 } * 6 inc (x, start_x) by 65
    aliens = [
        alien with { "y": 40, "start_y": 40, "type": 1 },
        alien with { "y": 80, "start_y": 80, "type": 2 },
        alien with { "y": 120, "start_y": 120, "type": 3 }
    ] all { "alive": true }
```
- `local <name> = <expr>`: Declares a local template or generator in `state:` without exposing it in the public reactive state.
- `<batch_ref> with { ... }`: Maps over a local batch, cloning each element and merging the designated properties.
- A named overlay checks the exact binding first, then its `_batch` form. Here `alien` resolves to `alien_batch` even when other names start with `alien`.
- `[ ... ] all { ... }`: Post-modifier applying shared properties across all flattened elements in the resulting collection.
- `{ template } * N`: Standalone replication of a template object N times.
- `inc (props) by STEP`: Increments numeric properties across items (`value = base + i * STEP`).

### 2D Grid Generator:
```rune
aliens = grid 6 x 3 at (50, 40) step (65, 40) with { type: row + 1, alive: true }
```
- `grid COLS x ROWS`: Generates a `COLS * ROWS` grid.
- `at (X, Y)` or `from (X, Y)`: Origin coordinates.
- `step (DX, DY)`: Spacing between cells.
- Sets `x`, `y`, `start_x`, `start_y`, `col`, `row`.
- `with { ... }` supports expressions referencing `row`, `col`, or `i`.

## Compressed Action Logic

Rune-Web actions support concise expression and assignment forms:
- **Compound assignments**: `score += 20`, `lives -= 1`, `speed *= 2`, `energy /= 2`.
- **Unary negation**: `alien_dir = -alien_dir`, `move_dir = -1`.
- **Collection restore**: `restore aliens` or `aliens.restore()` resets an entity array to initial coordinates or restores fields prefixed with `start_` (e.g. `x = start_x`, `y = start_y`, `alive = true`).
- **Spatial collisions**: `collide(bullet, alien, width, height)` evaluates bounding box overlap.

## Styles and responsive layout

[Reading shelf](../../examples/rune-web/guide/styling.rune) and the other lessons import [parts/style.rune](../../examples/rune-web/guide/parts/style.rune). `@Style/guide` defines shared `tokens:`, reusable `presets:` and selector `rules:`. A rule uses a preset with `use = (panel)`, references tokens with `{brand}`, and attaches to a page through `style = guide`.

The shared grid adapts its column count to the available width; focus-visible rules preserve visible keyboard focus. Styling declarations are separate from reactive application state. The complete main file and imported style file are visible alongside each live preview.

## Fitting a game board

The [VectRaiders arcade](../../examples/games/rune-web/space_invaders/space_invaders.rune) keeps game logic in a fixed 480 by 460 coordinate system. The HTML view maps logical coordinates to percentage positions, with proportional player, invader and shot sizes inside a fluid arena. Physics coordinates remain unchanged; container-relative font sizing keeps alien symbols proportional. The arena uses border-box sizing so its borders fit inside the visible rectangle. This avoids clipping a fixed-size board inside a smaller mobile container.

Cabinet width also respects available viewport height, leaving space for its header and controls. Short landscape views use compact labels and keep touch controls at least 44 pixels high. Both the Games page and Example Lab use the same bounded preview height. The teaching document can scroll normally; the game iframe fits its entire cabinet without an internal scrollbar.

VectRaiders renders projectiles in their own container so adding or removing a shot preserves the invaders' DOM nodes and their CSS transitions. Horizontal movement interpolates over the 40 ms game tick, while the drop at a turn interpolates over 100 ms.

Run `python3 tests/browser/space_invaders.py` to verify both placements in three locales at six viewport sizes. Use `--browser webkit` to check Safari-style rendering, and `--url https://vectrune.com` for a deployed-site check. It verifies arena and entity bounds, iframe overflow, touch targets, movement, firing and keyboard input.

In the [VectWorms score](../../examples/games/rune-web/vectworms/parts/sound.rune), the lead, bass and drums each fill four bars in 4/4, including rests. Keep looping tracks within the intended bar count because Rune-Web rounds the longest track up to a full bar.

Run `python3 tests/browser/arcade_regressions.py --site-dir _site` to check the fleet's transitions when a shot expires at a turn and verify that VectWorms loops after four bars.

## Run and verify

```sh
cargo run -- examples/rune-web/guide/packing.rune
cargo run -- examples/rune-web/guide/packing.rune -o html > index.html
```

Keep the imported `parts/style.rune` next to the example when copying it. Each app uses a native compiled Rune-Web preview inside the teaching site's iframe sandbox, rather than a simulated counter or JavaScript implementation of the example.

The static teaching build exports each lesson preview once and points every
locale and lazy route at those same preview files. The previews load the same
browser runtime as the site. Teaching pages share one compiled stylesheet per
build and load a separate browser dictionary for each locale.

Hosted games use the same small Vectrune browser-tab icon as the site header.
Starfall keeps its larger Home Screen icon in its web app manifest.

The guide and instructions are localized in English, Spanish and French. Canonical example code and its small demo UI remain in English so the displayed source matches the runnable files exactly.

The teaching site's shared `WebExample` takes a single source bundle prop, for example `files="{sources ../../../examples/rune-web/tools/studio/rune_studio.rune}"`. The build-time `sources` directive follows the compiler's imports, including recursive directory imports, and embeds an array of `{path, code}` records. The entry file appears first, followed by imported files in path order. A directory entry includes its non-test Rune files recursively, allowing the Guppie Pong source tab to show the independently referenced renderer and shader files as well as the game. Paths resolve relative to the declaring Rune file. Missing files and import cycles fail the build with loader diagnostics. Only loaded Rune files are included; unrelated sibling files are excluded from file-entry bundles.

The Games menu and Vectraiders page share a slideshow of the games in the
site's Games menu. Its controls support pausing and reduced motion, and the
menu slideshow retains its position when navigating within the site.

The source explorer provides filename filtering, file counts, copy and download controls, and native keyboard-accessible disclosures. The first file opens automatically, with one file expanded at a time. Source content preserves its newlines, indentation, quotes, backslashes and literal template braces through both server and browser rendering. Run `python3 tests/browser/source_explorer.py` to verify all source files for the games and Rune Studio, controls, Example Lab, three locales and mobile widths.

After building the CLI, run the repeatable browser regression:

```sh
cargo build --bin vectrune
# Install Python playwright and its Chromium browser first.
python3 tests/browser/rune_web_guide.py
```

The check renders all three teaching-site locales, exercises form/list/selection interactions, verifies exact source and imported styles, checks 320/390/768/1440 widths, and revisits the existing Rune-Web counter and REST navigation.

Implementation references: [parser and binding compilation](../../src/apps/rune_web/parser.rs), [event delegation](../../runtime/rune-web/src/events.ts), [action execution](../../runtime/rune-web/src/statement.ts), [teaching pages](../../teaching_website/parts/pages/rune_web_guide.rune).

## Teaching site routing and first use

Build the static site with `python3 teaching_website/build_site.py --binary target/debug/vectrune --output _site`. The Pages workflow uses this same builder. It reads named route cases from the teaching layout and renders each destination, including aliases, in English, Spanish and French. `routes.json` records the generated inventory. The builder writes the starter API download and all required assets without modifying the checked-in teaching document. Use `--base /repository/` for hosting below a repository prefix; the generated `rune-base-path` metadata lets runtime URL rendering and chunk fetching resolve that prefix without rewriting displayed source.

For local previews, run `python3 teaching_website/build_site.py --output /tmp/vectrune-preview --serve`. For a fresh checkout, install runtime dependencies with `npm ci --prefix runtime/rune-web` first. Omitting `--binary` builds the browser runtime and workspace compiler before rendering, then serves the generated routes at `http://127.0.0.1:8000/`. Use `--port` for another port. The preview server supports the same not-found recovery and repository-prefix mounting as the static build.

The teaching site exports route chunks with `@Optimizer dynamic_xhr = on` and
`pre_load = false`: the initial route is embedded in its HTML, and other routes
are fetched on navigation and reused for the lifetime of the page. While a
chunk loads, the current page remains visible; a delayed status and retry
control handle slow or failed requests. Page entrances respect reduced-motion
preferences. This coordination is specific to the teaching site; see
`teaching_website/parts/page.rune` and `teaching_website/site-navigation.js`.

The updated teaching templates require compiler version 0.2.20 or later. Rendering them with Homebrew 0.2.18 reproduces the mixed-version failure: the new language disclosure is visible, but the embedded old router mistakes `/es/` for a page called `es`, redirects to `/es/es`, and builds subsequent links from that mistaken page state. The builder rejects an older `--binary` before touching an existing output. Use the workspace preview command until the installed CLI has been upgraded. Regression coverage now repeatedly cycles English, Spanish and French from home, Studio and a lesson, with refresh after every switch, on the actual preview server.

For the native preview, run `python3 teaching_website/artifacts_metadata.py --write` before starting `vectrune teaching_website/teaching.rune` to populate the catalog cards. The native server also registers named navigator destinations for each locale and serves the optimizer's JSON route chunks. This keeps a language switch or refresh on `/es/studio` from returning a server 404. Native mounts accept the slash and non-slash forms. `python3 tests/browser/native_teaching.py` covers the native route, asset, locale-switch and lazy-navigation path separately from static preview hosting. The starter file uses the same content asset path on both hosts. In the static-host 404 shell, language links on old malformed locale-only URLs such as `/es/es` recover to a language homepage instead of reusing `es` as a lesson name.

The [release archive](https://vectrune.com/releases/) is a Rune-Web view over `teaching_website/release.json`. The metadata script validates the data and generates Rune state for static builds and native serving. Published versions link to GitHub Releases and GitHub-only tags link to source at the tag.

Locale roots resolve to home. Localized direct routes choose their locale and route before server rendering, and the browser starts with matching state. Static chunk export includes home so a reader can navigate back from a deep link. Lesson metadata uses localized labels. Unknown destinations have a recovery page; the recovery link uses the URL's locale even when static hosting served the English 404 shell.

The teaching shell groups Learn, Developer, Add-ons, Games, and Tools in an expandable header. Learn shows foundations, web and API applications, and games and experiments as visible groups. Additional foundations and web topics, plus the REST and Rune-Web lesson lists, use nested disclosures. Escape closes a focused disclosure before closing the Learn panel, and each closure returns focus to its summary. The game engine guide has linkable lessons for Rune-Web, Pixel 2D, Sprite2D, Pixel 3D, ASCII Animator, and Ascii3D. Each lesson connects configuration sections to a running example and gives the reader a code change to try. The Learn routes, lessons, and next-lesson links are available in English, Spanish, and French.

Learn groups the expandable engine submenus under Game engines. The group links to the engine overview, and each submenu links to systems, practice, its section index, and documentation. Systems lessons trace how each engine draws, maps input, plays cues, and updates state. Practice pages provide a Rune source editor and downloadable drafts. On builds that bundle the WebAssembly compiler, Run edits compiles a single Rune file and restarts its sandboxed preview with the matching shared runtime. The compiler loads on demand. The editor saves the draft and last compiled source for the current starter version when browser storage is available. Use the Vectrune CLI for imports, external files, and the native Ascii3D exercise. Section lessons share one page per declaration across engines and link to an exact field reference with a short excerpt and exercise. The ASCII Animator practice page embeds 2D HTML exports with the host and worker assets shared across demos. Each demo has a stable fragment link and grows its frame to fit the canvas and controls. The music and sound lessons cover scores, modeled instruments, percussion kits and patterns, effects racks, action cues, and the terminal-specific audio declarations. The score and cue share one runnable Rune-Web audio preview.

To build the local teaching site with browser compilation, install the Rust
WebAssembly target and provide the resulting module to the site builder.

```sh
rustup target add wasm32-unknown-unknown
cargo rustc --locked --release --lib --target wasm32-unknown-unknown --no-default-features --features browser-compiler -- -C opt-level=z -C strip=symbols
python3 teaching_website/build_site.py --binary target/release/vectrune --browser-compiler target/wasm32-unknown-unknown/release/rune_runtime.wasm --output _site
```


On desktop, each top-level category opens a panel with grouped links. On narrow screens, the Menu button opens the same categories as an accordion. The desktop Games menu and arcade page share a preview slideshow whose controls support pausing, stepping, and reduced motion. The shell provides native destination links, a skip link, current-page semantics, and a language disclosure. Rune binds the route and section to the URL and drives the current menu link. `site-navigation.js` waits for lazy content before moving focus and restores saved scroll positions on Back and Forward. Attribution stays in document flow. The first browser example precedes installation; the local quickstart supplies a complete downloadable `app.rune`, working-directory instructions, command copying, expected responses and port/terminal guidance.

Run `python3 tests/browser/teaching_ux.py` after building the CLI. It checks the static route inventory, locale entry/switching, mobile widths and action visibility, skip links, keyboard focus, history restoration, anchors, lazy loading, refresh, native new-tab links, labeled search, copy/download, not-found recovery and repository-prefix hosting. It also runs the downloaded starter from a temporary project folder using an available local port. Use `--site-dir /path/to/generated/site` to reuse a build and `--screenshots /tmp/teaching-ux` to capture the checked layouts. Existing guide and source-explorer regressions remain separate interaction checks.

The first implementation pass addresses UX01–UX06 in [the UX review](../../docs/UX_REVIEW.md). Fresh platform installation walkthroughs, screen-reader coverage and the later project-explorer/search work remain tracked in [the roadmap](../../ROADMAP.md).

The following pass addresses UX07, UX08 and UX11. Standalone games and Studio now show a compact introduction and live preview before optional implementation notes; their run-local section explains repository setup and imported folders. The sandbox uses Apply code followed by Send Request, groups document/AST inspection under a disclosure, and provides Reset example. Reset invalidates an in-flight Apply so its later result cannot overwrite the reset state. Studio's SAVE/LOAD use session fallback when iframe storage access is denied, including when reading the `localStorage` property itself throws. EXPORT .RUNE is explicitly a song export, separate from downloading the complete application source.

On narrow screens, the tool pages keep their run-local instructions within the viewport. Long commands scroll horizontally inside their code blocks.



### Start and reopen a Rune Studio song

Rune Studio opens with the VectWorms preset ready to play. Use **Open song**
to choose a different preset or a saved arrangement; saved songs are not
overwritten by the default.

Select **New Song** to start a blank four-bar arrangement in 4/4 at 120 BPM. Enter a title above the transport and choose **Save** before switching songs. **Open song** lists saved arrangements and presets and can reload the current song's saved version. **Export .rune** downloads the arrangement for use outside the browser. The track list sits next to the editor on wide screens and directly above it on narrow screens. The piano roll scrolls on both axes and keeps the pitch keys visible when you move through time.

### Rune Studio's fixed measures

Open the [Rune Studio example](../../examples/rune-web/tools/studio/rune_studio.rune) and choose **4/4** or **3/4** in the transport. Each bar has 16 or 12 sixteenth-note positions, respectively. Tap the piano roll to place a note at that pitch and position. Stack pitches in the same column to build a chord, or stagger the pitches to make them overlap with independent timing. The **STRIP** is a playback view that shows overlapping pitches on separate rows. Right-click a note or tap its **×** to remove that pitch. Drag one note to move it in time, drag it vertically in the piano roll to change its pitch, or drag its right edge to resize it. Each note stays within its bar and leaves existing notes in place. Separate pitches can overlap.

Use **Select** to tap several notes or drag a box around them. On desktop, hold **Shift** while clicking notes or dragging a selection box. Choose **Copy**, then **Paste**, and tap the grid where the first copied note should start. **Ctrl/Cmd+C** and **Ctrl/Cmd+V** use the same in-session clipboard. Pasting preserves the notes' pitches, lengths, and spacing. Choose a clearer destination or add a bar if a pasted note would cross a bar line, go past the end of the song, or collide with an existing note of the same pitch.

The piano-roll keys, bottom keyboard, and drum pads audition their pitches without adding steps. The **Sound** buttons set the instrument for the active pitched voice. That instrument applies to auditioning, upcoming playback notes, and every overlapping layer in the voice. **Save** includes these choices.

Press **Space** to play or pause. While stopped or paused, click or drag the top of the master ruler, or drag the piano roll or Strip playhead handle, to choose a starting beat. Play resumes at that position. The arrows beside Play jump to the previous or next bar while paused. The double-left arrow returns to the beginning. These controls hide during playback. The bar controls apply to all instruments, and Save and Load remember every pitch and the bar count. Playback and .rune exports include the silence between notes and at the ends of bars, and export overlapping pitches as parallel named tracks.

Rune Studio opens on **Glass Circuit**, with Glass Keys on Lead and a
starting mix. Open **Mixer** next to **Piano roll** and **Strip**. Choose
Master to process the combined song, or choose Lead, Bass, Chords, or
Drums to enable effects on that track. Delay, reverb, and chorus have
individual track send levels. Track effect settings are shared by the
channels receiving that effect. Master settings are independent.

Change the output level with **Master volume**. The mixer includes filter
modulation with free-rate and beat-division options. Mix changes apply
during playback and save with the song. Export writes separate track and
master racks, with sends expanded to every parallel score lane that belongs
to the selected track.

Use **Import @Voice** on Lead, Bass, or Chords to apply a portable voice file,
pasted Rune source, or a patch from Voice Modeler. **Glass Circuit** is a
preset with a modeled lead instrument. Studio includes used voice declarations
in its exported score and stores imported voices with the saved song.

`voice.compile(source)` reads portable voice patches for a Rune-Web app.
It returns a list with the name, validated playback definition, and canonical
Rune source of each patch. Pass definitions in the `voices` dictionary of
`music.compose_song` to use `voice:<name>` as a track instrument. An explicit
definition can also be passed to `music.audition` or `music.instrument`
for an immediate audition or a live channel change.

Older scores with notes beyond an explicit bar boundary show and play only the portion that fits the selected meter. The saved score retains those notes, so widening the meter can reveal them again.

The Studio Rune actions own note placement, selection, audition, move and resize gestures, and the in-session clipboard. The grid is memoized and the gesture overlays render beside it, so a preview can update while the grid stays in place. Score edits reuse the fixed-measure operations `score.place_note`, `score.remove_note`, and `score.paste_notes`. These take score text and return a result for the caller to apply. They preserve parallel lanes and check pitch overlap. Paste checks the full batch before returning a changed score.

Studio also owns bar editing and note-grid layout in Rune. Add, Duplicate, and Delete apply to every voice. Duplicate appends a copy of the selected bar, or the last bar in the all-bars view. The editor uses `score.measures(text, bar_ticks)` to read unpadded measures by lane and `score.patterns(text, bar_ticks, bars)` to build padded playback lanes. Those same playback lanes supply its exported `@Music` declaration. Score APIs take plain score text and leave app state and layout to the caller.

The deployed v0.2.20 site passed `python3 tests/browser/teaching_ux.py --url https://vectrune.com` on 12 November 2026: 75 successful route/locale responses, repeated language switches with refresh, malformed-locale recovery, desktop/mobile layouts, sandbox Apply/Send/Reset, source downloads, and Studio Save/Load/export. Use `--url` for future deployment smoke checks; this mode reads the public route inventory and does not rebuild or start a local server. The implementation is commit `749ba4a` and deployment run [43281949980](https://github.com/davethomas11/vectrune/actions/runs/43281949980).


### Display literal data

Use `rune-text=path` to display data such as JSON or a Kafka payload as text.
The element reads the path directly and HTML-escapes the value. Braces and
backslashes in the value stay literal. For example, `pre rune-text=record.payload`
renders the payload without evaluating its contents as a template.


Use `data-preserve-draft=true` on an input with an ID to preserve a typed
value across unrelated reactivity updates. An explicit change to the
declared `value` still applies.

## Computed state, watchers, history, and DOM morphing

`@Logic` supports declarative reactivity primitives that keep complex web editors concise without custom TypeScript:

### `computed:` ordered reactive properties

Declare derived expressions in evaluation order under `computed:`. Later properties can reference earlier ones and read `history` state. The runtime memoizes `computed:` against a state revision counter so unchanged renders skip recomputation:

```rune
@Logic/editor
state:
    frames = []
    active_frame_index = 0
computed:
    frame_count = frames.length
    active_frame = frames.length > 0 ? frames[active_frame_index] : null
    can_undo = history.can_undo
```

In `vectrune test --type logic`, computed properties are exposed under `derived.<name>`.

### `watch <keys>:` side-effect hooks

Run steps automatically whenever any listed state or computed key changes after a top-level action completes (re-entrancy guarded):

```rune
watch frames, palette, active_frame_index, tool_mode, camera_yaw, camera_pitch, camera_zoom:
    call renderViewport
```

### `history` built-in undo / redo

Any Rune-Web app can record and replay state snapshots without manually managing stack arrays:

- `history.checkpoint(keys, max_entries?)` — snapshots the named state keys onto the undo stack and clears redo.
- `snap = history.capture(keys)` and `history.push(snap, max_entries?)` — capture before an interactive drag and commit one undo step on release.
- `history.undo()` / `history.redo()` / `history.clear()` — restore previous/next state or reset stacks.
- `history.can_undo`, `history.can_redo`, `history.undo_count`, `history.redo_count` — readable in expressions, `computed:`, and views.

### Keybindings with inline arguments

`@Logic` `keys:` maps `KeyboardEvent.code` or `.key` names to bare actions or action calls with evaluated arguments. Shortcuts automatically ignore events while focused inside `<input>`, `<textarea>`, `<select>`, or `contentEditable` elements, or when a modifier chord is held without an explicit binding. Declare chords such as
`Control+c` and `Meta+c` to opt in. These copy shortcuts yield to the browser
when the user has selected page text.

```rune
keys:
    Digit1 -> setToolMode("select")
    Digit2 -> setToolMode("move")
    Control+a -> selectAll
    Meta+a -> selectAll
```

Use a `.up` suffix such as `KeyA.up` to dispatch a separate action on key
release. Pointer handlers can use `event.pointerId`, `event.clientX`,
`event.clientY`, `event.button`, `event.isPrimary`, `event.shiftKey`, and
`event.targetId` for the ID of the element that received the event.
`dom.bounds(id)` gives viewport-relative bounds. On an interactive control,
`data-capture-pointer=true` captures a primary pointer on press. Use
`pointer.capture(element_id, pointer_id)` inside a pointer action to capture
later, for example after the pointer has moved far enough to start a drag.
Handle `on_pointercancel`, `on_lostpointercapture`, and `on_windowblur` to
clear an unfinished gesture. Use `data-global-keys=true` on a control such as
a range input when it should keep receiving configured app shortcuts.
`data-handle-keys` limits a delegated key handler to a space-separated list
and prevents the default action for those keys. Use `focus(id)` to focus an
element after rendering. A `details` element can opt in to preserving its user
toggle across reactive renders with `data-preserve-open=true`.

`file.read_text(input_id, action, request_id)` reads an existing file input
after a user selection. The action receives the file text (or null on failure)
and the request ID. Use the ID to ignore a result after the user changes the input.

For dynamic instrument audition, `audio.preview.configure(effects, bpm, gain, canvas_id)`
sets the effect bus and optionally attaches a waveform canvas.
`audio.preview.note(note, gate_seconds)` plays a modeled note, while
`audio.preview.hold(id, note)` and `audio.preview.release(id)` control its gate.
A note contains a channel, a pitch string, and a compiled modeled voice.
`audio.preview.play({steps, bpm, effects, gain}, action)` loops a list of
sixteenth-note steps, each containing notes. An optional action gets the
current step and filter LFO phase. Set `clock: true` in the sequence to drive
CSS custom properties `--audio-preview-step`, `--audio-preview-playing`,
and `--audio-preview-phase` from the audible clock without rendering the
page for each beat. The optional `scope` field selects a waveform canvas. Use `audio.preview.steps(steps)`
to replace upcoming steps, `audio.preview.mute(channels)` to mute channels,
and `audio.preview.stop()` to stop playback and release held notes. Register an
action with `audio.preview.on_suspend(action)` to clear app state when the
browser hides or blurs the page.

Studio’s transport uses Rune actions for keyboard and pointer seeking. While
playing, its CSS positions both playheads using the shared `--music-beat`,
`--music-bar`, and `--music-progress` clock properties. Use
`data-sync-playhead="css"` for a playhead styled with these properties and
`data-sync-slider="beat"` for a disabled range control that announces the
live beat. A timeline with `data-sync-scroll="beat"` follows playback.
Its optional `data-sync-view-bar` and `data-sync-pixels-per-beat` settings
identify the visible bar and scale. For a polyphonic score view, set
`data-sync-channel` to the named playback channel and `data-sync-step` to its
zero-based score token index, counting rests and bar separators. Rune-Web
highlights each sounding channel independently. Use `music.instrument(channel,
instrument)` to change the sound of future notes on a named playback channel.

Pointer actions can read `event.clientX`, `event.localX`, and `event.width`
for seeking against an element. Use `scroll.reveal(id, selector, fraction, fallback_top)`
to scroll a viewport vertically after rendering. The selected descendant
appears at the given fraction of the viewport height, and an offset can be
given for the empty case.

### Memoize a view subtree

Set `memo` on an element with a stable, unique ID. Rune-Web reuses the last
rendered subtree while the memo value is unchanged. Include every reactive
value the subtree reads in its key, including relevant props or loop values.
The initial server render still emits ordinary HTML.

```rune
section #results memo="{json.stringify([query, rows])}":
    for row in rows:
        p "{row.title}"
```

Use this for large views that change less often than the surrounding controls.
Keep dynamic values that must update independently outside the memoized subtree.

A Pixel 3D canvas with its own ID and `memo` retains the rendered frame across
unrelated page updates. Explicit `pixel3d.draw` calls and pointer interactions
still repaint it. A changed memo key, a newly mounted canvas or a scene with
an external HUD triggers a restore. For a fixed viewport whose scene is
controlled entirely by draw calls, use a constant key as in SideMap Studio.

```rune
canvas #preview memo="viewport" data-pixel3d-view=level
```

### Fine-grained DOM morphing and Pixel-3D preview canvases

After initial mount, the browser runtime patches `#app` in place (`runtime/rune-web/src/morph.ts`) instead of replacing `root.innerHTML`. Live `<canvas data-pixel3d-view>` elements, focused inputs, scroll positions, and button click targets survive reactive updates without detaching.

Any Rune-Web tool can embed an interactive Pixel-3D preview canvas:

```rune
canvas data-pixel3d-view=main data-pixel3d-orbit=onViewportOrbit data-pixel3d-hit=onViewportHit data-pixel3d-gizmo=onViewportGizmo
```

Draw scenes from `@Logic` with `pixel3d.draw("main", scene)`, where `scene` may include `width`/`height` (up to `1920×1200`), `camera`, `grid`, `axes`, `glow`, `hud`, `models`, an optional interactive 3D axis `gizmo` (`"move"` or `"resize"`), and a hover `place_preview` wireframe. See [Model Studio](../../examples/rune-web/tools/model_studio/model_studio.rune) for a full pure-Rune editor using `computed:`, `watch`, `history`, `rune.parse`, `rune.format`, parametrized `@Component` props (`AxisStepper`), and `pixel3d.draw`.

[SideMap Studio](../../examples/rune-web/tools/sidemap_studio/README.md) pairs a Rune-Web editing grid with a Pixel 3D preview. Open a level containing `@SideMap` sections or supply a gridless header as a palette template. The editor reads asset types from the legend and accepts optional labels and colors in a `# Studio` comment. Export the active legend to reuse it across levels.

The Pixel 3D preview combines the foreground and background at their authored depths. The layer selector changes which grid you edit. Layers share a floor and scale horizontally to the foreground width.

Use **Objects & triggers** to locate, add, move or remove instances of symbols defined by the active legend. The grid stores their coordinates. The game interprets each symbol. **Platforms** uses a numeric seed to place stepped ledges in empty cells of the visible area, with two clear cells above each platform. Undo restores the previous grid in one operation. Generation does not check game-specific jump distances.

Hold Space and drag in SideMap Studio to pan temporarily. The grid translates a memoized group of nearby tiles during the gesture and refreshes the Pixel 3D scene on release.

The editor’s project builder reads a Rune document with an `@SideMapProject` section. Set `root` relative to the manifest and list game sources and level patterns in `files.assets` and `files.levels`. Use `@Playtest` for the engine, entry file and launch action. The builder packages the manifest, Rune asset libraries and level files into a standalone HTML build and a portable `.studio.json` snapshot. The Neon Circuit example resolves each layer’s legend against game palettes, textures and models. The editor converts texture rows into colored strips for `pixel3d.draw`. This conversion lives in the tool. See the [example manifest](../../examples/rune-web/tools/sidemap_studio/projects/neon-circuit.rune).

The [Starfall Protocol manifest](../../examples/rune-web/tools/sidemap_studio/projects/starfall.rune) maps each level filename stem to a named room through the `stages` field in `@Playtest`. For example, `03_foundry` passes `["foundry"]` to the game’s `play_sector` action. The game supplies the equipment for that room and builds both terrain layers using `side_level`. Scripted portal and boss locations stay in game logic. Select **Open project → Starfall Protocol** to try all seven rooms.

### Run a game in an isolated frame

Use `pixel3d.session(frame_id, request, callback)` to run a precompiled game in a browser. Package the game HTML with the Pixel 3D runtime's `bootSession` entry point in place of `boot`. Embed the UTF-8 HTML as base64 in a non-executable script element with type `application/x-pixel3d` and a unique resource ID. For a hosted session, use a same-origin HTTP(S) `data-src` on that script element pointing to the playtest shell instead of embedding base64. The frame still runs with an opaque origin. The [SideMap Studio builder](../../examples/rune-web/tools/sidemap_studio/build.py) does this once at build time.

```rune
iframe #player memo="session" sandbox="allow-scripts" title="Playtest"
```

```rune
action launch:
    local request = {"command":"start","resource":"game","action":"load_stage","args":[0],"sideMaps":edited_maps,"keys":["Escape"]}
    pixel3d.session("player",request,"gameEvent")

action gameEvent(kind,detail):
    if kind == "key" and detail == "Escape":
        pixel3d.session("player",{"command":"stop"},"gameEvent")
```

The host snapshots JSON-compatible inputs and creates a private message channel. An optional `sideMaps` object maps existing compiled SideMap IDs to objects with `width`, `height`, `planeY`, `depthY`, `rows`, `legend` and `materials`. The session installs replacements before initialization, disables game persistence, then invokes the named action with the supplied arguments. Supply trusted game code at build time and pass editable level content as data.

The callback receives `ready`, `paused`, `running`, `key` or `error` with a detail string. A key event includes a reserved keyboard code. Other keys go to the game. Send `pause`, `resume` or `stop` as the command to control the session. Another `start` creates a fresh instance. Stop before removing the iframe. A regular standalone game uses its original boot path.

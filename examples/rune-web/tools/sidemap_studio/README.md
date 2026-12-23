# SideMap Studio

Project manifests live in [projects/](projects/). Open [Starfall Protocol](projects/starfall.rune) or [Neon Circuit](projects/neon-circuit.rune) to edit a game’s files and playtest settings.

Open the packaged `index.html` in a browser. The Neon Circuit build opens 1-1 with the original game assets. Choose a level and layer in the toolbar. The grid edits one layer at a time. Pixel 3D previews foreground and background together. Pan right to column 96 in Starfall’s Station to see the temple wall behind the platforms. Switching levels retains edits in memory. Click **Expand** for a larger preview and Escape to return to editing.

## Starfall Protocol

On the website choose **Open project → Starfall Protocol**. Select Station, Hydroponics, Foundry, Archive, Observatory, Jet Vault or Dash Vault. The first layer holds platforms, the pilot start and patrols. The second layer holds the distant walls. Keep one **P** on an empty cell above a platform. The game uses the same maps for the campaign and the editor.

Press **F5** to start in the chosen area with the equipment needed to reach it. **Shift+F5** lets you test a jump from a temporary starting cell. Portals, pickups, moving platforms, gates, checkpoints and boss encounters still use scripted coordinates. Keep their landing areas accessible when changing the terrain or resizing the map.

For an offline copy run `python3 examples/rune-web/tools/sidemap_studio/build.py examples/rune-web/tools/sidemap_studio/projects/starfall.rune --output dist/starfall-studio` from the repository root with a debug build of Vectrune.

## Objects, triggers and terrain

Choose **Objects & triggers** under the preview. Pick a symbol and an occurrence to center the grid. Enter grid coordinates with Z measured from the floor. **Move** relocates the selected occurrence, **Add** places a copy, and **Remove** clears it. The game legend determines which entities, checkpoints, barriers, hazards, doors, pickups and props appear. Changes keep the original legend and its behavior. Scripted encounters stay in the game source.

Choose **Platforms** and pick a plain solid tile. Enter a seed from 1 to 999999, then choose **Generate**. The generator adds stepped ledges in the visible area with two cells of headroom. It preserves occupied tiles. Use **Undo** to revert the whole pass and try a different seed. Playtest jumps and access to scripted doors before saving.

## Play the current edits

Press **F5** or click **Play** to run the current stage in Pixel 3D with unsaved foreground and background changes. The editor retains its history, selection and grid position. The sandboxed game starts with fresh campaign state and cannot access the browser's campaign saves.

| Control | Effect |
| --- | --- |
| Shift+F5 or Play from here | Click an empty foreground cell to relocate the spawn for this session. |
| F6 | Restart with the same edits and temporary spawn. |
| F7 | Pause or resume. |
| Escape | Stop and return to the grid, or cancel spawn selection. |

In Neon Circuit use A/D to move, Space to jump, J to fire and K to dash. Choose a cell above solid ground for a standing start. The game handles collisions and gravity. The editor checks that the cell is empty but does not verify that the spot is reachable.

## Host another project on the teaching website

The website serves SideMap Studio at `/sidemap-studio/` with English, Spanish and French page variants. The **Open project** panel lists published games. To add one, create `projects/<game-slug>.rune` beside the Neon Circuit manifest. Give it a unique name and set `site = true` only for games approved for distribution. The slug must match the standalone game directory under `assets/games/`. The build discovers new entries under `examples/games/` and rejects conflicting slugs. For private or offline copies, omit `site`.

Run `python3 teaching_website/build_site.py --binary target/debug/vectrune --output _site` after rebuilding the CLI. Use HTTP to serve the output. The site build publishes a catalog, one library per project and one JSON file per editable level. Selecting a level fetches it once per open project. Saving or exporting a project retrieves any unopened levels to keep the snapshot portable.

Playtests and standalone games share the same hashed Pixel 3D runtime, scene and action scripts. The browser loads them on Play. Edited source stays in the editor and the temporary game instance. A new build can change the game code or the bundled assets. Keep old hashed resources available while older pages may still be open.

## Build a project

From the repository root, run

```sh
cargo build --bin vectrune
python3 examples/rune-web/tools/sidemap_studio/build.py examples/rune-web/tools/sidemap_studio/projects/neon-circuit.rune
```

The builder packages a snapshot in `dist/sidemap-studio/`. Use **Open project** to switch to another `.studio.json` snapshot. The browser never needs direct access to a game directory. Rebuild to pick up changes on disk. Export edited levels before replacing a project. The generic Rune-Web entry point also works without a bundled project.

To support another game, copy `projects/neon-circuit.rune`. Set `root` relative to your manifest, list Rune files containing `@Palette`, `@Texture` and `@Model` sections under `files.assets`, and list level file patterns under `files.levels`. The optional `spawn` names the player model. Run the same builder with your manifest and a separate `--output` directory. Include the game's license with any distribution.

### Write a Rune manifest

The builder reads a Rune data document with the Vectrune CLI. Use `@SideMapProject` for the editor and add `@Playtest` to launch the game. Offline preview-only projects can omit `@Playtest`. This example overrides the default stage arguments for `cave.rune`.

```rune
#!RUNE
@SideMapProject
name = "Cave"
root = "../../../../games/pixel-3d/cave"
spawn = "cave/pilot"
files = {
    "assets": ["assets.rune"],
    "levels": ["levels/*.rune"]
}

@Playtest
engine = "pixel-3d"
entry = "game.rune"
action = "load_stage"
stages = {
    "cave": {"foreground": "cave_fg", "args": [4]}
}
```

The entry path is relative to the game root. It must compile to a standalone Pixel 3D HTML game and include the named SideMaps. Provide a game action that starts a stage after initialization. The default argument is the zero-based level index in manifest order, sorted within each glob. The first SideMap in each source file defaults to the foreground. Override either default by filename stem in `stages`. Each foreground ID must be unique. Play from here requires a spawn symbol in the foreground legend.

The packaged editor contains one game engine. Opening a matching JSON snapshot uses that engine and requires the original layer IDs. JSON snapshots only contain data. Build another package to change executable code, assets or stage bindings. Projects without a playtest profile and custom maps without a matching stage remain editable with the visual preview.

The active legend supplies the paintable tiles. One-based voxel indices select entries in the map's `materials` list. Model names resolve to blocks and shapes, with palette colors and emissive symbols. The preview converts horizontal runs of texture pixels into thin colored strips on the camera-facing and exposed upper surfaces. End faces use a base color. Pixel 3D accepts up to 256 primitives per model, so larger models or complex textures can be truncated. The example uses 16×16 textures.

**Open project → Export project** downloads the game assets and project levels together. **Save locally** saves the whole project when a project level is active. Separate custom maps use a single-file snapshot and **Export .rune**. Each save replaces the previous snapshot.

## Edit an existing level

Choose **Open level or legend** and select the file containing the actual `@SideMap` sections. Imports are not expanded. For Neon Circuit 1-1, open `examples/games/pixel-3d/neon_circuit/levels/01_volt.rune`. Use the layer menu to switch between foreground and background.

Select a swatch, then drag on the grid. Use **B** to paint, **E** to erase, **I** to sample, **R** to fill a rectangle and **H** to pan. Hold **Space** while dragging to pan temporarily. Releasing Space restores your tool. The X and Z sliders also move the viewport. The grid follows the drag, and the Pixel 3D preview refreshes on release. Click the dimensions to resize or clear the active layer. Shrinking crops the top and right, keeping the bottom-left origin. Undo and redo track up to 32 edits.

Drag the Pixel 3D preview to orbit and scroll to zoom. It shows the visible portion of the active layer. Missing assets use colored geometry and markers. The preview does not run game logic or check whether jumps are reachable.

**Restore** loads the browser snapshot. Use **Export .rune** for a portable copy of the whole file. Other sections are retained. Grid formatting and line endings can be normalized. Review the download before replacing a game file.

## Define a palette for another game

Use **Export legend** on any layer or copy a file from `legends/`. A template is a SideMap header without a grid. For example,

```rune
@SideMap/garden
# Studio {"empty":"_","assets":{"m":{"label":"Moss","color":"#96d46b"}}}
materials = ["forest/moss"]
legend = {
    "_": {},
    "m": {"voxel":1},
    "@": {"spawn":true}
}
```

The JSON legend maps single printable ASCII characters to tile objects. Use an empty object for blank space. The optional one-line Studio comment sets the eraser symbol and overrides labels and six-digit hex colors. Keep all settings above the grid. Asset references must exist in the receiving game.

Opening a template creates a blank 48 × 18 grid. **New map** starts a separate document with the active legend, a new name and dimensions. **Source** lets you edit the legend and grid together. End each complete map with `grid:` followed by consecutive double-quoted JSON strings, one per row from top to bottom. Rows must have equal width. Maps support 1–4096 columns and 1–256 rows.

## Verify from the repository root

```sh
target/debug/vectrune test examples/rune-web/tools/sidemap_studio/sidemap_studio.logic.test.rune
python3 tests/browser/sidemap_studio.py
python3 tests/browser/sidemap_playtest.py
```

The browser checks require Python Playwright with Chromium.

SideMap Studio is covered by the [Vectrune Tools Source-Available License](LICENSE.txt).

Neon Circuit and Starfall Protocol game content is covered by the Vectrune Games license in `examples/games/LICENSE.txt`, packaged as `GAME-LICENSE.txt` in both game-specific builds.

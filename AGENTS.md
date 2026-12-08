# Vectrune contributor notes

Follow [CONTRIBUTING.md](CONTRIBUTING.md) and the [knowledge maintenance guide](knowledge/agents/maintenance.md).

## Vectrune application and runtime boundaries

Author application and tool behavior in the app’s Vectrune language files.
This applies to `.rune`, `.vect`, `.vectrune`, and future Vectrune syntax and
file types. Keep app state, event actions, rendering, controls, presets,
storage workflows, and app-specific import and export with the app. Use
existing language features and host APIs before proposing a runtime change.

Keep the compiler and runtimes independent of individual apps. A runtime
change should expose a reusable capability, such as audio scheduling, that
another Vectrune app can call through the same documented interface. An app name,
selector, boot hook, render exception, or private state contract in shared
runtime code is a sign the behavior belongs with the app.

When a host capability is missing, identify it explicitly and review its
application-independent API and tests separately from the app that
uses it. Before calling an app complete, verify its workflows through language-level
logic tests and use browser or native tests for host integration behavior.

## Licensing games, tools, and examples

- Apply the [game license](examples/games/LICENSE.txt) to every standalone game under `examples/`, including prototypes and games that have yet to be published. Prefer `examples/games/` or `examples/ascii/games/`.
- Apply the [tool license](tools/LICENSE.txt) to standalone tools and services under `examples/` or `tools/`, including the Studio apps and the public MCP worker.
- Use the [root MIT license](LICENSE) for focused teaching snippets, the Vectrune compiler, CLI and runtime, editor language support, and internal build and benchmark utilities. Classify a project by its purpose even when it shares a folder with ordinary examples.
- When creating, moving, packaging, or publishing a game or tool, identify its license in the project README or a nearby notice and include it with published builds. Preserve existing third-party notices and keep source-available project code and assets within their license scope when preparing MIT examples or templates.

## Public features and docs

- Start from runtime behavior, tests, and a runnable example. Update the relevant `knowledge/` guide in the same change. Add new guides to `knowledge/manifest.yaml`.
- Maintain `knowledge/reference/library.json` for public syntax, configuration, and runtime availability. Maintain `knowledge/reference/api-docs.json` for the teaching site’s API walkthroughs. The reference build also reads CLI help and the native registry, so update their sources when behavior changes.
- For teaching site changes, check `teaching_website/parts/pages/`, navigation and SEO, and the English, Spanish, and French bundles. A published game needs an entry in `teaching_website/build_site.py` so the embedded preview and standalone page use the same origin and save data.

## Offline manuals

The website and manuals share `teaching_website/reference_inventory.py`. The manual launcher reads the actual binary's version and CLI help. `teaching_website/generate_man_pages.vect` renders the two roff pages. Update the reference sources or generator and regenerate the output rather than editing packaged pages.

```sh
cargo build --bin vectrune
python3 teaching_website/build_man_pages.py --binary target/debug/vectrune --output dist/manuals/man
python3 tests/browser/test_man_pages.py
```

The release workflow builds the manuals with the release binary and includes `man/man1/vectrune.1` and `man/man7/vectrune-language.7` in every platform archive. This started in v0.3.7 (commit `0da38e0`). The later portable syntax and persistence release is documented in [v0.3.9](docs/releases/v0.3.9.md).

## Preparing a release

1. Use the requested version and inspect the changes since the latest published tag. Record user-visible changes and compatibility notes in `docs/releases/v<VERSION>.md`.
2. Update the package version in `Cargo.toml` and the version and localized release copy in `teaching_website/release.json`. Add the new version at the start of `releases` with a summary, `tagged_on: null`, `github_tag: false`, and `published_on: null`. Run `python3 teaching_website/release_metadata.py --write` and commit the generated Rune file with them. The site’s heading, navigation, copy, and archive links derive from this metadata. For local version bumps, the shell and PowerShell bump scripts can generate and stage these files after you prepare the JSON and notes.
3. Build the site with the candidate binary and inspect the release page in each locale. Run the teaching build, reference inventory, and manual tests. Verify the feature’s relevant tests and the GitHub Linux, Windows, and Intel macOS checks for the candidate commit.
4. After review, merge the candidate into `main`, which triggers the GitHub Pages deployment. Push only the intended `v<VERSION>` tag on the approved release commit when authorized. The release workflow validates the JSON, package version, and tag, and builds the archives before publishing and notifying the Homebrew tap.
5. Verify the public site, GitHub release assets, and Homebrew workflow. Once the release is public, record the tag date from Git and publication date from GitHub in `release.json`, set `github_tag` to true, regenerate the Rune file, and check the link on `/releases/`.

For a local site build, use `python3 teaching_website/build_site.py --binary target/debug/vectrune --output _site`. Release metadata tooling requires Python 3.11 or newer.

# Git package metadata

This describes the experimental native Git dependency manager implemented in
`src/packages/` and `src/cli/deps.rs`; see `tests/dependencies.rs` for executable
examples. Packages can also advertise [native syntax contributions](native-extensions.md).

## The artifact catalog

`vectrune deps add health` and `vectrune deps add kafka` install from the
[official Vectrune catalog](https://vectrune.com/artifacts/). Use
`--version VERSION` for an exact catalog version, or
`--repository INDEX_URL` to select an independent catalog. Each catalog entry
pins a Git commit. The resulting manifest and lockfile restore directly from
Git. Native packages still require the corresponding shared library and local
approval. Use `vectrune deps list kafka` to see available versions and which
will be selected without a `--version` argument.

Independent catalogs can serve the same
[v1 JSON format](https://vectrune.com/artifacts/protocol.md) over HTTPS.
Package IDs are scoped to the selected index URL. They become local import
aliases unless overridden with `--name`.

## Authoring a package

Scaffold a starter manifest, example route, README, smoke test, usage guide,
and GitHub workflows. Choose an appropriate license before publishing.
Pass `--mit-license` with the copyright holder to generate a `LICENSE` file
and set the package license to MIT.

```sh
vectrune deps init my-addon --mit-license "Your Name"
cd my-addon
vectrune test tests/smoke.test.rune
vectrune docs/usage.rune -o html > usage.html
```

Update `docs/usage.rune` with your Git URL, commands, added sections and
builtins, and reusable Rune imports. Set the GitHub Pages source to **GitHub
Actions** to use the generated publishing workflow. Push `main` before
pushing the first release tag. If the first deploy does not start, run
**Publish usage guide** manually on `main` in the Actions tab. Update the
trigger if your default branch has another name.

Publish a reviewed Git revision and open a pull request against Vectrune
to add it to the official catalog. Include both the public guide URL and
the Rune source URL in the catalog entry. The
[authoring page](https://vectrune.com/artifacts/authoring/) lists the other
information to include. A separate workflow proposes catalog updates for
later releases using a repository secret. See the
[catalog protocol](../../teaching_website/artifacts/protocol.md#submitting-published-versions)
for credentials, native asset checks, and default promotion.

Put `vectrune.toml` at the Git repository root. Metadata is optional: packages
without a manifest, and existing dependency-only manifests, continue to work.
See [`examples/packages/health/`](../../examples/packages/health/) for a
complete local package.

A Rune library can share routes, functions, schemas, and components supported
by the consumer's runtime. Put package imports before the consumer's sections.
Choose section and route names that coexist with the consuming app. From a
separate consumer, link the scaffold with `vectrune deps install ../my-addon`
and import `pkg:my-addon/my-addon.rune`.

```toml
version = 1

[package]
name = "example-health"
version = "0.1.0"
description = "Example reusable liveness route"
authors = ["Vectrune contributors"]
license = "MIT"
repository = "https://example.com/example-health"
readme = "README.md"
keywords = ["rest", "health"]

[compatibility]
vectrune = ">=0.3.13"
hosts = ["native"]
app_types = ["REST"]

[exports]
health = "health.rune"
```

`version` is the manifest format version, not the package version. It defaults
to 1; other versions and unknown fields are rejected. `[package]`, when
present, requires a lowercase `name` (letters, digits, `_`, `-`) and a semantic
`version` (`MAJOR.MINOR.PATCH`, with optional prerelease/build metadata).
Description, authors, license, repository, readme and keywords are optional;
present strings and array entries must not be empty. Use an SPDX license
identifier where possible: Vectrune does not validate SPDX identifiers, URLs,
authorship, or ownership.

`[compatibility]` is optional. `vectrune` is an optional semantic version
requirement; `hosts` and `app_types` are optional arrays of nonempty strings.
These are **author declarations only**: the runtime validates their syntax but
does not check the running Vectrune version, host, or app type against them.
In particular, the example requirement is not a claim that the released
0.3.13 CLI includes the experimental dependency manager.

`[exports]` maps lowercase identifiers to existing package-relative `.rune`
files. `package.readme`, if present, must name an existing package-relative
file. Paths must stay inside the package and may not include `.` or `..`
components or backslashes. Export metadata is **informational**: it does not
restrict imports or create aliases. To import the example file, a consumer
still writes `import "pkg:health/health.rune"`, not `pkg:health/health`.
Metadata can supply the default dependency alias. Rune section names remain
shared across imports.

A `[native]` declaration lists a native owner and action names, while
`[native.sections]` maps each contributed section to its ABI configuration
key. Import the declaration with `import "pkg:alias"`. The package alias
selects the locked Git dependency and can differ from the owner. At runtime,
the operator-approved library is looked up by its declared owner. A package
can list contributed source section kinds in `[native].sources` to bind
them to core receiver jobs.

## Consuming and inspecting

With an experimental source build and Git installed:

```sh
vectrune deps add health
vectrune deps info health
```

`deps info` emits JSON with `alias`, locked `commit` and `sha256`, declared
`signer` (or `null`), and a `manifest` object, or `null` when the dependency
has no manifest. It verifies
the lockfile and cached package first; it does not fetch or execute code.
For a transitive dependency, pass its lockfile alias path, for example
`vectrune deps info outer/inner`. Every package along that path is checked
against its locked tree digest, and each edge must match the declaring
manifest. This is inspection, not authorization or signature verification:
the displayed signer is a declaration and may have been chosen by the parent
package. Inspecting the cached tree does not reverify signatures.
The published health package tag shown above predates package metadata, so its
`manifest` is `null`. The catalog selects `health` as the alias. For direct
Git sources, `deps add` uses `[native].owner` when declared, then
`[package].name`, then the repository basename. Pass `--name` to choose an
alias explicitly.

`deps add` preserves supported metadata values when adding a dependency, but
rewrites TOML and does not preserve comments or layout. Commit both
`vectrune.toml` and `vectrune.lock` and ignore `.vectrune/packages/`. Use
`--global` to manage a separate user-wide project for CLI tools. Application
imports resolve through the local project and its lockfile.
Use `vectrune deps install --locked` in CI. See
[Git dependencies](cli.md#git-dependencies-experimental) for
installation, updates, integrity checks, and supported Git URLs.

## Test a checkout

From the consuming project, run `vectrune deps install ../my-addon` to use an
add-on before publishing a Git revision. The link reads Rune source directly
from the checkout. For native packages, pass `--library PATH` to approve a
built library in the same command. Use `--override` to test under a pinned
alias and `vectrune deps remove ALIAS` to restore that pin. See
[local add-on testing](cli.md#local-add-on-testing) for direct library installs
and global scope.

## Dependencies and trust

A package can expose an existing executable as a terminal command through
`[command]`. The installed alias becomes the CLI name. The operator approves
an absolute executable and the package's current argument layout and limits.
See [package commands](cli.md#package-commands) for the manifest and workflow.

`[dependencies.alias]` uses the same Git/tag or Git/rev format in applications
and package manifests. For example, a package can declare:

```toml
[dependencies.shared]
git = "https://example.com/vectrune-shared.git"
tag = "v1.2.0"
```

Its Rune files can then import `pkg:shared/helpers.rune`. The alias is resolved
against the importing package's manifest, not the consuming project's manifest.
The consumer runs `deps install` to install and lock the entire graph, then
imports the parent as usual. Package installations do not use lockfiles found
inside dependencies: the consuming project's lockfile controls the graph.

Version 2 lockfiles record each dependency edge by its alias path, such as
`outer/shared`, including its source, exact commit and content digest. Separate
paths may use different commits of the same Git repository. The same source
reached through two paths is currently installed as two instances; importing
both may produce a section collision. Cycles are rejected with a path chain;
graphs are limited to 32 levels and 256 instances. Version 1 direct-dependency
lockfiles remain readable and work with `--locked`; `deps update` migrates them
to version 2. Missing, extra or changed graph edges fail locked installation.

Rune sections are not namespaced. When two different installed package
instances define the same section, loading fails with both source paths rather
than silently merging them. Multiple files inside one instance retain normal
merge behavior, as do overrides by local project files.

## Optional OpenPGP signature verification

Consumers can require an OpenPGP signature by adding a `signer` field with the
full **primary key fingerprint** to a dependency. Obtain the author's public
key and verify its fingerprint through a separate trusted channel before
importing it into the GnuPG keyring. For example, replace the URL and
fingerprint below with values you have independently verified:

```sh
gpg --import author-public-key.asc
gpg --fingerprint AUTHOR_KEY_ID
vectrune deps add https://example.com/author/package.git --name package \
  --tag v1.0.0 --signer 0123456789ABCDEF0123456789ABCDEF01234567
vectrune deps install
```

Equivalent manifest:

```toml
[dependencies.package]
git = "https://example.com/author/package.git"
tag = "v1.0.0"
signer = "0123456789ABCDEF0123456789ABCDEF01234567"
```

`signer` accepts a complete 40- or 64-hexadecimal-character primary key
fingerprint, case-insensitively. Git and GnuPG (`gpg` on `PATH`) must be
installed, and the public key must be in the local GnuPG keyring (including
the keyring selected by `GNUPGHOME`). Signing subkeys are accepted when GnuPG
reports the configured primary fingerprint. Git is configured to use OpenPGP
and `gpg` for this verification, regardless of Git's configured signing
format or `gpg.program`. Verification errors, missing keys, mismatched
fingerprints, expired or revoked signatures or keys fail installation.

For `tag`, the named tag must be an OpenPGP-signed **annotated tag** pointing
directly to the selected commit, with the same tag name inside the signed
object. The commit itself need not be signed. For `rev`, the specified commit
itself must be signed. Signers can create these with `git tag -s v1.0.0 -m
"Release v1.0.0"` or `git commit -S`, using a signing key configured in Git.
`deps update` resolves the current tag and verifies it; `deps install
--locked` requires the current tag to still resolve to the locked commit.
Signed dependencies are fetched and reverified on **every** installation,
even when cached, so a remote and GnuPG are required. Imports and `deps info`
check cached content against the lockfile but do not reverify signatures.

The fingerprint is the consumer's trust decision, not a proof of identity.
Do not accept a key or fingerprint solely from the package or the same
untrusted channel as the package. Existing dependencies without `signer`
remain unsigned. Transitive manifests may declare `signer` for their own
dependencies and those checks are enforced, but such declarations are chosen
by the parent author, not independently by the consumer. Signing a parent
authenticates its declarations, not unsigned children. There is currently no
separate trust store, signer rotation policy, or signature verification at
import time. A valid signature does not make Rune or native code safe, and
does not authenticate locally built native binaries.

For CI or an individual installation, the consumer can require a signer on
every direct and transitive edge:

```sh
vectrune deps install --locked --require-signed
# Use the same flag with deps update when resolving new revisions.
```

`--require-signed` rejects an edge without a `signer` before fetching that
edge, and uses the existing signature verification for every signed package.
Previously verified parent packages may already have been fetched and cached
when a later edge is rejected; the lockfile is not updated on failure. This
flag applies only to the current `install` or `update` invocation and is not
stored in the manifest or lockfile; use it on every relevant invocation.
It requires signatures, **not an independent consumer-approved signer for each
transitive dependency**: parent authors still choose child fingerprints, and
the keys must be present in the local GnuPG keyring. It does not enforce
signature checks during imports or native activation.

To restrict **every** direct and transitive signer to consumer-approved primary
fingerprints, pass one or more `--trusted-signer` flags:

```sh
vectrune deps install --locked \
  --trusted-signer 0123456789ABCDEF0123456789ABCDEF01234567 \
  --trusted-signer 89ABCDEF0123456789ABCDEF0123456789ABCDEF
```

`--trusted-signer` implies `--require-signed` and is also supported by
`deps update`. Each value must be a complete 40- or 64-hexadecimal-character
primary fingerprint, matched case-insensitively. Any declared signer outside
the allowlist is rejected before that dependency is fetched; signatures are
still verified against the declared primary key and local GnuPG keyring.
The same allowlist applies to the whole graph, not to individual package
paths, so any allowed key may sign any dependency. Verify each fingerprint
independently. This is a per-invocation policy: neither the allowlist nor a
successful verification is persisted as an activation grant. Pass the flags
again on future installs or updates; imports and `deps info` do not enforce it.
Native binaries, their dynamic dependencies, and code safety are not covered.

The metadata format supports native section, action, source, and tool
declarations. The [native package guide](native-extensions.md) describes
activation and ABI requirements. Version solving, registry identity,
namespaced sections, and export aliases remain future work.
The planned extension and Kafka milestones are tracked in the
[dependency and Kafka roadmap](dependency-kafka-roadmap.md).

Installation never runs package scripts. Importing and subsequently running
Rune code is not sandboxed. Metadata, including a repository URL or author
name, is self-declared and does not establish trust. The exact Git commit and
SHA-256 tree digest in the consumer lockfile determine installed content;
the declared package version is not used to select or authenticate it.

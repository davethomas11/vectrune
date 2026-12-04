# Native packages (experimental)

An installed Git dependency or local checkout can contribute a named section
and commands to a native REST app. The package manifest declares the syntax. The
operator separately approves the shared library that implements it. Single-app
and grouped REST CLI startup use the same activation path.

## Declare and import a package

Place this declaration in the dependency's manifest. This example describes a
package with a `@Sender/<instance>` section and `sender.send` command.

```toml
[native]
owner = "sender"
actions = ["sender.send"]

[native.sections]
Sender = "settings"
```

After installing the dependency under the alias `messages`, place
`import "pkg:messages"` before the app's sections. A bare package import reads
its native declaration. `import "pkg:messages/file.rune"` imports Rune source
and follows the usual section merge rules. An app can import both forms.
`deps install`, `deps info`, and `vectrune check` work with the manifest as
data. The native library is an operator-supplied artifact.

A contributed section accepts key-value settings and requires a simple
instance name. `@Sender/alerts` with `enabled = true` passes
`{"settings":{"enabled":true}}` to the library at initialization. Each
instance has its own worker. The library defines and validates its settings.
Native owners, section kinds, and actions must be unique across imports.
Instance names must be unique across contributed sections. Core sections,
core builtins, and the `extension.*` and `background.*` namespaces are
reserved.

```rune
import "pkg:messages"

@App
type = REST

@Sender/alerts
enabled = true

@Route/POST /alerts
run:
    event = parse-json body
    receipt = sender.send alerts event
    respond 201 receipt
```

A package command takes an instance name and a context value path. It writes
the result to its assignment target or the usual last-result variable. Known
rejections return HTTP 503. Unknown outcomes return HTTP 502. Add
`catch handler` after the two arguments to handle these operation failures
with an existing Rune function. The function receives `{status, message}`
as `$1`. Invalid syntax, a missing input or binding, and an undefined handler
fail the step.

Bindings are available in REST HTTP steps, app startup, custom not-found
handlers, and receiver jobs. A package can use [core receiver jobs](background-jobs.md#receiver-jobs)
for in-process asynchronous work. Browser, Lambda, WebSocket, and scheduled
`once`/`interval` job execution lack package bindings. Rust embedders can
supply their own authorized workers through
`build_rest_router_with_extension_bindings`.

## Approve a native library

For local development, install the checkout and approve its build in one step.
From the consuming project, run either form below.

```sh
vectrune deps install ../sender --library ../sender/target/debug/libsender.dylib
vectrune deps install ../sender/target/debug/libsender.dylib --manifest ../sender/vectrune.toml
```

Add `--global` to use a package tool from any directory. Add `--sha256 DIGEST`
for non-interactive approval. Reinstall after a build changes the library bytes.
Use `native status ALIAS` or `native revoke ALIAS` in the same scope to manage
its approval.

On macOS and Linux, approve a trusted shared library by the installed
dependency alias. The CLI displays the library path, project, native owner,
and SHA-256 for confirmation. Run from the project, use `--project DIR` to
select another project, or use `--global` for an installed global tool.

```sh
vectrune native approve messages /path/to/library
vectrune native status messages
vectrune app.rune
vectrune native revoke messages
```

Scripts and CI must supply `--sha256 REVIEWED_SHA256` from a trusted source.
`vectrune native inspect LIBRARY` prints a digest without loading the library.
The explicit-owner form `vectrune native approve LIBRARY --package OWNER`
also works for local development before dependency installation.

Startup verifies the library digest, project, owner, and platform against the
operator's local record. It loads the approved library using `{}` for
discovery and compares its reported owner, section names, actions, and
execution version against the package manifest before passing it any instance
settings. A dependency lock identifies Git source. The local approval
identifies library bytes, and operators review the relationship between
them. A rebuilt library with a changed digest requires fresh approval.
Native library loading and its dynamic dependencies have the application's
privileges. Digest checking and path-based loading are separate operations,
so the check does not prevent concurrent path replacement. Revocation applies
to future starts and reloads.
Vectrune waits for the extension's worker thread to exit before unloading
the library so native thread-local destructors can finish safely.

## Implement the ABI

Build the [Native Echo example](../../examples/packages/native-echo/) with
`cargo build` to produce a shared library, then install it from the example's
`consumer` directory. The example contains a manifest, a consuming REST app,
the ABI implementation, and a package tool that can run as `vectrune echo`.
Other languages can implement the same C exports and UTF-8 JSON protocol.
The [native connector guide](../../teaching_website/parts/pages/artifacts.rune)
displays the same Rust source and Cargo manifest as the downloadable example.

Use the declarations in [the native extension header](../../native/extensions/v1.h).
The host checks the ABI version and required symbols, creates an instance on a
dedicated thread, and calls that instance serially. The library owns and frees
response buffers and joins its own threads at destruction. Panics and
exceptions must stay inside the library. Serialized configuration, request,
and response payloads each have an 8 MiB limit, including the JSON envelope
where applicable. The host omits native error response bodies from formatted
errors.

The library must accept `{}` for discovery. It receives version-1 request
envelopes with an action and input. An `extension.describe` request with
`null` input returns a descriptor such as:

```json
{"version":1,"owner":"sender","sections":["Sender"],"actions":["sender.send"],"execution":1}
```

An `extension.execute` request carries the declared command and its input
in a version-1 envelope.

```json
{"version":1,"action":"extension.execute","input":{"action":"sender.send","input":{"message":"hello"}}}
```

Return status 0 with a JSON report for the observed outcome.

```json
{"outcome":"acknowledged","result":{"accepted":true}}
{"outcome":"failed"}
{"outcome":"unknown"}
```

Use `failed` when the operation was known to be rejected, and `unknown` when
effects are uncertain. The host treats a malformed report or invocation error
as unknown. A worker admission rejection is a known failure. The CLI allows
64 admitted calls per instance. Native calls are serialized on each worker
and synchronous inside the library. Shutdown drains accepted receiver work,
then closes and joins native workers. A blocking invocation or destructor can
delay shutdown. The host does not cancel an invocation already executing or
automatically retry.

The Rust modules under [`src/native/`](../../src/native/) also support direct
ABI invocations, standalone contribution validation, and inert artifact
inspection. The ABI and package contract are experimental.

## Package event sources

A package can also list section kinds in `[native].sources`. The library
reports matching names in the `sources` array of `extension.describe`.
Each source instance requires `receiver = jobName`, which selects one
existing `@BackgroundJob` in receiver mode. Vectrune consumes this setting
before passing the remaining configuration to the library. Each job can be
bound to one source. Source-bound receivers run directly without the HTTP
queue or its status history.

The host invokes `extension.poll` with `null` input. A successful call returns
`null` when idle or `{"event": ...}` for one pending event. Poll calls should
return promptly when idle. The host runs the receiver's ordinary Rune steps
and invokes `extension.ack` with `null` input only after successful completion.
The library acknowledges that pending event and returns `null` with status 0.
The host asks for the next event after acknowledgement completes.

A polling, handler, or acknowledgement failure stops the supervising service.
Source handlers have a 60-second execution timeout. A shutdown that interrupts
a handler can leave its event pending, and a shutdown during acknowledgement
can leave its outcome uncertain. The package owns checkpointing and replay.

## Package tools

A direct dependency can provide a local Rune tool through its manifest.
Invoke it with `vectrune <dependency-alias> --help` from the consuming
project or install it with `deps add ... --global` and `deps install --global`
to run it from any directory. Local aliases take precedence over global tools.
The tool uses the native approval for its own installation scope. Core CLI
commands and existing files keep their usual meaning.

```toml
[native.tool]
entrypoint = "tools/observer.rune"
description = "Open a local topic observer"
section = "Observer/browser"

[native.tool.options]
observe-topic = "topic"
host = "bootstrap_servers"
security = "security"
```

The entry point is a package-relative REST Rune file that declares the target
section. Each option is required and its value is passed as a string in that
section's settings. A tool can serve a Rune-Web frontend and native action
routes, and can run source-bound receiver jobs under the normal supervisor. Vectrune binds a loopback port, prints the URL, and opens it in a
browser. Use `--no-browser` for terminal-only startup.

For a separate service in another language, use HTTP from Rune. A native
connector can wrap a specific operator-configured executable. Rune has no
general-purpose subprocess builtin. A conventional shell launcher on `PATH`
can also invoke a Rune file with `vectrune`; this gives the app a terminal
command without adding a package tool.

## Kafka example

The [vectrune-kafka package](https://github.com/davethomas11/vectrune-kafka)
maps `@Kafka/<instance>` to the connector's producer configuration and
declares `kafka.publish`. Its [Orders API example](../../examples/api/kafka_orders.rune)
validates an order with `verify` and offers direct publishing and
in-memory queueing. Follow the connector's setup instructions to install a
revision with the native manifest and approve its compiled library. The
connector supports plaintext producers and consumers.
[The consumer example](../../examples/api/kafka_consumer.rune) binds a
topic and consumer group to a receiver job. It commits an offset after the
receiver succeeds. TLS/SASL and transactions remain future work.

The following CLI test uses a trusted library and an isolated broker with a
pre-created single-partition topic.

```sh
VECTRUNE_KAFKA_TEST_LIBRARY=/absolute/path/to/trusted/library \
VECTRUNE_KAFKA_TEST_BOOTSTRAP=127.0.0.1:19092 \
VECTRUNE_KAFKA_TEST_TOPIC=vectrune-integration \
cargo test --locked --test kafka_cli_activation -- --ignored
```

The CLI test checks acknowledgements for direct and queued publishing. The
connector repository's broker tests also check record readback.

The connector also supplies a read-only topic observer with an animated
WebSocket live feed and a retained-offset query panel. Install a revision
with `[native.tool]`, approve its corresponding library, and run the command
from the project using the `kafka` alias.

```sh
vectrune kafka --observe-topic orders --host 127.0.0.1:19092 --security plaintext
```

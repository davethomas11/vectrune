# Tiny Rune

Tiny Rune is an experimental ahead-of-time compiler for small Rune microservices. The Linux executable runs directly on Linux or in a `scratch` Docker image. The macOS executable runs directly on Apple Silicon and Intel Macs. The Windows executable runs directly on Windows x64. The ARM64 kernel build boots on QEMU's `virt` machine and handles HTTP bytes on its serial port. The [examples](../../runtime/tiny-rune/examples/) and compiler use the repository's MIT license. Builds ship a copy with the executable.

## Why Tiny Rune

Tiny Rune is designed for custom container images that serve a small, well-defined
HTTP contract, such as a health endpoint or an internal request validator. The
compiler selects the request-handling features the application uses at build
time. The goal is a small executable and modest resource use, with fewer
deployed components to inspect and maintain. The generated Dockerfile uses
`scratch` and runs the service as a non-root user. Ingress, authentication, and
access to files or secrets remain deployment decisions.

## Check compatibility

Run `vectrune tiny check` with a Rune file and the intended target. The command uses the same source and target checks as a build. It reports unsupported sections, settings, routes, and steps with the section or route where it found them. It exits `0` for supported files and `1` for compatibility failures.

```sh
cargo build --no-default-features --bin vectrune
./target/debug/vectrune tiny check runtime/tiny-rune/examples/limits.rune
./target/debug/vectrune tiny check runtime/tiny-rune/examples/persistent.rune --target kernel
```

The default is `linux/arm64`. Select `--arch amd64` for x86-64 or `--arch native` to use the running Vectrune binary’s CPU architecture. Use `--target macos` for a Mac, `--target windows` for Windows x64, or `--target kernel` for the ARM64 QEMU guest. `json-file` persistence is available on Linux, macOS, and Windows. Vectrune embeds the compatibility rules and runs them using Python 3.10 or newer on `PATH` (`python3` on macOS and Linux, `python` on Windows). Run the installed CLI from any directory. The check produces no build artifacts.

The checkout also provides `python3 runtime/tiny-rune/build.py check app.rune`. Its `--vectrune` flag selects the host parser binary.

## Compiler parity 1

The Vectrune REST runtime is the reference for supported behavior. Run the same `.rune` source in both implementations and compare observable HTTP behavior.

| Capability | Parity 1 coverage |
| --- | --- |
| Literal GET routes | Status, media type, and exact body for a constant JSON response |
| Final path parameter | One interpolation with printable ASCII, including percent-encoded spaces |
| HEAD | GET status and content length with an empty response body |
| Route dispatch | `404` for an unknown route, `405` and `Allow` for an unsupported method on a known route |

Build the Docker or QEMU target from `greeting.rune` using the commands below. Start the Vectrune reference and run the checks from another terminal.

```sh
vectrune runtime/tiny-rune/examples/greeting.rune --port 3001
```

```sh
python3 runtime/tiny-rune/smoke.py 3000 --reference-port 3001
python3 runtime/tiny-rune/smoke.py 8301 --serial --reference-port 3001
python3 runtime/tiny-rune/check_sizes.py
```

The checks cover the values in the table. Tiny Rune has its own transport limits and bad-request checks. Unicode path parameters, Vectrune's `?pretty` formatting, and Vectrune's handling of malformed percent escapes are outside this baseline.

### Size regression check

The check compiles three two-route applications. All return the same bodies for `GET /health` and `GET /hello/Ada`. Only the second route's needs change. The check requires strict size growth as each capability is added. The script also builds JSON echo and uses the Rust targets listed below.

| Target | Literal route | Parameter match with constant response | Parameter match with interpolation |
| --- | ---: | ---: | ---: |
| Linux amd64 | 2,576 B | 2,592 B | 2,928 B |
| Linux arm64 | 2,888 B | 2,912 B | 3,104 B |
| ARM64 kernel | 2,488 B | 2,520 B | 2,704 B |

These measurements use Clang 21 and stripped ELF executables. Sizes vary with the toolchain and application data.

## Compiler parity 2

[`echo.rune`](../../runtime/tiny-rune/examples/echo.rune) adds `POST /echo` alongside `/health`. The compiler supports a literal POST path with `data = parse-json` and `respond 200 data`, using the same local variable in both steps. Echo builds link the same `serde_json` version as Vectrune. The compiled route returns the compact JSON representation for objects, arrays, strings, numbers, booleans, and `null`. Missing, empty, and malformed JSON return `500` with Vectrune's parser diagnostic. Invalid UTF-8 returns `400` with the corresponding diagnostic.

The compiled server accepts `Content-Length` or chunked request framing, with `Expect: 100-continue` support. Tiny Rune caps the decoded body at 4 KiB and responds `413` above that limit. Transport limits and the existing `?pretty` exclusion apply. The parity tests check response status, content type, length, and body on both runtimes. They also check Tiny Rune's body limit and rejection of ambiguous framing.

The size check builds two applications with `/health` and `/echo`. The GET-only build returns a constant from `/echo`. The POST build parses the request body. Along with checking the file sizes, the test reads the linker maps and verifies that the GET-only build contains neither the body reader nor the JSON library.

| Target | GET-only executable | JSON echo executable | Echo Docker image |
| --- | ---: | ---: | ---: |
| Linux amd64 | 2,624 B | 37,408 B | 45,185 B |
| Linux arm64 | 2,880 B | 38,664 B | 46,441 B |
| ARM64 kernel | 2,488 B | 38,144 B | |

## Compiler parity 3

[`orders.rune`](../../runtime/tiny-rune/examples/orders.rune) adds a validated `POST /orders`. Use `verify body as Schema into local` with a flat `@Schema` containing required `string`, `number`, or `bool` fields. Use `respond 201 {key: local.field}` to return an object containing selected fields. The compiler checks the schema and the response field references before linking. Both runtimes use the same validation code and return `400` for invalid JSON, a non-object body, missing fields, or a type mismatch. Extra fields are accepted and only the selected fields appear in the `201 Created` response.

Build `orders.rune` using the Docker or QEMU commands in this guide. Start the reference with `vectrune runtime/tiny-rune/examples/orders.rune --port 3001`, then test the compiled service.

```sh
curl -fsS --data-binary '{"id":9,"item":"cup","quantity":2,"rush":false}' http://127.0.0.1:3000/orders
python3 runtime/tiny-rune/smoke.py 3000 --orders --reference-port 3001
python3 runtime/tiny-rune/smoke.py 8301 --serial --orders --reference-port 3001
```

The size check builds two apps with the same route paths and schema. It verifies that the echo-only binary is smaller and its linker map lacks the validator. The validation-only build also omits the echo handler.

| Target | Echo-only binary | Validation and projection binary | Orders Docker image |
| --- | ---: | ---: | ---: |
| Linux amd64 | 37,472 B | 42,144 B | 49,921 B |
| Linux arm64 | 38,664 B | 43,080 B | 50,857 B |
| ARM64 kernel | 38,144 B | 42,560 B | |

## Compiler parity 4

[`limits.rune`](../../runtime/tiny-rune/examples/limits.rune) verifies an order and compares its quantity with `10`. The accepted branch returns `201` with the order ID, item, and a literal boolean. The rejected branch returns `422` with the requested quantity, the limit, and a message. The parity checks compare both responses and include the exact boundary, a fractional quantity, and validation failures before branching.

The compiler supports one `if`/`else` after `verify` on a literal POST route. Compare a verified `number` field with a finite numeric literal using `==`, `!=`, `<`, `<=`, `>`, or `>=`. Each branch must have one object response. Response members can be literals or direct accesses to verified fields. The compiler pre-encodes constant JSON, and the runtime inserts the selected field values. The supported profile uses ordinary Rune syntax.

Tiny Rune calls a host Vectrune binary once per build. Vectrune parses the document and branch blocks, parses object responses with the existing expression parser, and lowers the supported subset. The host invocation for `limits.rune` took a median of about 0.12 seconds across 30 runs on the development machine, including process startup. The deployed application runs numeric comparisons and renders the selected response. The linker maps confirm that it contains neither of Vectrune's parsers.

The size check also compares a verified order app with and without the conditional response. Builds without `if`/`else` omit the condition evaluator.

| Target | Unconditional binary | Conditional binary | Conditional Docker image |
| --- | ---: | ---: | ---: |
| Linux amd64 | 42,144 B | 42,784 B | 50,561 B |
| Linux arm64 | 43,080 B | 43,784 B | 51,561 B |
| ARM64 kernel | 42,560 B | 43,328 B | |

Build `limits.rune` with the same Docker or QEMU commands in this guide. Start the reference with `vectrune runtime/tiny-rune/examples/limits.rune --port 3001` and run the matching check.

```sh
python3 runtime/tiny-rune/smoke.py 3000 --limits --reference-port 3001
python3 runtime/tiny-rune/smoke.py 8301 --serial --limits --reference-port 3001
```

## Compiler roadmap

| Order | Capability | Acceptance check |
| --- | --- | --- |
| 1. Baseline | Literal GET, implicit HEAD, final path parameter, record-shaped JSON responses, text interpolation | The HTTP parity suite and three-variant size regression check pass. |
| 2. JSON echo (verified) | Bounded POST request bodies, `parse-json`, local assignment, and returning a parsed value | The same `POST /echo` source returns the same values and errors in Vectrune and Tiny Rune for valid, missing, and malformed bodies. A GET-only build omits body framing and JSON parsing. |
| 3. Input validation (verified) | Flat schema verification, JSON field access, and projected `201` responses | The orders fixture matches Vectrune on success and validation errors. Echo-only builds omit validation. |
| 4. Conditions and response shaping (verified) | Numeric `if`/`else` on verified fields with literal and projected object responses | Vectrune parses the source at build time. Shared HTTP tests cover both branches, and unconditional apps omit the condition evaluator. |
| 5. CRUD methods (verified) | GET, HEAD, POST, PUT, PATCH, DELETE, and `204` responses | Native and compiled services match routing, status, response bodies, and `Allow` headers. |
| 6. Optional persistence (verified) | One JSON object per `json-file` datasource on Linux, macOS, and Windows | Shared tests cover create, replace, patch, read, and delete across process restarts. Linker maps verify that stateless builds omit the storage adapter. |

Use existing Rune syntax for each milestone. The compiler lowers the supported route shapes from Vectrune's parsed document. Query and header access and general-purpose expressions remain future extensions. Keep request handling capabilities selected from the application at build time. Each optional capability gets a parity case and a paired size check with and without that capability. Games, rendering, and audio are outside the microservice profile.

## CRUD and optional persistence

[`crud.rune`](../../runtime/tiny-rune/examples/crud.rune) demonstrates all five CRUD methods on `/item`, with implicit HEAD on GET. POST, PUT, and PATCH can parse JSON or verify it against a schema before shaping or branching on the response. DELETE can return an empty `204`, with no content-length header. A request using a different method on a declared path receives `405` and `Allow`.

[`persistent.rune`](../../runtime/tiny-rune/examples/persistent.rune) uses a `json-file` datasource with `native_path = data/item.json`. Relative paths are based on the source directory in Vectrune and the working directory in Tiny Rune. The parent directory must already exist and be writable. The Tiny Rune adapter runs on macOS and Linux, including scratch containers with a data mount. The stateless fixture also builds for the QEMU kernel.

| Method | Operation | Status and behavior |
| --- | --- | --- |
| GET | `get` | `200` with the stored object, or `404` when absent |
| POST | `create body` | `201` with the new object, or `409` when it already exists |
| PUT | `put body` | `200` with the replacement object, including upserts |
| PATCH | `patch body` | `200` with the merged object, or `404` when absent. Supplied top-level fields replace their previous values, including `null`. |
| DELETE | `delete` | `204` when removed, or `404` when absent |

The adapter stores one JSON object per datasource, up to 4 KiB. It locks operations and atomically replaces the document through a sibling temporary file. Linux and macOS sync the file and directory after a successful mutation. Windows flushes the replacement file and uses a write-through rename. Use a local filesystem that supports file locking and atomic rename. Keep the mount across container restarts.

```sh
vectrune tiny build runtime/tiny-rune/examples/persistent.rune -o target/tiny-rune/persistent
docker build --platform linux/arm64 -t tiny-rune:persistent target/tiny-rune/persistent
mkdir -p target/tiny-rune/persistent-data
docker run --rm --read-only --user "$(id -u):$(id -g)" \
  -p 127.0.0.1:3000:3000 -v "$PWD/target/tiny-rune/persistent-data:/data" tiny-rune:persistent
```

Run `smoke.py 3000 --storage write`, restart with the same mount, then run `--storage delete`. Restart again and run `--storage empty` to check that the deletion persisted. Use `--reference-port` with a separate native Vectrune data directory to compare the same requests against the native server. The stateless parity fixture uses `smoke.py 3000 --crud`.

| Target | Stateless CRUD binary | Persistent CRUD binary | Persistent Docker image |
| --- | ---: | ---: | ---: |
| Linux amd64 | 45,088 B | 50,336 B | 58,113 B |
| Linux arm64 | 45,768 B | 49,736 B | 57,513 B |
| ARM64 kernel | 45,184 B | | |

The size check verifies that stateless binaries omit the JSON storage handler, file operations, and storage-specific syscall entry point.

## Run directly on macOS

The macOS build uses Clang, the macOS SDK and its linker from Apple's command-line tools, and Python 3.10 or newer. JSON routes additionally need Cargo and the relevant Rust target (`aarch64-apple-darwin` or `x86_64-apple-darwin`). The build targets macOS 12.0 by default. Set `MACOSX_DEPLOYMENT_TARGET` to select another version supported by your toolchain.

```sh
vectrune tiny check app.rune --target macos --arch native
vectrune tiny build app.rune --target macos --arch native -o tiny-mac
./tiny-mac/vectrune-rest
```

The Mach-O executable links macOS's system library. It listens at `127.0.0.1:3000` by default. Run `VECTRUNE_PORT=8080 ./tiny-mac/vectrune-rest` to choose another port. Select `--arch amd64` to build for Intel or `--arch arm64` for Apple Silicon. Linux ARM64 and x86-64 executables run directly on their matching Linux hosts from `rootfs/vectrune-rest`.

```sh
python3 runtime/tiny-rune/test_hosted.py --target macos
python3 runtime/tiny-rune/check_sizes.py --macos-only
```

Run both commands with a checkout build of Vectrune in `target/debug`. To test the Intel build with its Rust target installed, use `--arch amd64` for the parity script and `--macos-arch amd64` for the size script. The parity suite runs each executable directly and checks storage across process restarts. The size suite checks live linker symbols and measures file-backed sections separately from Mach-O page padding and signatures.

| macOS architecture | GET-only file | Stateless CRUD file | Persistent CRUD file |
| --- | ---: | ---: | ---: |
| Apple Silicon | 34,272 B | 68,000 B | 68,528 B |
| Intel | 13,368 B | 50,952 B | 59,616 B |

## Run directly on Windows

Use Python 3.10 or newer and Zig 0.14.1 on the build host. Routes that use JSON also need Cargo and the Rust `x86_64-pc-windows-gnu` target. The builder can produce the Windows executable on macOS, Linux, and Windows. Install the Rust target with `rustup target add x86_64-pc-windows-gnu` and use `--zig PATH` to select a Zig executable when it is outside `PATH`.

```powershell
vectrune tiny check app.rune --target windows
vectrune tiny build app.rune --target windows -o tiny-win
$env:VECTRUNE_PORT = "8080"
.\tiny-win\vectrune-rest.exe
```

`--target windows` defaults to `--arch amd64`. `--arch native` also selects amd64 when Vectrune itself is running as an x64 process. The executable uses Windows system DLLs and listens on `127.0.0.1:3000` unless you set `VECTRUNE_PORT`. For a persistent app, create its configured data directory in the directory where you start the executable.

```powershell
python runtime/tiny-rune/test_hosted.py --target windows
python runtime/tiny-rune/check_sizes.py --windows-only
```

The parity suite runs against full Vectrune on Windows and restarts the persistent service. The size suite can also cross-build on macOS or Linux. It measures the on-disk PE files, compares file-backed section sizes before alignment, and checks linker maps for the feature code.

| Windows x64 example | Executable |
| --- | ---: |
| GET-only | 5,120 B |
| POST echo | 40,960 B |
| Stateless CRUD | 47,616 B |
| Persistent CRUD | 52,736 B |

## Docker

Run `vectrune tiny build` with Python 3.10+, Clang, and LLD on the host. The Vectrune binary carries the builder and runtime sources. It also finds the LLD distributed with Rust when `ld.lld` is absent from `PATH`. Use `--clang PATH` or `--lld PATH` to override the tools. With no `--output`, artifacts go to `target/tiny-rune/<source>-<target>-<arch>` under the current directory.

```sh
cargo build --no-default-features --bin vectrune
./target/debug/vectrune tiny build runtime/tiny-rune/examples/health.rune -o target/tiny-rune/health
docker build --platform linux/arm64 -t tiny-rune:health target/tiny-rune/health
docker run --rm --read-only -p 127.0.0.1:3000:3000 tiny-rune:health
```

Use `--arch amd64` in the build command and `--platform linux/amd64` in the Docker command for an x86-64 image. The Linux build writes a standalone static executable at `rootfs/vectrune-rest` inside the context. With `--arch native`, that executable matches the host CPU architecture and runs on Linux. On a macOS or Windows host, use a Linux container or VM to run it. Check the endpoint and the local image size in another terminal.

```sh
curl -fsS http://127.0.0.1:3000/health
python3 runtime/tiny-rune/smoke.py 3000 --health-only
docker image inspect --format '{{.Size}}' tiny-rune:health
```

The health endpoint returns `{"ok":true}`. Build `greeting.rune` to add `/hello/{name}` and omit `--health-only` when testing that build.

```sh
vectrune tiny build runtime/tiny-rune/examples/greeting.rune -o target/tiny-rune/greeting
docker build --platform linux/arm64 -t tiny-rune:greeting target/tiny-rune/greeting
docker run --rm --read-only -p 127.0.0.1:3000:3000 tiny-rune:greeting
```

To build a JSON sample and run the size checks, install the Rust targets. A GET-only build can use a prebuilt host Vectrune binary and standalone LLD with Python and Clang.

```sh
rustup target add aarch64-unknown-none x86_64-unknown-linux-musl
vectrune tiny build runtime/tiny-rune/examples/echo.rune -o target/tiny-rune/echo
docker build --platform linux/arm64 -t tiny-rune:echo target/tiny-rune/echo
docker run --rm --read-only -p 127.0.0.1:3000:3000 tiny-rune:echo
```

In another terminal, start `vectrune runtime/tiny-rune/examples/echo.rune --port 3001`. Then run the following commands.

```sh
curl -fsS --data-binary '{"hello":"world"}' http://127.0.0.1:3000/echo
python3 runtime/tiny-rune/smoke.py 3000 --echo --reference-port 3001
python3 runtime/tiny-rune/check_sizes.py
```

## Linux-free QEMU guest

```sh
vectrune tiny build runtime/tiny-rune/examples/greeting.rune \
  --target kernel -o target/tiny-rune/kernel-greeting
qemu-system-aarch64 -machine virt -cpu cortex-a57 -m 32M -nic none \
  -display none -monitor none -serial tcp:127.0.0.1:8301,server=on,wait=off \
  -kernel target/tiny-rune/kernel-greeting/vectrune-kernel.elf
```

In another terminal, query QEMU's TCP-to-UART connection.

```sh
curl -fsS http://127.0.0.1:8301/hello/Ada
python3 runtime/tiny-rune/smoke.py 8301 --serial
```

For JSON echo over serial, build `echo.rune` with `--target kernel`, boot its ELF with the same QEMU command, and run `smoke.py 8301 --serial --echo --reference-port 3001` with the Vectrune echo reference listening on port 3001.

The guest kernel initializes the stack and the PL011 UART. QEMU provides the host TCP socket. The guest has no filesystem, TCP/IP stack, or network driver. The serial link expects complete requests from one client at a time. The Docker image uses the Linux host kernel and TCP stack.

## Supported source and size

Use an `@App` section with `type = REST`, followed by routes using the methods and response patterns above. A static route accepts a literal path or one final named segment and contains one `respond` step. The response can be a literal JSON object or a quoted string with up to one `{path.params.name}` interpolation of that segment. A GET route also serves HEAD. A persistence route uses a literal path and a declared `json-file` datasource. The server limits request headers to 4 KiB and handles one request at a time. Interpolated path segments accept printable ASCII after percent decoding. The compiler rejects source outside this profile, including imports, additional steps, and other application settings.

The compiler emits the declared routes and their response data. The build omits path matching for parameters, interpolation, request-body framing, and the JSON runtime when no route uses those features. The linker discards unreachable sections.

Reference measurements in bytes using Clang 21 with size optimization and stripped ELF output.

| Sample | Target | Executable | Docker image size | Gzipped rootfs layer |
| --- | --- | ---: | ---: | ---: |
| `/health` | Linux amd64 | 2,464 | 3,790 | 2,430 |
| `/health` | Linux arm64 | 2,680 | 4,006 | 2,521 |
| `/health` and `/hello/{name}` | Linux amd64 | 2,928 | 4,254 | 2,800 |
| `/health` and `/hello/{name}` | Linux arm64 | 3,104 | 4,430 | 2,836 |
| `/health` | ARM64 kernel | 2,280 | | |
| `/health` and `/hello/{name}` | ARM64 kernel | 2,704 | | |

Docker's reported image size includes the executable and license. The generated `layer.tar.gz` contains the same two files with normalized metadata. Registry manifests and configs add overhead. The kernel measurement is the bootable ELF file on disk.

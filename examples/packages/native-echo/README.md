# Native Echo add-on

Build this experimental C ABI v1 example with Rust and Cargo on macOS or
Linux. Use a Vectrune build that supports local add-on installation.

```sh
cargo build
cd consumer
vectrune deps install .. --library ../target/debug/libvectrune_native_echo.dylib
vectrune app.rune
```

On Linux the library ends in `.so`. Approve your build when prompted.
In a second terminal, run `curl http://127.0.0.1:3000/echo`. The response
contains `{"text":"Hello Vectrune"}`.

Stop the app and try the package command from the same consumer directory.

```sh
vectrune echo --help
vectrune echo --prefix Hi --no-browser
```

Open `/echo` on the printed loopback URL to see `{"text":"Hi Vectrune"}`.
The command loads `tool.rune`, fills the `prefix` setting on `@Echo/local`
and serves it as a local REST app. Use the same install command with
`--global` to make the command available from other directories.

`src/lib.rs` implements the five functions in Vectrune's `native/extensions/v1.h`.
The download includes a copy of the header as `v1.h`.
The JSON request protocol lets a connector written in any language that can
export this C ABI supply the same action.

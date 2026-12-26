# kiln - WebAssembly runtime CLI

Command-line runner for WebAssembly core modules, with WASI Preview 2 host
support. `kiln <module.wasm>` runs a module and exits; it is not a daemon.

## Components

kiln runs core modules. A Component Model component is lowered to a core
module at build time with [meld](https://github.com/pulseengine/meld) (RFC #46),
then run with kiln:

```bash
meld fuse --exports world hello_rust.wasm -o hello_rust.core.wasm
kiln hello_rust.core.wasm
```

kiln does not run unfused components yet: it refuses them before anything runs,
and names this command. A component that exports two versions of `wasi:cli/run`
is refused after fusing as well.
kiln reads files up to 8 MiB.

## Installation

```bash
cargo build -p kilnd --release
# binary: target/release/kiln
```

## Usage

```bash
# Run a command module via its wasi:cli/run entry
kiln app.core.wasm

# Invoke a named export with core-scalar arguments and print its result
kiln --invoke add --arg 21 --arg 2 lib.core.wasm

# With resource limits
kiln --fuel 1000000 --memory 2097152 app.core.wasm

# Report the version
kiln --version
```

`--memory` counts per memory, not in total, and `--fuel` does not limit the
memory for local variables. If you don't trust a program, don't rely on these
two limits alone.

`kiln --help` lists every option. `--help` and `--version` exit 0; an unknown
flag exits 2 with usage on stderr.

## License

MIT License

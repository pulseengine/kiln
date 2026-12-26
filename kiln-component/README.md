# kiln-component

WebAssembly Component Model support for Kiln.

**Not for use yet.** The `kiln` program does not use this library: it runs core
modules, and components that [meld](https://github.com/pulseengine/meld) fused
into one. Do not run components with this library directly. It does not handle
every valid component correctly, and it can leave out a part of a component
without an error.

To run a component:

```bash
meld fuse --exports world my_component.wasm -o fused.wasm
kiln fused.wasm
```

## Component Model Support

What the library contains so far:

- Component sections (types, imports, exports, modules)
- Alias resolution
- Canon lift/lower for host calls
- WASI Preview 2 interface matching

## WASI Preview 2

Interfaces it knows:

- `wasi:cli/stdout` - Standard output
- `wasi:cli/stderr` - Standard error
- `wasi:io/streams` - Stream operations

Additional interfaces in development.

## no_std Support

Works in `no_std` environments using bounded collections from `kiln-foundation`.

## License

MIT License

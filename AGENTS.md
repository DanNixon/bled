# AGENTS.md

BLED is a controller for WS2812-compatible LED fixtures.
A Rust firmware runs on RP2350 boards, effects are WebAssembly modules compiled from Rust, and control happens over BLE or USB via a browser UI.

This file documents how to build, test, and change each component, plus the non-obvious conventions that are easy to get wrong.

## Toolchain and environment

- Everything is driven through `just` inside the Nix dev shell defined in `flake.nix`.
  Run recipes as `nix develop -c just <recipe>`.
- `rust-toolchain.toml` defines the Rust version and edition in use, with targets `thumbv8m.main-none-eabihf` (firmware) and `wasm32-unknown-unknown` (effects, web).
- The dev shell provides any required tools for building, testing, validation, etc.
  Do not assume these are on the host PATH; use the dev shell.

## Essential commands

Run from the repo root:

```sh
nix develop -c just check         # alejandra + typos + effects + every subproject check
nix develop -c just build         # firmware, effects dist, and web builds
nix develop -c just fmt           # alejandra only (Rust formatting is per-crate `just fmt`)
nix develop -c just size-report   # firmware + effect WASM sizes as Markdown
```

The top-level `check` fans out to each subproject's own `check` recipe.
Per component:

| Dir | check | build | notes |
| :-- | :-- | :-- | :-- |
| `lib/core` | `clippy` + `test` + `fmt --check` | (library) | `just test` runs `cargo test -F alloc` |
| `lib/effect` | `clippy` + `test` + `fmt --check` | (library) | effect SDK |
| `firmware` | `clippy` (all 4 boards) + `fmt --check` | per-board | no tests (`test = false`) |
| `web` | `clippy` (wasm) + `test` (host) + `fmt --check` + `cargo deny check` | `trunk build --release` | `just serve` runs `trunk serve`; Leptos CSR rewrite, in progress, see below |
| `web-legacy` | `clippy` + `test` + `fmt --check` | `wasm-pack build --target web --out-dir app/pkg` | `just serve` serves `app/` on :8080; being replaced by `web/`, see below |
| `effects` | all effects `check` | all effects `build` | `just -f effects/Justfile dist` assembles `effects/dist` and `web-legacy/app/effects` |
| `effects/*` | `clippy` (wasm) + `test` + `fmt --check` | `cargo build --release --target wasm32-unknown-unknown` then `wasm-opt -Oz` | via `effects/effect.just` |
| `pcb/*` | n/a | `fab`, `step`, `stl`, `case` | kikit / kicad-cli / openscad |

Run a subproject recipe directly with `nix develop -c just -f <dir>/Justfile <recipe>`.

`just -f effects/Justfile dist` builds every effect, copies WASM + presets + assets into `effects/dist` and `web-legacy/app/effects`, and writes `web-legacy/app/effects/manifest.json`.
That manifest exists because static hosts (GitHub Pages) do not expose directory listings; the web simulator fetches it to discover bundled effects.

> **In-progress migration:** the web UI is being rewritten from scratch in Leptos (client-side rendering, built with Trunk) directly in `web/`.
> Until it reaches feature parity, the working vanilla-JS UI and its `bled-wasm` wasm-bindgen crate live in `web-legacy/` and remain wired into `just check`/`just build`/CI.
> `web-legacy/` is deleted, and `web/` takes over in the table above, once the rewrite has parity.

## Repository layout

- `lib/core/` - `bled-core`, the shared `no_std` crate: config types, effect ABI, effect manifest/buffer/preset/playlist types, RPC request/response definitions, pixel buffer, device info.
  Used by firmware (with `defmt`), the web WASM build (with `alloc`), and effects.
- `lib/effect/` - `bled-effect`, the SDK for authoring effects in Rust.
  Provides the guest `Effect` trait, `Frame`/`Context`, the runtime, `wasm_effect!`, and a `presets` module (behind the `std` feature) for emitting preset JSON at build time.
- `firmware/` - the `no_std` embassy async firmware for RP2350.
- `web/` - the Leptos (client-side rendering) web UI, in progress; built with Trunk.
- `web-legacy/` - the previous `bled-wasm` wasm-bindgen crate and vanilla JS Web Components UI, kept until `web/` reaches feature parity.
- `effects/` - example effect crates compiled to WASM.
- `pcb/` - KiCad projects, shared libraries (`lib/`) and CAD files.
- `docs/` - user-facing documentation.

## Conventions and gotchas

- Any markdown files, embedded markdown or comments should use [semantic line breaks](https://sembr.org).
- **`unused_crate_dependencies = "deny"`** is set in every Rust crate.
  If you stop using a dependency, remove it from `Cargo.toml` or the build fails.
- `lib/core` is `no_std` with two feature axes: `alloc` (enables `serde/alloc` and the dynamic manifest types) and `defmt` (embedded logging).
  Choose features per consumer (firmware = `defmt`, web = `alloc`).
- `lib/core` uses `nutype` newtypes (`DeviceName`, `PathString`, `NameString`, `ChannelNumber`) and `heapless` fixed-capacity containers (`Vec`, `String`) with capacity constants like `MAX_FIXTURE_COUNT` (8), `MAX_NAME_LEN` (16).
  Respect these limits.
- Serialization is split: JSON (`serde-json-core`) for on-SD config and presets, Postcard (`postcard`) for the effect manifest and fixture config passed into WASM.
  Use `bled_core::io::{encode,decode}_{json,postcard}`.
- Tests are inline `#[test]` modules in `lib/core`, `lib/effect`, and `web` (host-side).
  The firmware has no test harness, do not write unit tests for it.
- Documentation (and `AGENTS.md`) should be updated alongside relevant code changes.

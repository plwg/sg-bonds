# CLAUDE.md

Read `README.md` first.

- The maths lives in `crates/core` (Rust, no I/O). The page calls it through `crates/wasm`; don't
  re-implement calculations in TypeScript.
- `web/src/api.ts` is the page's one way to the core, holdings storage and MAS data.
- Colours come from `web/src/ui/tokens.css`; map variables onto the tokens, don't add hex colours.
- After a change: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, then
  `./build-wasm.sh` and `cd web && bun fmt && bun lint && bun check && bun run build` (Bun ≥ 1.5; settings in
  `web/bunfig.toml`, no Biome or `tsc`).

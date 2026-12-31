# SG Bonds

Track Singapore Government Securities (T-bills, Savings Bonds and SGS bonds) in your browser:
value, yield, cashflows and maturity ladder, whether to switch an SSB into the next issue (with
its rates projected from MAS's method before they're announced), and upcoming SSB windows and
auctions.

It's a static site. Your holdings are kept in your browser's storage and never leave it; use
Export and Import on the Holdings tab to back them up or move them.

## How it works

| Part | What |
|---|---|
| `crates/core` | All the maths in Rust, with no I/O: pricing, portfolio views, the SSB projection (backtested against every issue since 2015), the key-dates calendar |
| `crates/wasm` | The core compiled to WebAssembly for the page, JSON in and out |
| `crates/fetch` | Fetches MAS's bonds-and-bills statistics into `web/public/data/mas.json` |
| `web/` | The page (TypeScript on Bun): calls the WebAssembly core and keeps holdings in `localStorage` |
| `.github/workflows/pages.yml` | Every push and every three hours: test, fetch MAS data, build, deploy to GitHub Pages |

MAS's API can't be called from a browser on another site, so the data is fetched at build time.
A dropped connection or server error is retried for about 20 seconds; if MAS is still down the fetch fails, nothing is deployed and the last good site stays up.

## Develop

Needs Rust with the `wasm32-unknown-unknown` target, `wasm-bindgen-cli` 0.2.130 (the same
version as the `wasm-bindgen` crate) and Bun.

```sh
cargo run --release -p sgbonds-fetch -- web/public/data/mas.json   # MAS data
./build-wasm.sh                                                     # core → web/src/wasm
cd web && bun install && bun run serve                              # http://127.0.0.1:4173/
```

Checks:

```sh
cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test
cd web && bun fmt --check && bun lint && bun check   # settings in web/bunfig.toml
```

## Disclaimer

SG Bonds is an independent personal project. It is not affiliated with, endorsed by or connected
to the Monetary Authority of Singapore (MAS), the Singapore Government, CDP, or any bank or
broker.

It is for information only and is not financial, investment, tax or legal advice, nor a
recommendation to buy, sell, hold, redeem or switch any security. Figures are calculated from MAS's
public statistics and the holdings you enter, and may be wrong, out of date or incomplete. The
next SSB's rates are a projection until MAS announces them, and "expected" dates are estimates from
MAS's usual schedule. Always check rates, dates and application deadlines with MAS
(mas.gov.sg) and your bank before acting, and consider professional advice for your own
circumstances. Use it at your own risk: see the [licence](LICENSE).

Auction, Savings Bond and yield data: Monetary Authority of Singapore.

## Licence

[MIT](LICENSE).

# economy-sim

An agent-based economy simulator in Rust (zero dependencies).

## Model

- **Households** (300): supply labor, earn wages and dividends, spend a fixed
  share of cash each tick on goods.
- **Firms** (30): hire/fire workers, produce with a shared technology, set
  prices under a mark-up band over unit labor cost, pay all profit as
  dividends to 20 owner-households each.
- **Labor market**: firms post vacancies only when genuinely capacity-bound
  (stockouts or lean inventory). Wages rise when vacancies go unfilled and
  workers are available to poach; wages fall on losses, overstocking, or a
  squeezed margin.
- **Goods market**: households spread spending across firms inversely to
  price. Firms raise prices on lean inventories, cut on fat ones, clamped to
  `[1.05, 1.60] x unit labor cost`.
- **Cash flow is closed**: only unspent household money is conserved — no
  money is created or destroyed in trades.
- **Churn**: bankrupt firms die and half are replaced by entrants.

## Scenarios

```sh
cargo run --release            # baseline: 500 ticks
cargo run --release -- shock   # productivity crisis at t=100, recovery at t=200
cargo run --release -- debug   # instrumented first 30 ticks
cargo test --release           # 5 unit/integration tests
```

## Observed behavior

- Baseline converges to full employment with a stable price level and a
  labor share around 0.62.
- A 40% productivity drop produces **stagflation**: real GDP falls, prices
  jump ~55% as costs pass through the mark-up floor, employment holds, and
  the economy recovers when productivity returns.

## Metrics per tick

GDP (real), unemployment, price level, wage level, labor share
(wages / (wages + profits)), wealth Gini, firms alive.

## WASM interface

The crate builds a `cdylib` exposing a C-ABI control surface, usable from
JavaScript (browser or Node) or any wasm host:

```sh
cargo build --release --target wasm32-unknown-unknown
node wasm/demo.mjs        # end-to-end demo
```

Exports:

| Function | Purpose |
|---|---|
| `econ_new(households, firms, seed)` | create a simulation, returns a handle |
| `econ_step(handle, steps)` | advance `steps` ticks; returns JSON array of ticks |
| `econ_state(handle)` | JSON snapshot of the last tick (`null` before the first) |
| `econ_set_param(handle, name, len, value)` | set a runtime parameter |
| `econ_get_param(handle, name, len)` | read a runtime parameter |
| `econ_result_len()` | byte length of the last JSON result |
| `ECON_SCRATCH` | exported 256-byte scratch for passing parameter names |
| `econ_free(handle)` | release a simulation |

Settable parameters: `productivity`, `propensity_to_consume`,
`reservation_wage`, `wage_flex`, `price_flex`, `markup_floor`,
`markup_ceiling`, `dividend_rate`, `layoff_share`, `max_hire_share`,
`bankruptcy_cash`, `entrant_cash`.

A JS wrapper lives at `wasm/economy_sim.mjs`:

```js
import { EconomySim } from "./wasm/economy_sim.mjs";
const sim = await EconomySim.load("./target/wasm32-unknown-unknown/release/economy_sim.wasm");
const econ = sim.newEconomy(300, 30, 7);
econ.step(150);
econ.setParam("productivity", 1.0);   // productivity crisis
econ.step(50);                        // stagflation
econ.free();
```

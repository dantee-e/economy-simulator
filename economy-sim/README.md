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

## HTTP server (all Rust)

`econ-server` (axum + tokio) hosts the simulation library behind a REST API:

```sh
cargo build --release --features server
./target/release/econ-server 127.0.0.1:7878
```

| Endpoint | Purpose |
|---|---|
| `POST /sims` | create a simulation (`{"households":300,"firms":30,"seed":7}`) |
| `GET /sims/{id}` | last tick state |
| `POST /sims/{id}/step` | advance `{"steps":n}` ticks, returns them |
| `PUT /sims/{id}/params` | set `{"name":"productivity","value":1.0}` |
| `GET /sims/{id}/params/{name}` | read a parameter |
| `DELETE /sims/{id}` | drop a simulation |

Any HTTP client can drive it, e.g. from Python:

```py
import json, urllib.request
base = "http://127.0.0.1:7878"
sim_id = json.load(urllib.request.urlopen(urllib.request.Request(
    base + "/sims", data=json.dumps({"households": 300}).encode(),
    headers={"Content-Type": "application/json"})))["id"]
ticks = json.load(urllib.request.urlopen(urllib.request.Request(
    f"{base}/sims/{sim_id}/step", data=json.dumps({"steps": 150}).encode(),
    headers={"Content-Type": "application/json"})))
```

The server feature is optional so the wasm target builds without tokio:
`cargo build --release --target wasm32-unknown-unknown` builds the library
and CLI only.

## Running the frontend + API

One script builds the wasm module, the server, and starts both:

```sh
./run.sh
```

- API on `http://localhost:8008` (REST, see the table above)
- Web interface on `http://localhost:4500` — open it in a browser

The browser loads `economy_sim.wasm` and runs the simulation client-side
(step buttons, play/pause, live parameter sliders, GDP/unemployment chart);
the status line in the header shows whether the API is up. The frontend is a
thin HTML/JS shell; all simulation logic is the Rust wasm module.

Ports and directories are configurable:

```sh
econ-server <api_addr> <frontend_addr> <frontend_dir>
```

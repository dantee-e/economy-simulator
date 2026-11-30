# economy-simulator

An agent-based macroeconomic simulator: households and firms trade labor and
goods in decentralized markets, and economy-wide phenomena — employment,
inflation, wealth distribution, recessions and recoveries — **emerge** from
their local decisions. Nobody in the model optimizes the whole economy, and
there is no central planner; the aggregate behavior is not programmed in.

This document explains how the project works conceptually. For build
commands and usage, see [`economy-sim/README.md`](economy-sim/README.md).

---

## 1. The economic model in one paragraph

Every simulated day ("tick"), firms decide whether to hire or fire, produce
output with their workers, sell it to households, and adjust prices and
wages based on how those decisions turned out. Households spend most of
their cash on the cheapest goods and take the best-paying jobs on offer.
Money is conserved: it only moves between agents when something is actually
bought or paid. Repeating these local rules hundreds of times produces a
functioning economy whose macro aggregates look like the ones in economics
textbooks — even though no agent ever sees them.

## 2. The agents

### Households
- Supply labor: accept the best open vacancy that pays at least a fraction
  (`reservation_wage`) of their expected wage; expectations drift down while
  unemployed.
- Earn wage income, plus dividends if they own firm shares.
- Spend a fixed fraction (`propensity_to_consume`) of their cash each tick,
  spread across firms inversely to price — cheap firms get more customers.

### Firms
- **Produce**: each worker adds `productivity` units of output per tick.
- **Price** with a mark-up over unit labor cost (`wage / productivity`),
  clamped to a band `[markup_floor, markup_ceiling]`: cut when inventories
  pile up, raise when shelves empty (stockouts).
- **Hire** when profitable and capacity-bound; wages rise when vacancies go
  unfilled but workers exist to poach, and fall on losses, overstocking, or
  a squeezed margin.
- **Fire** workers when losing money or overstocked.
- Pay all profit out as dividends, split across their many owner households.
- **Die** below a cash floor and are partially replaced by new entrants
  (creative destruction).

## 3. The markets

**Labor market.** Firms post vacancies only when genuinely capacity-bound;
the unemployed line up for the best acceptable wage. Wage dynamics are
two-sided and *demand-anchored*: a firm can only bid wages up when scarcity
is costing it sales **and** unemployment is high enough that higher pay
would actually recruit someone. At ~zero unemployment, wage hikes just
poach — so they stop, and runaway wage–price spirals are avoided.

**Goods market.** Household spending flows to firms inversely to price.
Inventory is the market signal: empty shelves → raise price and try to
hire; unsold stock → cut price, then cut payroll. The mark-up band keeps
prices above unit cost (no suicide pricing) and caps margins (competitive
entry discipline).

**Money.** The cash-flow loop is closed. When goods are scarce, purchases
are capped by inventory and only the money that actually buys something
leaves the household — there is no leakage or money creation inside the
economy. Total purchasing power therefore equals income received, which is
what makes Say's-law-style equilibrium possible, and what makes demand
shocks *dangerous* when firms hoard cash (the model deliberately pays
dividends out to prevent it).

## 4. What emerges

The macro behavior is not scripted; it falls out of the rules above:

- **Equilibrium.** Left alone, the economy converges to full employment with
  a stable price level and a labor share around 0.62 — a self-organizing
  result of hiring until demand is met.
- **Stagflation.** Cut `productivity` by 40% and the result looks like the
  1970s: unit costs jump, prices pass them through the mark-up floor,
  real GDP falls, and employment holds. Restore productivity and prices
  deflate back while GDP recovers.
- **Wealth dynamics.** Ownership is randomly distributed and dividends flow
  to shares; small income differences compound over time and the wealth
  Gini drifts upward — an emergent Pareto-style concentration, not a
  designed outcome.

## 5. The software

One Rust library implements the model; three thin front ends drive the same
`Economy` code:

```
                    ┌────────────┐
                    │  economy.rs│  tick loop, markets, agents
                    │  agents.rs │  (Household, Firm)
                    │  config.rs │  (all parameters)
                    │  metrics.rs │  (gini)
                    │  rng.rs     │  (xorshift64*)
                    └──────┬─────┘
           ┌───────────────┼───────────────────┐
           ▼               ▼                   ▼
   CLI binary        wasm module           HTTP server (axum)
   (scenarios:       (C-ABI cdylib)       api :8008 ──┐
   baseline/shock/      │                 static UI   │
   debug)              ▼                 on :4500    │
                   browser page ◄── loads wasm ◄─────┘
                   (frontend/, thin JS glue)
```

- **CLI** (`economy-sim`): runs the built-in scenarios and prints summaries.
- **WASM** (`src/wasm.rs`): the same library compiled to `wasm32`; the
  browser interface loads this module, so the simulation running in the
  page *is* the Rust code. The exported C-ABI (`econ_new`, `econ_step`,
  `econ_state`, `econ_set_param`, `econ_get_param`, `econ_free`) works from
  any wasm host.
- **Server** (`econ-server`, optional `server` feature): hosts the same
  model behind a REST API on `:8008` and serves the static frontend on
  `:4500`. The feature is optional so the wasm target builds without
  tokio's networking stack.

A single `./run.sh` builds the wasm module and the server and starts both
ports; open `http://localhost:4500` to interact with the running economy
(step it, play it, move parameter sliders) while the API on `:8008` offers
the same control programmatically.

## 6. Parameters as the experiment surface

Everything interesting is a runtime parameter (`productivity`,
`propensity_to_consume`, `wage_flex`, `price_flex`, `markup_floor`,
`markup_ceiling`, `dividend_rate`, `layoff_share`, ...). The same shock can
be run three ways: drag a slider in the browser, `PUT` it to the API, or
set it in a CLI scenario — all three touch the identical library code, so
results are consistent across front ends.

## 7. Design choices worth knowing

- **Local rules, global outcomes.** Each agent sees only its own books
  (inventory, sales, cash) — macro aggregates are measurement, never input.
- **Two-sided wage adjustment.** The classic agent-based failure mode is a
  wage–price spiral at full employment; wages here can only rise when
  hiring more workers is actually possible.
- **Inventory, not equilibrium math.** Markets clear through quantities on
  shelves and queues of job-seekers, not by solving supply/demand
  equations — that's what lets booms, busts, and stockouts happen.
- **Money conservation.** The total cash of all agents is constant
  (outside firm entry/exit); aggregate demand can't silently vanish or
  appear, which makes inflation/deflation meaningful.
- **Zero simulation dependencies.** The core (including the RNG) is
  dependency-free Rust; the server and web tiers are optional features.

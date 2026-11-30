//! End-to-end demo: build the wasm module first:
//!   cargo build --release --target wasm32-unknown-unknown
//! then run:
//!   node wasm/demo.mjs

import { EconomySim } from "./economy_sim.mjs";

const sim = await EconomySim.load(
  "./target/wasm32-unknown-unknown/release/economy_sim.wasm",
);
const econ = sim.newEconomy(300, 30, 7);

// warm up to full employment
econ.step(150);
console.log("steady state:", econ.state());

// productivity crisis: costs jump 40%
econ.setParam("productivity", 1.0);
const crisis = econ.step(50).at(-1);
console.log("crisis:      ", crisis);

// recovery
econ.setParam("productivity", 1.6);
const recovery = econ.step(50).at(-1);
console.log("recovery:    ", recovery);

console.log("param check: productivity =", econ.getParam("productivity"));
econ.free();

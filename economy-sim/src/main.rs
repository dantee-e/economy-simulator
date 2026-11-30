//! Agent-based economy simulator.
//!
//! Agents:
//!   - Households: supply labor, earn wages and dividends, buy goods.
//!   - Firms: hire/fire workers, produce output, set mark-up prices,
//!     pay wages and dividends.
//!
//! Markets:
//!   - Labor market: firms post vacancies while profitable; firm wages rise
//!     when vacancies go unfilled (labor scarcity) and fall when the firm is
//!     losing money or shedding workers (labor slack).
//!   - Goods market: households spread spending across firms inversely to
//!     price; firms cut prices on fat inventories, raise them on lean ones,
//!     with a mark-up floor over unit labor cost.
//!   - Cash flow is near-closed: most profit is paid out as dividends, so
//!     household income tracks GDP and demand leakage is small.
//!
//! Scenarios:
//!   - baseline: 500 ticks, stable parameters.
//!   - shock:   300 ticks with a productivity crisis at t=100
//!              (stagflation) and recovery at t=200.
//!   - debug:   instrumented first 30 ticks.

mod agents;
mod config;
mod economy;
mod metrics;
mod report;
mod rng;

use config::Config;
use economy::Economy;
use report::{print_tick, summarize};

fn main() {
    let scenario = std::env::args().nth(1).unwrap_or_else(|| "baseline".into());

    match scenario.as_str() {
        "debug" => debug_scenario(),
        "shock" => shock_scenario(),
        _ => baseline_scenario(),
    }
}

fn baseline_scenario() {
    let cfg = Config::default();
    let mut sim = Economy::new(cfg);
    let history = sim.run();
    summarize(&history);
    println!("\nlast 5 ticks:");
    for t in history.iter().rev().take(5).rev() {
        print_tick(t);
    }
}

fn shock_scenario() {
    let mut cfg = Config::default();
    cfg.ticks = 300;
    let mut sim = Economy::new(cfg.clone());
    println!(" t     gdp      u      p      w    gini  firms");
    for t in 0..cfg.ticks {
        if t == 100 {
            sim.cfg.productivity = 1.0; // productivity crisis
        }
        if t == 200 {
            sim.cfg.productivity = 1.6; // recovery
        }
        let h = sim.step();
        if t % 25 == 0 || (95..=115).contains(&t) || (200..=215).contains(&t) {
            println!(
                "{:>4} {:>7.1} {:>6.3} {:>6.3} {:>6.3} {:>6.3} {:>4}",
                h.tick, h.gdp, h.unemployment, h.price_level, h.wage_level, h.gini,
                h.firms_alive
            );
        }
    }
}

fn debug_scenario() {
    let cfg = Config {
        ticks: 30,
        ..Default::default()
    };
    let mut sim = Economy::new(cfg);
    for t in 0..30 {
        let h = sim.step();
        let inv: f64 = sim.firms.iter().map(|f| f.inventory).sum::<f64>();
        let hc: f64 = sim.households.iter().map(|h| h.cash).sum::<f64>();
        let fc: f64 = sim.firms.iter().map(|f| f.cash).sum::<f64>();
        let prof: f64 = sim.firms.iter().map(|f| f.last_profit).sum::<f64>();
        let emp: usize = sim.firms.iter().map(|f| f.workers.len()).sum::<usize>();
        println!(
            "t={:>3} emp={:>3} u={:.2} inv={:7.1} hcash={:8.1} fcash={:7.1} profit={:7.2} p={:.3} w={:.3}",
            t, emp, h.unemployment, inv, hc, fc, prof, h.price_level, h.wage_level
        );
    }
}

#[cfg(test)]
mod tests;

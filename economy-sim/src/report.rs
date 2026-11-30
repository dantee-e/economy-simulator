//! Console reporting of simulation runs.

use crate::economy::Tick;

pub(crate) fn summarize(history: &[Tick]) {
    let n = history.len();
    println!("ticks: {n}");
    println!("{:<14}{:>16}{:>16}", "metric", "first 10%", "last 50%");
    let keys: [(&str, fn(&Tick) -> f64); 7] = [
        ("gdp", |t| t.gdp),
        ("unemployment", |t| t.unemployment),
        ("price_level", |t| t.price_level),
        ("wage_level", |t| t.wage_level),
        ("labor_share", |t| t.labor_share),
        ("gini", |t| t.gini),
        ("firms_alive", |t| t.firms_alive as f64),
    ];
    for (name, get) in keys {
        let first = history[..n / 10].iter().map(get).sum::<f64>() / (n / 10) as f64;
        let last = history[n / 2..].iter().map(get).sum::<f64>() / (n - n / 2) as f64;
        println!("{name:<14}{first:>16.3}{last:>16.3}");
    }
}

pub(crate) fn print_tick(t: &Tick) {
    println!(
        "  t={:>4}  gdp={:8.1}  u={:.3}  p={:.3}  w={:.3}  gini={:.3}  firms={}",
        t.tick, t.gdp, t.unemployment, t.price_level, t.wage_level, t.gini, t.firms_alive
    );
}

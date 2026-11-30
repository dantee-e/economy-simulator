//! Library tests.

use crate::config::Config;
use crate::economy::Economy;
use crate::metrics::gini;

#[test]
fn gini_is_zero_for_equal_values() {
    assert!(gini(&[1.0; 10]).abs() < 1e-12);
}

#[test]
fn gini_rises_with_inequality() {
    let equal = gini(&[1.0; 4]);
    let skewed = gini(&[0.0, 0.0, 0.0, 4.0]);
    assert!(skewed > equal);
    assert!((skewed - 0.75).abs() < 1e-9);
}

#[test]
fn baseline_reaches_low_unemployment() {
    let cfg = Config {
        ticks: 200,
        ..Default::default()
    };
    let mut sim = Economy::new(cfg);
    let history = sim.run();
    let last = history.last().unwrap();
    assert!(last.unemployment < 0.10, "unemployment: {}", last.unemployment);
}

#[test]
fn prices_wages_stay_bounded() {
    let cfg = Config::default();
    let mut sim = Economy::new(cfg);
    let history = sim.run();
    for t in &history {
        assert!(t.price_level > 0.0 && t.price_level < 5.0, "p={}", t.price_level);
        assert!(t.wage_level > 0.0 && t.wage_level < 5.0, "w={}", t.wage_level);
    }
}

#[test]
fn productivity_shock_is_stagflation_then_recovery() {
    let cfg = Config {
        ticks: 0,
        ..Default::default()
    };
    let mut sim = Economy::new(cfg);
    let mut crisis_gdp = 0.0f64;
    let mut crisis_price = 0.0f64;
    let (mut n_crisis, mut n_pre) = (0u32, 0u32);
    let (mut pre_gdp, mut end_gdp, mut end_price) = (0.0f64, 0.0f64, 0.0f64);
    for t in 0..300 {
        if t == 100 {
            sim.cfg.productivity = 1.0; // crisis: unit costs jump 60%
        }
        if t == 200 {
            sim.cfg.productivity = 1.6; // recovery
        }
        let h = sim.step();
        if (90..100).contains(&t) {
            pre_gdp += h.gdp;
            n_pre += 1;
        }
        if (140..200).contains(&t) {
            crisis_gdp += h.gdp;
            crisis_price = crisis_price.max(h.price_level);
            n_crisis += 1;
        }
        if t == 299 {
            end_gdp = h.gdp;
            end_price = h.price_level;
        }
    }
    let pre_gdp = pre_gdp / n_pre as f64;
    let crisis_gdp = crisis_gdp / n_crisis as f64;
    assert!(
        crisis_gdp < pre_gdp * 0.9,
        "crisis GDP {crisis_gdp} should fall below 90% of pre-crisis {pre_gdp}"
    );
    assert!(
        crisis_price > 1.2,
        "crisis should be inflationary: peak price {crisis_price}"
    );
    assert!(
        end_gdp >= pre_gdp * 0.95,
        "no recovery: end GDP {end_gdp} vs pre-crisis {pre_gdp}"
    );
    assert!(end_price < crisis_price, "prices should deflate after recovery");
}

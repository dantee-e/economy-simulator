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
//!   - shock:   300 ticks with a demand slump (panic saving) at t=100
//!              and recovery at t=200.

use std::env;

// ----------------------------------------------------------------- config

#[derive(Clone)]
struct Config {
    seed: u64,
    ticks: usize,
    n_households: usize,
    n_firms: usize,
    owners_per_firm: usize,

    // households
    propensity_to_consume: f64,
    reservation_wage: f64,

    // firms
    productivity: f64,
    markup_floor: f64,
    markup_ceiling: f64,
    max_hire_share: f64,
    layoff_share: f64,
    dividend_rate: f64,
    wage_flex: f64,
    price_flex: f64,
    bankruptcy_cash: f64,
    entrant_cash: f64,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            seed: 7,
            ticks: 500,
            n_households: 300,
            n_firms: 30,
            owners_per_firm: 20,
            propensity_to_consume: 0.90,
            reservation_wage: 0.85,
            productivity: 1.6,
            markup_floor: 1.05,
            markup_ceiling: 1.60,
            max_hire_share: 0.50,
            layoff_share: 0.10,
            dividend_rate: 1.00,
            wage_flex: 0.03,
            price_flex: 0.08,
            bankruptcy_cash: -10.0,
            entrant_cash: 15.0,
        }
    }
}

// ----------------------------------------------------------------- rng

/// xorshift64* — small, fast, seedable; enough quality for this simulation.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed.max(1))
    }
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as usize
        }
    }
    fn shuffle<T>(&mut self, v: &mut Vec<T>) {
        for i in (1..v.len()).rev() {
            let j = self.below(i + 1);
            v.swap(i, j);
        }
    }
}

// ----------------------------------------------------------------- agents

struct Household {
    cash: f64,
    wage_expectation: f64,
    wage: f64,
    employer: Option<usize>, // firm index
}

struct Firm {
    owners: Vec<usize>, // household indices sharing the dividends
    price: f64,
    wage: f64,
    workers: Vec<usize>, // household indices
    inventory: f64,
    cash: f64,
    sales: f64,
    sales_bench: f64,
    last_profit: f64,
    stockout: bool,        // sold entire inventory: demand > capacity
    vacancies_unfilled: usize,
    alive: bool,
}

// ----------------------------------------------------------------- economy

struct Economy {
    cfg: Config,
    rng: Rng,
    households: Vec<Household>,
    firms: Vec<Firm>,
    price_level: f64,
    wage_level: f64,
    unemployment_rate: f64,
    tick: usize,
    history: Vec<Tick>,
}

#[derive(Clone, Debug)]
struct Tick {
    tick: usize,
    gdp: f64,
    unemployment: f64,
    price_level: f64,
    wage_level: f64,
    labor_share: f64,
    gini: f64,
    firms_alive: usize,
}

/// Gini coefficient in [0, 1]; 0 = perfect equality.
fn gini(values: &[f64]) -> f64 {
    let mut v: Vec<f64> = values.iter().copied().filter(|x| *x >= 0.0).collect();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let total: f64 = v.iter().sum();
    if v.is_empty() || total <= 0.0 {
        return 0.0;
    }
    let n = v.len() as f64;
    let weighted: f64 = v.iter().enumerate().map(|(i, x)| (i + 1) as f64 * x).sum();
    (2.0 * weighted) / (n * total) - (n + 1.0) / n
}

impl Economy {
    fn new(cfg: Config) -> Self {
        let mut rng = Rng::new(cfg.seed);
        let households = (0..cfg.n_households)
            .map(|_| Household {
                cash: 10.0,
                wage_expectation: 1.0,
                wage: 0.0,
                employer: None,
            })
            .collect::<Vec<_>>();
        let firms = (0..cfg.n_firms)
            .map(|_| Firm {
                owners: (0..cfg.owners_per_firm)
                    .map(|_| rng.below(cfg.n_households))
                    .collect(),
                price: 1.3,
                wage: 1.0,
                workers: Vec::new(),
                inventory: 0.0,
                cash: 20.0,
                sales: 0.0,
                sales_bench: 1.0,
                last_profit: 0.0,
                stockout: false,
                vacancies_unfilled: 0,
                alive: true,
            })
            .collect();
        Economy {
            cfg,
            rng,
            households,
            firms,
            price_level: 1.3,
            wage_level: 1.0,
            unemployment_rate: 1.0,
            tick: 0,
            history: Vec::new(),
        }
    }

    // -------------------------------------------------- firm decisions

    /// Lay off workers when losing money or holding very fat inventories.
    fn firm_decisions(&mut self) {
        let layoff_share = self.cfg.layoff_share;
        let mut layoffs: Vec<(usize, Vec<usize>)> = Vec::new(); // (firm, workers cut)
        for fi in 0..self.firms.len() {
            let f = &self.firms[fi];
            if !f.alive || f.workers.is_empty() {
                continue;
            }
            let overstocked = f.inventory > 4.0 * f.sales_bench.max(1.0);
            if f.last_profit < 0.0 || overstocked {
                let n_cut = (layoff_share * f.workers.len() as f64).ceil() as usize;
                let n_cut = n_cut.min(f.workers.len());
                let cut: Vec<usize> = f.workers[f.workers.len() - n_cut..].to_vec();
                layoffs.push((fi, cut));
            }
        }
        for (fi, cut) in layoffs {
            let f = &mut self.firms[fi];
            for h in &cut {
                self.households[*h].employer = None;
                self.households[*h].wage = 0.0;
            }
            let keep = f.workers.len() - cut.len();
            f.workers.truncate(keep);
        }
    }

    // -------------------------------------------------- labor market

    fn labor_market(&mut self) {
        let employed = self.households.iter().filter(|h| h.employer.is_some()).count();
        self.unemployment_rate = 1.0 - employed as f64 / self.households.len() as f64;
        let employed_firms: Vec<usize> = (0..self.firms.len())
            .filter(|&i| self.firms[i].alive && !self.firms[i].workers.is_empty())
            .collect();
        if !employed_firms.is_empty() {
            let mean_wage = employed_firms.iter().map(|&i| self.firms[i].wage).sum::<f64>()
                / employed_firms.len() as f64;
            self.wage_level = mean_wage;
        }

        // firms decide vacancies: expand only when genuinely capacity-bound
        let mut vacancies: Vec<(usize, f64)> = Vec::new(); // (firm, wage)
        for fi in 0..self.firms.len() {
            let f = &self.firms[fi];
            if !f.alive {
                continue;
            }
            let margin = f.price - f.wage / self.cfg.productivity;
            let can_pay = f.cash > 2.0 * (f.workers.len() + 1) as f64 * f.wage;
            let capacity_bound = f.stockout || f.inventory < 0.5 * f.sales_bench.max(1.0);
            if margin > 0.0 && can_pay && capacity_bound {
                let n_hire = 1
                    + (self.cfg.max_hire_share * 0.4 * f.workers.len() as f64) as usize;
                for _ in 0..n_hire {
                    vacancies.push((fi, f.wage));
                }
            }
        }
        self.rng.shuffle(&mut vacancies);

        // unemployed workers grab the best acceptable vacancy
        let reservation = self.cfg.reservation_wage;
        for hi in 0..self.households.len() {
            if self.households[hi].employer.is_some() {
                continue;
            }
            let expectation = self.households[hi].wage_expectation;
            let mut best: Option<(usize, usize, f64) > = None; // (vacancy idx, firm, wage)
            for (vi, &(fi, w)) in vacancies.iter().enumerate() {
                if w >= expectation * reservation
                    && best.map_or(true, |(_, _, bw)| w > bw)
                {
                    best = Some((vi, fi, w));
                }
            }
            if let Some((vi, fi, w)) = best {
                vacancies.swap_remove(vi);
                self.households[hi].employer = Some(fi);
                self.households[hi].wage = w;
                self.firms[fi].workers.push(hi);
            }
        }

        // firm wage adjustment: symmetric and demand-anchored
        //   - raise only when short-staffed is costing sales (stockout + unfilled)
        //   - cut when losing money, overstocked, or price pinned at the cost
        //     floor (no margin left to fund higher wages)
        let flex = self.cfg.wage_flex;
        let mut wage_moves: Vec<(usize, f64)> = Vec::new();
        for vi in 0..self.firms.len() {
            let f = &self.firms[vi];
            if !f.alive {
                continue;
            }
            // pay more only when workers are actually available to poach;
            // at ~zero unemployment wage hikes only poach, never expand
            if f.stockout && f.vacancies_unfilled > 0 && self.unemployment_rate > 0.03 {
                wage_moves.push((vi, 1.0 + flex));
            } else if f.last_profit < 0.0
                || f.inventory > 2.0 * f.sales_bench.max(1.0)
                || f.price <= (f.wage / self.cfg.productivity) * self.cfg.markup_floor * 1.001
            {
                wage_moves.push((vi, 1.0 - flex));
            }
        }
        for (fi, m) in wage_moves {
            self.firms[fi].wage = (self.firms[fi].wage * m).max(0.01);
        }

        // reset scarcity signals, then count this tick's unfilled vacancies
        for f in self.firms.iter_mut() {
            f.vacancies_unfilled = 0;
        }
        for &(fi, _) in &vacancies {
            self.firms[fi].vacancies_unfilled += 1;
        }

        // wage expectations: unemployed drift down, employed track firm wage
        for h in self.households.iter_mut() {
            match h.employer {
                None => h.wage_expectation *= 0.98,
                Some(fi) => h.wage = self.firms[fi].wage,
            }
        }

    }

    // -------------------------------------------------- production

    fn produce(&mut self) {
        let productivity = self.cfg.productivity;
        for fi in 0..self.firms.len() {
            let f = &mut self.firms[fi];
            if !f.alive {
                continue;
            }
            f.inventory += f.workers.len() as f64 * productivity;
            let bill = f.workers.len() as f64 * f.wage;
            f.cash -= bill;
        }
        // pay wages after computing bills (immutable borrow of firms done)
        for fi in 0..self.firms.len() {
            if !self.firms[fi].alive {
                continue;
            }
            let wage = self.firms[fi].wage;
            let workers = self.firms[fi].workers.clone();
            for hi in workers {
                self.households[hi].cash += wage;
            }
        }
    }

    // -------------------------------------------------- goods market

    fn goods_market(&mut self) {
        let sellers: Vec<usize> = (0..self.firms.len())
            .filter(|&i| self.firms[i].alive && self.firms[i].inventory > 0.0)
            .collect();
        if sellers.is_empty() {
            return;
        }
        let inv_price: Vec<f64> = sellers
            .iter()
            .map(|&i| 1.0 / self.firms[i].price)
            .collect();
        let total: f64 = inv_price.iter().sum();
        let weights: Vec<f64> = inv_price.iter().map(|x| x / total).collect();

        let propensity = self.cfg.propensity_to_consume;
        for hi in 0..self.households.len() {
            let spend = propensity * self.households[hi].cash;
            if spend <= 0.0 {
                continue;
            }
            // buy from firms, capped by available inventory; only money that
            // actually buys goods leaves the household
            let mut spent = 0.0;
            for (slot, &fi) in sellers.iter().enumerate() {
                if self.firms[fi].inventory <= 0.0 {
                    continue;
                }
                let budget = spend * weights[slot];
                let q = (budget / self.firms[fi].price).min(self.firms[fi].inventory);
                if q <= 0.0 {
                    continue;
                }
                let f = &mut self.firms[fi];
                f.inventory -= q;
                f.sales += q * f.price;
                f.cash += q * f.price;
                spent += q * f.price;
            }
            self.households[hi].cash -= spent;
        }

        // record stockouts: firms that sold everything face excess demand
        for f in self.firms.iter_mut() {
            if f.alive {
                f.stockout = f.inventory <= 1e-9;
            }
        }

        // price adjustment around a moving sales benchmark
        let flex = self.cfg.price_flex;
        let floor_mult = self.cfg.markup_floor;
        let productivity = self.cfg.productivity;
        for f in self.firms.iter_mut() {
            if !f.alive {
                continue;
            }
            let bench = f.sales.max(1.0);
            if f.inventory < 0.5 * bench {
                f.price *= 1.0 + flex;
            } else if f.inventory > 2.0 * bench {
                f.price *= 1.0 - flex;
            }
            let unit_cost = f.wage / productivity;
            f.price = f
                .price
                .clamp(unit_cost * floor_mult, unit_cost * self.cfg.markup_ceiling);
        }

        let alive_prices: Vec<f64> =
            self.firms.iter().filter(|f| f.alive).map(|f| f.price).collect();
        if !alive_prices.is_empty() {
            self.price_level = alive_prices.iter().sum::<f64>() / alive_prices.len() as f64;
        }
    }

    // -------------------------------------------------- profits and churn

    fn profits_and_churn(&mut self) {
        let cfg = self.cfg.clone();
        let mut payments: Vec<(usize, f64)> = Vec::new(); // (owner, dividend)
        let mut deaths: Vec<usize> = Vec::new();
        for fi in 0..self.firms.len() {
            let f = &mut self.firms[fi];
            if !f.alive {
                continue;
            }
            let cost = f.workers.len() as f64 * f.wage;
            let profit = f.sales - cost;
            f.last_profit = profit;
            if profit > 0.0 {
                let div = profit * cfg.dividend_rate;
                f.cash -= div;
                let per_owner = div / f.owners.len().max(1) as f64;
                for &o in &f.owners {
                    payments.push((o, per_owner));
                }
            }
            if f.cash < cfg.bankruptcy_cash || (f.workers.is_empty() && f.cash < 0.0) {
                f.alive = false;
                deaths.push(fi);
            }
        }

        for (owner, div) in payments {
            self.households[owner].cash += div;
        }

        // release workers of dead firms
        for fi in deaths {
            let workers = std::mem::take(&mut self.firms[fi].workers);
            for hi in workers {
                self.households[hi].employer = None;
                self.households[hi].wage = 0.0;
            }
        }

        let n_alive_before = self.firms.iter().filter(|f| f.alive).count();
        let n_dead = self.firms.len() - n_alive_before;
        self.firms.retain(|f| f.alive);

        // creative destruction: replace half of dead firms with entrants
        for _ in 0..n_dead / 2 {
            let owners = (0..cfg.owners_per_firm)
                .map(|_| self.rng.below(self.households.len()))
                .collect();
            let price = self.price_level;
            let wage = self.wage_level;
            self.firms.push(Firm {
                owners,
                price,
                wage,
                workers: Vec::new(),
                inventory: 0.0,
                cash: cfg.entrant_cash,
                sales: 0.0,
                sales_bench: 1.0,
                last_profit: 0.0,
                stockout: false,
                vacancies_unfilled: 0,
                alive: true,
            });
        }
    }

    fn bookkeeping(&mut self) {
        for f in self.firms.iter_mut() {
            f.sales_bench = 0.7 * f.sales_bench + 0.3 * f.sales;
            f.sales = 0.0;
        }
    }

    // -------------------------------------------------- main loop

    fn step(&mut self) -> Tick {
        self.firm_decisions();
        self.labor_market();
        self.produce();
        self.goods_market();
        self.profits_and_churn();
        self.bookkeeping();

        let employment: usize = self.firms.iter().map(|f| f.workers.len()).sum();
        let gdp = employment as f64 * self.cfg.productivity;
        let wages: f64 = self
            .firms
            .iter()
            .map(|f| f.workers.len() as f64 * f.wage)
            .sum();
        let profits: f64 = self.firms.iter().map(|f| f.last_profit.max(0.0)).sum();
        let value_added = wages + profits;
        let wealth: Vec<f64> = self.households.iter().map(|h| h.cash).collect();
        self.tick += 1;
        Tick {
            tick: self.tick,
            gdp,
            unemployment: self.unemployment_rate,
            price_level: self.price_level,
            wage_level: self.wage_level,
            labor_share: if value_added > 0.0 {
                wages / value_added
            } else {
                0.0
            },
            gini: gini(&wealth),
            firms_alive: self.firms.len(),
        }
    }

    fn run(&mut self) -> Vec<Tick> {
        for _ in 0..self.cfg.ticks {
            let t = self.step();
            self.history.push(t);
        }
        self.history.clone()
    }
}

// ----------------------------------------------------------------- reporting

fn summarize(history: &[Tick]) {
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

fn print_tick(t: &Tick) {
    println!(
        "  t={:>4}  gdp={:8.1}  u={:.3}  p={:.3}  w={:.3}  gini={:.3}  firms={}",
        t.tick, t.gdp, t.unemployment, t.price_level, t.wage_level, t.gini, t.firms_alive
    );
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let scenario = args.get(1).map(String::as_str).unwrap_or("baseline");

    match scenario {
        "debug" => {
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
        "shock" => {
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
                        h.tick, h.gdp, h.unemployment, h.price_level, h.wage_level,
                        h.gini, h.firms_alive
                    );
                }
            }
        }
        _ => {
            let cfg = Config::default();
            let mut sim = Economy::new(cfg);
            let history = sim.run();
            summarize(&history);
            println!("\nlast 5 ticks:");
            for t in history.iter().rev().take(5).rev() {
                print_tick(t);
            }
        }
    }
}

// ----------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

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
}

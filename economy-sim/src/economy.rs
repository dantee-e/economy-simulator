//! The economy: agent populations, market clearing, and the tick loop.

use crate::agents::{Firm, Household};
use crate::config::Config;
use crate::metrics::gini;
use crate::rng::Rng;

pub struct Economy {
    pub cfg: Config,
    pub rng: Rng,
    pub households: Vec<Household>,
    pub firms: Vec<Firm>,
    pub price_level: f64,
    pub wage_level: f64,
    pub unemployment_rate: f64,
    pub tick: usize,
    pub last_tick: Option<Tick>,
    pub history: Vec<Tick>,
}

/// Snapshot of macro aggregates for one tick.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tick {
    pub tick: usize,
    pub gdp: f64,
    pub unemployment: f64,
    pub price_level: f64,
    pub wage_level: f64,
    pub labor_share: f64,
    pub gini: f64,
    pub firms_alive: usize,
}

impl Economy {
    pub fn new(cfg: Config) -> Self {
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
            last_tick: None,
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

        // price adjustment around a moving sales benchmark,
        // clamped between markup floor and ceiling over unit labor cost
        let flex = self.cfg.price_flex;
        let floor_mult = self.cfg.markup_floor;
        let ceiling_mult = self.cfg.markup_ceiling;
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
                .clamp(unit_cost * floor_mult, unit_cost * ceiling_mult);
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

    pub fn step(&mut self) -> Tick {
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
        let t = Tick {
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
        };
        self.last_tick = Some(t.clone());
        t
    }

    pub fn run(&mut self) -> Vec<Tick> {
        for _ in 0..self.cfg.ticks {
            let t = self.step();
            self.history.push(t);
        }
        self.history.clone()
    }
}

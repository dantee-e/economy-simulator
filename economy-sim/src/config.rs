//! Simulation parameters.

#[derive(Clone)]
pub struct Config {
    pub seed: u64,
    pub ticks: usize,
    pub n_households: usize,
    pub n_firms: usize,
    pub owners_per_firm: usize,

    // households
    pub propensity_to_consume: f64,
    pub reservation_wage: f64,

    // firms
    pub productivity: f64,
    pub markup_floor: f64,
    pub markup_ceiling: f64,
    pub max_hire_share: f64,
    pub layoff_share: f64,
    pub dividend_rate: f64,
    pub wage_flex: f64,
    pub price_flex: f64,
    pub bankruptcy_cash: f64,
    pub entrant_cash: f64,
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

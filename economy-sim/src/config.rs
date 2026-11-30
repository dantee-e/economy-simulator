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

impl Config {
    /// Numeric parameters settable at runtime, by name.
    pub const PARAMS: [&'static str; 12] = [
        "productivity",
        "propensity_to_consume",
        "reservation_wage",
        "wage_flex",
        "price_flex",
        "markup_floor",
        "markup_ceiling",
        "dividend_rate",
        "layoff_share",
        "max_hire_share",
        "bankruptcy_cash",
        "entrant_cash",
    ];

    /// Set a named parameter. Returns false for unknown names.
    pub fn set_param(&mut self, name: &str, value: f64) -> bool {
        match name {
            "productivity" => self.productivity = value,
            "propensity_to_consume" => self.propensity_to_consume = value,
            "reservation_wage" => self.reservation_wage = value,
            "wage_flex" => self.wage_flex = value,
            "price_flex" => self.price_flex = value,
            "markup_floor" => self.markup_floor = value,
            "markup_ceiling" => self.markup_ceiling = value,
            "dividend_rate" => self.dividend_rate = value,
            "layoff_share" => self.layoff_share = value,
            "max_hire_share" => self.max_hire_share = value,
            "bankruptcy_cash" => self.bankruptcy_cash = value,
            "entrant_cash" => self.entrant_cash = value,
            _ => return false,
        }
        true
    }

    /// Read a named parameter. Returns None for unknown names.
    pub fn get_param(&self, name: &str) -> Option<f64> {
        match name {
            "productivity" => Some(self.productivity),
            "propensity_to_consume" => Some(self.propensity_to_consume),
            "reservation_wage" => Some(self.reservation_wage),
            "wage_flex" => Some(self.wage_flex),
            "price_flex" => Some(self.price_flex),
            "markup_floor" => Some(self.markup_floor),
            "markup_ceiling" => Some(self.markup_ceiling),
            "dividend_rate" => Some(self.dividend_rate),
            "layoff_share" => Some(self.layoff_share),
            "max_hire_share" => Some(self.max_hire_share),
            "bankruptcy_cash" => Some(self.bankruptcy_cash),
            "entrant_cash" => Some(self.entrant_cash),
            _ => None,
        }
    }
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

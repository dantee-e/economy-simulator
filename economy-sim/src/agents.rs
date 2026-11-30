//! Households and firms: the economy's agents.

pub struct Household {
    pub cash: f64,
    pub wage_expectation: f64,
    pub wage: f64,
    pub employer: Option<usize>, // firm index
}

pub struct Firm {
    pub owners: Vec<usize>, // household indices sharing the dividends
    pub price: f64,
    pub wage: f64,
    pub workers: Vec<usize>, // household indices
    pub inventory: f64,
    pub cash: f64,
    pub sales: f64,
    pub sales_bench: f64,
    pub last_profit: f64,
    pub stockout: bool, // sold entire inventory: demand > capacity
    pub vacancies_unfilled: usize,
    pub alive: bool,
}

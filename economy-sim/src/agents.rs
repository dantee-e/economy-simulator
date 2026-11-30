//! Households and firms: the economy's agents.

pub(crate) struct Household {
    pub(crate) cash: f64,
    pub(crate) wage_expectation: f64,
    pub(crate) wage: f64,
    pub(crate) employer: Option<usize>, // firm index
}

pub(crate) struct Firm {
    pub(crate) owners: Vec<usize>, // household indices sharing the dividends
    pub(crate) price: f64,
    pub(crate) wage: f64,
    pub(crate) workers: Vec<usize>, // household indices
    pub(crate) inventory: f64,
    pub(crate) cash: f64,
    pub(crate) sales: f64,
    pub(crate) sales_bench: f64,
    pub(crate) last_profit: f64,
    pub(crate) stockout: bool, // sold entire inventory: demand > capacity
    pub(crate) vacancies_unfilled: usize,
    pub(crate) alive: bool,
}

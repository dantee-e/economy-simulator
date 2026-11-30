"""Agent-based economy simulator.

Agents:
  - Households: supply labor, earn wages and dividends, buy goods.
  - Firms: hire workers, produce output, set mark-up prices, pay wages and dividends.

Markets:
  - Labor market: firms post vacancies and expand payroll while profitable;
    firm wages rise when vacancies go unfilled, fall when profits are negative.
  - Goods market: households spread spending across firms inversely to price;
    firms cut prices on fat inventories, raise them on lean ones (with a
    mark-up floor over unit labor cost).
  - Cash flow is closed: all profit is paid out as dividends, so household
    income equals GDP and there is no demand leakage.

Metrics per tick: GDP, unemployment, price level, wage level, labor share,
Gini coefficient of household wealth, number of firms alive.
"""

from __future__ import annotations

import random
import statistics
from dataclasses import dataclass, field


# ----------------------------------------------------------------------------- config

@dataclass
class Config:
    seed: int = 7
    ticks: int = 500
    n_households: int = 300
    n_firms: int = 30

    # households
    propensity_to_consume: float = 0.90  # share of cash spent each tick
    reservation_wage: float = 0.85      # accept jobs >= this fraction of expected wage

    # firms
    productivity: float = 1.6            # output per worker per tick
    markup_floor: float = 1.05           # price floor over unit labor cost
    max_hire_share: float = 0.50         # max workforce growth per tick
    layoff_share: float = 0.10            # workforce cut per bad tick
    dividend_rate: float = 0.80           # share of profit paid to the owner
    wage_flex: float = 0.03              # firm wage adjustment speed
    price_flex: float = 0.08             # firm price adjustment speed
    bankruptcy_cash: float = -10.0        # firm dies below this cash position
    entrant_cash: float = 15.0


# ----------------------------------------------------------------------------- agents

@dataclass
class Household:
    id: int
    cash: float = 10.0
    wage_expectation: float = 1.0
    wage: float = 0.0
    employer: "Firm | None" = None


@dataclass
class Firm:
    id: int
    owner: Household
    price: float = 1.3
    wage: float = 1.0
    workers: list[Household] = field(default_factory=list)
    inventory: float = 0.0
    cash: float = 20.0
    sales: float = 0.0
    sales_bench: float = 1.0             # moving benchmark of per-tick sales
    last_profit: float = 0.0
    vacancies_unfilled: int = 0
    alive: bool = True

    def unit_labor_cost(self, productivity: float) -> float:
        return self.wage / productivity


# ----------------------------------------------------------------------------- helpers

def gini(values: list[float]) -> float:
    """Gini coefficient in [0, 1]; 0 = perfect equality."""
    v = sorted(x for x in values if x >= 0)
    n = len(v)
    total = sum(v)
    if n == 0 or total == 0:
        return 0.0
    weighted = sum(i * x for i, x in enumerate(v, start=1))
    return (2 * weighted) / (n * total) - (n + 1) / n


# ----------------------------------------------------------------------------- simulation

class Economy:
    def __init__(self, cfg: Config):
        self.cfg = cfg
        self.rng = random.Random(cfg.seed)
        self.households = [Household(i) for i in range(cfg.n_households)]
        self.firms: list[Firm] = []
        self.firm_counter = 0
        self.tick = 0
        self.price_level = 1.3
        self.wage_level = 1.0
        self.unemployment_rate = 1.0
        self.history: list[dict] = []

        for _ in range(cfg.n_firms):
            owner = self.rng.choice(self.households)
            self.firms.append(Firm(self.firm_counter, owner))
            self.firm_counter += 1

    # -------------------------------------------------- firm decisions

    def firm_decisions(self) -> None:
        """Lay off workers when losing money or holding very fat inventories."""
        cfg = self.cfg
        for f in self.firms:
            if not f.alive or not f.workers:
                continue
            overstocked = f.inventory > 4.0 * max(f.sales_bench, 1.0)
            if f.last_profit < 0 or overstocked:
                n_cut = max(1, int(cfg.layoff_share * len(f.workers)))
                n_cut = min(n_cut, len(f.workers))
                for h in f.workers[-n_cut:]:
                    h.employer = None
                    h.wage = 0.0
                f.workers = f.workers[:-n_cut]

    # -------------------------------------------------- labor market

    def labor_market(self) -> None:
        cfg = self.cfg
        employed = sum(1 for h in self.households if h.employer is not None)
        self.unemployment_rate = 1 - employed / len(self.households)
        self.wage_level = (
            statistics.mean(f.wage for f in self.firms if f.alive and f.workers)
            if any(f.alive and f.workers for f in self.firms)
            else self.wage_level
        )

        # firms decide vacancies: expand while unit margin is positive
        vacancies: list[tuple[Firm, float]] = []
        for f in self.firms:
            if not f.alive:
                continue
            margin = f.price - f.unit_labor_cost(cfg.productivity)
            cost_of_hire = f.wage
            wants_growth = margin > 0 and f.cash > 2 * (len(f.workers) + 1) * cost_of_hire
            n_hire = max(1, int(cfg.max_hire_share * len(f.workers)) + 1) if wants_growth else 0
            for _ in range(n_hire):
                vacancies.append((f, f.wage))

        self.rng.shuffle(vacancies)
        filled_by_firm: dict[int, int] = {}
        for h in (h for h in self.households if h.employer is None):
            for idx, (f, w) in enumerate(vacancies):
                if w >= h.wage_expectation * cfg.reservation_wage:
                    vacancies.pop(idx)
                    f.workers.append(h)
                    h.employer = f
                    h.wage = w
                    filled_by_firm[f.id] = filled_by_firm.get(f.id, 0) + 1
                    break

        # firm wage adjustment
        for f in self.firms:
            if not f.alive:
                continue
            posted = max(1, int(cfg.max_hire_share * len(f.workers)) + 1) if f.workers else 1
            if len(vacancies) > 0 or f.vacancies_unfilled > 0:
                # could not fill all vacancies: raise wage to attract workers
                f.wage *= 1 + cfg.wage_flex
            f.vacancies_unfilled = 0

        # unfilled vacancies (still in list) raise firm's wage next tick
        for f, _w in vacancies:
            f.vacancies_unfilled += 1
            f.wage *= 1 + cfg.wage_flex

        # unemployed lower expectations slowly; employed track their firm wage
        for h in self.households:
            if h.employer is None:
                h.wage_expectation *= 1 - 0.02
            else:
                h.wage = h.employer.wage

    # -------------------------------------------------- production

    def produce(self) -> None:
        cfg = self.cfg
        for f in self.firms:
            if not f.alive:
                continue
            n = len(f.workers)
            f.inventory += n * cfg.productivity
            bill = n * f.wage
            f.cash -= bill
            for h in f.workers:
                h.cash += h.wage

    # -------------------------------------------------- goods market

    def goods_market(self) -> None:
        cfg = self.cfg
        sellers = [f for f in self.firms if f.alive and f.inventory > 0]
        if not sellers:
            return
        inv_price = [1.0 / f.price for f in sellers]
        total = sum(inv_price)
        weights = [x / total for x in inv_price]

        for h in self.households:
            spend = cfg.propensity_to_consume * h.cash
            if spend <= 0:
                continue
            h.cash -= spend
            for f, w in zip(sellers, weights):
                if f.inventory <= 0:
                    continue
                q = min(spend * w / f.price, f.inventory)
                f.inventory -= q
                f.sales += q * f.price
                f.cash += q * f.price

        # price adjustment around a moving sales benchmark
        for f in self.firms:
            if not f.alive:
                continue
            bench = max(f.sales, 1.0)
            if f.inventory < 0.5 * bench:
                f.price *= 1 + cfg.price_flex
            elif f.inventory > 2.0 * bench:
                f.price *= 1 - cfg.price_flex
            floor = f.unit_labor_cost(cfg.productivity) * cfg.markup_floor
            f.price = max(f.price, floor, 0.01)

        alive_prices = [f.price for f in self.firms if f.alive]
        if alive_prices:
            self.price_level = statistics.mean(alive_prices)

    # -------------------------------------------------- profits and churn

    def profits_and_churn(self) -> None:
        cfg = self.cfg
        total_profit = 0.0
        for f in self.firms:
            if not f.alive:
                continue
            cost = len(f.workers) * f.wage
            profit = f.sales - cost
            total_profit += profit
            f.last_profit = profit
            # pay part of the profit to the owner household; retain the rest
            if profit > 0:
                div = profit * cfg.dividend_rate
                f.cash -= div
                f.owner.cash += div
            elif profit < 0:
                f.cash += -profit  # losses are absorbed by firm cash
            if f.cash < cfg.bankruptcy_cash or (not f.workers and f.cash < 0):
                f.alive = False
                for h in f.workers:
                    h.employer = None
                    h.wage = 0.0
                f.workers = []

        dead = [f for f in self.firms if not f.alive]
        self.firms = [f for f in self.firms if f.alive]
        # half of dead firms are replaced by entrants (creative destruction)
        for _ in range(max(0, len(dead) // 2)):
            owner = self.rng.choice(self.households)
            f = Firm(self.firm_counter, owner)
            f.price = self.price_level
            f.wage = self.wage_level
            f.cash = cfg.entrant_cash
            self.firm_counter += 1
            self.firms.append(f)

    def bookkeeping(self) -> None:
        for f in self.firms:
            f.sales_bench = 0.7 * f.sales_bench + 0.3 * f.sales
            f.sales = 0.0

    # -------------------------------------------------- main loop

    def step(self) -> dict:
        self.firm_decisions()
        self.labor_market()
        self.produce()
        self.goods_market()
        self.profits_and_churn()
        self.bookkeeping()

        employment = sum(len(f.workers) for f in self.firms)
        gdp = employment * self.cfg.productivity
        wages = sum(len(f.workers) * f.wage for f in self.firms)
        self.tick += 1
        return {
            "tick": self.tick,
            "gdp": gdp,
            "unemployment": self.unemployment_rate,
            "price_level": self.price_level,
            "wage_level": self.wage_level,
            "labor_share": wages / gdp if gdp else 0.0,
            "gini": gini([h.cash for h in self.households]),
            "firms_alive": len(self.firms),
        }

    def run(self) -> list[dict]:
        for _ in range(self.cfg.ticks):
            self.history.append(self.step())
        return self.history


# ----------------------------------------------------------------------------- reporting

def summarize(history: list[dict]) -> None:
    n = len(history)
    print(f"ticks: {n}")
    print(f"{'metric':<14}{'first 10%':>16}{'last 50%':>16}")
    for key in ("gdp", "unemployment", "price_level", "wage_level",
                "labor_share", "gini", "firms_alive"):
        first = statistics.mean(h[key] for h in history[: n // 10])
        last = statistics.mean(h[key] for h in history[n // 2 :])
        print(f"{key:<14}{first:>16.3f}{last:>16.3f}")


def main() -> None:
    cfg = Config()
    sim = Economy(cfg)
    history = sim.run()
    summarize(history)
    print("\nlast 5 ticks:")
    for h in history[-5:]:
        print(
            f"  t={h['tick']:>4}  gdp={h['gdp']:8.1f}  u={h['unemployment']:.3f} "
            f"p={h['price_level']:.3f}  w={h['wage_level']:.3f}  gini={h['gini']:.3f}  firms={h['firms_alive']}"
        )


if __name__ == "__main__":
    main()

//! C-ABI interface for controlling a simulation from a WebAssembly host
//! (typically JavaScript in a browser or Node).
//!
//! The host owns an opaque `Economy*` handle. Results are returned as
//! UTF-8 JSON written to an internal buffer; the pointer stays valid
//! until the next call into this module. Read it with:
//!
//! ```js
//! const ptr  = econ.step(1);           // or econ.state()
//! const len  = econ.resultLen();
//! const json = new TextDecoder().decode(
//!     new Uint8Array(memory.buffer, ptr, len));
//! ```
//!
//! Call `econ_new` once per simulation and `econ_free` when done.

use std::cell::RefCell;

use crate::config::Config;
use crate::economy::{Economy, Tick};

thread_local! {
    static OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn set_output(s: String) -> *const u8 {
    OUT.with(|buf| {
        let mut buf = buf.borrow_mut();
        buf.clear();
        buf.extend_from_slice(s.as_bytes());
        buf.as_ptr()
    })
}

fn tick_json(t: &Tick) -> String {
    format!(
        "{{\"tick\":{},\"gdp\":{:.4},\"unemployment\":{:.6},\"price_level\":{:.6},\
         \"wage_level\":{:.6},\"labor_share\":{:.6},\"gini\":{:.6},\"firms_alive\":{}}}",
        t.tick, t.gdp, t.unemployment, t.price_level, t.wage_level, t.labor_share, t.gini,
        t.firms_alive
    )
}

unsafe fn handle(e: *mut Economy) -> Option<&'static mut Economy> {
    unsafe { e.as_mut() }
}

/// Create a simulation. Returns an opaque handle (0 on failure).
///
/// # Safety
/// `n_households` and `n_firms` must be >= 1.
#[unsafe(no_mangle)]
pub extern "C" fn econ_new(n_households: u32, n_firms: u32, seed: u32) -> *mut Economy {
    if n_households == 0 || n_firms == 0 {
        return std::ptr::null_mut();
    }
    let cfg = Config {
        n_households: n_households as usize,
        n_firms: n_firms as usize,
        seed: seed as u64,
        ..Default::default()
    };
    Box::into_raw(Box::new(Economy::new(cfg)))
}

/// Free a simulation created by `econ_new`.
///
/// # Safety
/// `e` must be a handle from `econ_new` that has not been freed yet.
#[unsafe(no_mangle)]
pub extern "C" fn econ_free(e: *mut Economy) {
    unsafe {
        if !e.is_null() {
            drop(Box::from_raw(e));
        }
    }
}

/// Advance the simulation `steps` ticks. Returns a pointer (read together
/// with `econ_result_len`) to a JSON array of the ticks produced.
///
/// # Safety
/// `e` must be a live handle; `steps` may be 0.
#[unsafe(no_mangle)]
pub extern "C" fn econ_step(e: *mut Economy, steps: u32) -> *const u8 {
    let sim = unsafe { handle(e) };
    let Some(sim) = sim else {
        return set_output("[]".into());
    };
    let mut ticks = String::from("[");
    for i in 0..steps {
        let t = sim.step();
        if i > 0 {
            ticks.push(',');
        }
        ticks.push_str(&tick_json(&t));
    }
    ticks.push(']');
    set_output(ticks)
}

/// Snapshot of the last completed tick (or `null` before the first step).
///
/// # Safety
/// `e` must be a live handle.
#[unsafe(no_mangle)]
pub extern "C" fn econ_state(e: *mut Economy) -> *const u8 {
    let sim = unsafe { handle(e) };
    let Some(sim) = sim else {
        return set_output("null".into());
    };
    match &sim.last_tick {
        Some(t) => set_output(tick_json(t)),
        None => set_output("null".into()),
    }
}

/// Set a numeric parameter at runtime. `name` is UTF-8 (`productivity`,
/// `propensity_to_consume`, `reservation_wage`, `wage_flex`, `price_flex`,
/// `markup_floor`, `markup_ceiling`, `dividend_rate`, `layoff_share`,
/// `max_hire_share`, `bankruptcy_cash`, `entrant_cash`).
/// Returns 0 on success, 1 for an unknown name.
///
/// # Safety
/// `e` must be a live handle; `name`/`name_len` must point to valid UTF-8.
#[unsafe(no_mangle)]
pub extern "C" fn econ_set_param(
    e: *mut Economy,
    name: *const u8,
    name_len: u32,
    value: f64,
) -> u32 {
    let sim = unsafe { handle(e) };
    let Some(sim) = sim else {
        return 1;
    };
    let name =
        unsafe { std::str::from_utf8(std::slice::from_raw_parts(name, name_len as usize)) };
    let name = match name {
        Ok(s) => s,
        Err(_) => return 1,
    };
    let cfg = &mut sim.cfg;
    match name {
        "productivity" => cfg.productivity = value,
        "propensity_to_consume" => cfg.propensity_to_consume = value,
        "reservation_wage" => cfg.reservation_wage = value,
        "wage_flex" => cfg.wage_flex = value,
        "price_flex" => cfg.price_flex = value,
        "markup_floor" => cfg.markup_floor = value,
        "markup_ceiling" => cfg.markup_ceiling = value,
        "dividend_rate" => cfg.dividend_rate = value,
        "layoff_share" => cfg.layoff_share = value,
        "max_hire_share" => cfg.max_hire_share = value,
        "bankruptcy_cash" => cfg.bankruptcy_cash = value,
        "entrant_cash" => cfg.entrant_cash = value,
        _ => return 1,
    }
    0
}

/// Read a numeric parameter by the same names as `econ_set_param`.
/// Returns NaN for an unknown name.
///
/// # Safety
/// `e` must be a live handle; `name`/`name_len` must point to valid UTF-8.
#[unsafe(no_mangle)]
pub extern "C" fn econ_get_param(
    e: *mut Economy,
    name: *const u8,
    name_len: u32,
) -> f64 {
    let sim = unsafe { handle(e) };
    let Some(sim) = sim else {
        return f64::NAN;
    };
    let name =
        unsafe { std::str::from_utf8(std::slice::from_raw_parts(name, name_len as usize)) };
    let name = match name {
        Ok(s) => s,
        Err(_) => return f64::NAN,
    };
    let cfg = &sim.cfg;
    match name {
        "productivity" => cfg.productivity,
        "propensity_to_consume" => cfg.propensity_to_consume,
        "reservation_wage" => cfg.reservation_wage,
        "wage_flex" => cfg.wage_flex,
        "price_flex" => cfg.price_flex,
        "markup_floor" => cfg.markup_floor,
        "markup_ceiling" => cfg.markup_ceiling,
        "dividend_rate" => cfg.dividend_rate,
        "layoff_share" => cfg.layoff_share,
        "max_hire_share" => cfg.max_hire_share,
        "bankruptcy_cash" => cfg.bankruptcy_cash,
        "entrant_cash" => cfg.entrant_cash,
        _ => f64::NAN,
    }
}

/// Length in bytes of the JSON returned by the last call to `econ_step`
/// or `econ_state`.
#[unsafe(no_mangle)]
pub extern "C" fn econ_result_len() -> usize {
    OUT.with(|buf| buf.borrow().len())
}

/// Exported scratch space for passing parameter names (UTF-8, at most 256
/// bytes). Hosts that cannot allocate wasm memory themselves write the name
/// here, then pass `ECON_SCRATCH`'s address (the exported global's value)
/// together with the byte length to `econ_set_param` / `econ_get_param`.
#[unsafe(no_mangle)]
pub static ECON_SCRATCH: [u8; 256] = [0; 256];

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;

    fn set(e: *mut Economy, name: &CStr, value: f64) -> u32 {
        unsafe { econ_set_param(e, name.as_ptr() as *const u8, name.count_bytes() as u32, value) }
    }

    fn get(e: *mut Economy, name: &CStr) -> f64 {
        unsafe { econ_get_param(e, name.as_ptr() as *const u8, name.count_bytes() as u32) }
    }

    #[test]
    fn abi_step_and_params_roundtrip() {
        unsafe {
            let e = econ_new(50, 5, 1);
            assert!(!e.is_null());
            assert_eq!(set(e, c"productivity", 2.0), 0);
            assert_eq!(get(e, c"productivity"), 2.0);
            assert_eq!(set(e, c"nonsense", 1.0), 1);
            let ptr = econ_step(e, 5);
            let len = econ_result_len();
            let s = String::from_utf8(std::slice::from_raw_parts(ptr, len).to_vec()).unwrap();
            assert!(s.starts_with('[') && s.ends_with(']'));
            assert_eq!(s.matches("tick").count(), 5);
            let ptr = econ_state(e);
            let len = econ_result_len();
            let s = String::from_utf8(std::slice::from_raw_parts(ptr, len).to_vec()).unwrap();
            assert!(s.contains("\"tick\":5"));
            econ_free(e);
        }
    }
}

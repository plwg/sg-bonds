//! The core's functions for the page, exchanged as JSON strings.
//!
//! The page loads the MAS data once ([`load_mas`]), which also works out the SSB projection;
//! everything else takes the visitor's holdings as JSON and today's date in Singapore.

use std::cell::RefCell;

use jiff::civil::Date;
use serde::Serialize;
use serde::de::DeserializeOwned;
use sgbonds_core::mas_data::MasData;
use sgbonds_core::model::{Holding, HoldingInput, RedemptionInput};
use sgbonds_core::service;
use sgbonds_core::ssb_projection::Projection;
use uuid::Uuid;
use wasm_bindgen::prelude::*;

struct Loaded {
    mas: MasData,
    projection: Result<Projection, String>,
}

thread_local! {
    static MAS: RefCell<Option<Loaded>> = const { RefCell::new(None) };
}

type Out = Result<String, JsError>;

fn parse<T: DeserializeOwned>(what: &str, json: &str) -> Result<T, JsError> {
    serde_json::from_str(json).map_err(|e| JsError::new(&format!("bad {what}: {e}")))
}

fn date(s: &str) -> Result<Date, JsError> {
    s.parse()
        .map_err(|e| JsError::new(&format!("bad date {s}: {e}")))
}

fn id(s: &str) -> Result<Uuid, JsError> {
    s.parse().map_err(|_| JsError::new("bad id"))
}

fn json<T: Serialize>(v: &T) -> Out {
    serde_json::to_string(v).map_err(|e| JsError::new(&e.to_string()))
}

fn done<T: Serialize>(r: Result<T, String>) -> Out {
    json(&r.map_err(|e| JsError::new(&e))?)
}

fn with_mas<T>(f: impl FnOnce(&Loaded) -> Result<T, JsError>) -> Result<T, JsError> {
    MAS.with_borrow(|m| match m {
        Some(l) => f(l),
        None => Err(JsError::new("MAS data not loaded yet")),
    })
}

fn projection(l: &Loaded) -> Result<&Projection, JsError> {
    l.projection.as_ref().map_err(|e| JsError::new(e))
}

/// Load the MAS data (the site's `data/mas.json`) and work out the SSB projection.
#[wasm_bindgen]
pub fn load_mas(mas_json: &str) -> Result<(), JsError> {
    let mas: MasData = parse("MAS data", mas_json)?;
    let projection = service::ssb_projection(&mas);
    MAS.set(Some(Loaded { mas, projection }));
    Ok(())
}

#[wasm_bindgen]
pub fn list(holdings: &str, as_of: &str) -> Out {
    let h: Vec<Holding> = parse("holdings", holdings)?;
    json(&service::list(&h, date(as_of)?))
}

#[wasm_bindgen]
pub fn create(holdings: &str, input: &str, new_id: &str, today: &str) -> Out {
    let input: HoldingInput = parse("holding", input)?;
    done(service::create(
        parse("holdings", holdings)?,
        input,
        id(new_id)?,
        date(today)?,
    ))
}

#[wasm_bindgen]
pub fn replace(holdings: &str, holding_id: &str, input: &str, today: &str) -> Out {
    let input: HoldingInput = parse("holding", input)?;
    done(service::replace(
        parse("holdings", holdings)?,
        id(holding_id)?,
        input,
        date(today)?,
    ))
}

#[wasm_bindgen]
pub fn remove(holdings: &str, holding_id: &str) -> Out {
    done(service::remove(
        parse("holdings", holdings)?,
        id(holding_id)?,
    ))
}

#[wasm_bindgen]
pub fn add_redemption(
    holdings: &str,
    holding_id: &str,
    redemption: &str,
    new_id: &str,
    today: &str,
) -> Out {
    let r: RedemptionInput = parse("redemption", redemption)?;
    done(service::add_redemption(
        parse("holdings", holdings)?,
        id(holding_id)?,
        r,
        id(new_id)?,
        date(today)?,
    ))
}

#[wasm_bindgen]
pub fn remove_redemption(holdings: &str, holding_id: &str, rid: &str, today: &str) -> Out {
    done(service::remove_redemption(
        parse("holdings", holdings)?,
        id(holding_id)?,
        id(rid)?,
        date(today)?,
    ))
}

#[wasm_bindgen]
pub fn import_holdings(holdings: &str) -> Out {
    done(service::import(parse("file", holdings)?))
}

#[wasm_bindgen]
pub fn summary(holdings: &str, as_of: &str, months: u32) -> Out {
    let h: Vec<Holding> = parse("holdings", holdings)?;
    json(&service::summary(&h, date(as_of)?, months))
}

/// Cashflows from `from` to `to` (empty: no end).
#[wasm_bindgen]
pub fn cashflows(holdings: &str, from: &str, to: &str) -> Out {
    let h: Vec<Holding> = parse("holdings", holdings)?;
    let to = if to.is_empty() { Date::MAX } else { date(to)? };
    json(&service::cashflows(&h, date(from)?, to))
}

#[wasm_bindgen]
pub fn ssb_projection() -> Out {
    with_mas(|l| json(projection(l)?))
}

#[wasm_bindgen]
pub fn mas_lookup(code: &str) -> Out {
    with_mas(|l| done(service::mas_lookup(&l.mas, code)))
}

#[wasm_bindgen]
pub fn calendar(today: &str, days: i32) -> Out {
    let today = date(today)?;
    with_mas(|l| json(&service::calendar(&l.mas, today, days.into())))
}

#[wasm_bindgen]
pub fn ssb_compare(holdings: &str, today: &str) -> Out {
    let h: Vec<Holding> = parse("holdings", holdings)?;
    let today = date(today)?;
    with_mas(|l| json(&service::ssb_compare(&h, projection(l)?, today)))
}

#[wasm_bindgen]
pub fn ssb_portfolio_curve(holdings: &str) -> Out {
    let h: Vec<Holding> = parse("holdings", holdings)?;
    with_mas(|l| json(&service::ssb_portfolio_curve(&h, projection(l)?)))
}

#[wasm_bindgen]
pub fn npv(holdings: &str, today: &str) -> Out {
    let h: Vec<Holding> = parse("holdings", holdings)?;
    let today = date(today)?;
    with_mas(|l| done(service::npv(&h, &l.mas, today)))
}

#[wasm_bindgen]
pub fn calc_tbill(yield_pct: f64, days: i32, face: f64) -> Out {
    done(service::calc_tbill(yield_pct, days.into(), face))
}

/// `clean_price` or `yield_pct` may be NaN for "not given".
#[wasm_bindgen]
pub fn calc_sgs(
    coupon_rate: f64,
    maturity: &str,
    settle: &str,
    clean_price: f64,
    yield_pct: f64,
) -> Out {
    let given = |x: f64| x.is_finite().then_some(x);
    done(service::calc_sgs(
        coupon_rate,
        date(maturity)?,
        date(settle)?,
        given(clean_price),
        given(yield_pct),
    ))
}

#[wasm_bindgen]
pub fn calc_ssb(rates: Vec<f64>) -> Out {
    done(service::calc_ssb(&rates))
}

/// A sample portfolio from the latest MAS data, as holdings JSON.
#[wasm_bindgen]
pub fn sample_holdings(today: &str) -> Out {
    let today = date(today)?;
    with_mas(|l| json(&service::sample(&l.mas, today)))
}

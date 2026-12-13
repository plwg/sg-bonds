//! What the page asks for, as plain functions over the visitor's holdings and the MAS data.
//!
//! The page keeps the holdings (in the browser) and passes them in; functions that change
//! them return the new list for the page to save.

use jiff::civil::Date;
use serde::Serialize;
use uuid::Uuid;

use crate::calc;
use crate::calendar::{self, Calendar};
use crate::mas::{self, Lookup};
use crate::mas_data::MasData;
use crate::model::{Holding, HoldingInput, Kind, Redemption, RedemptionInput};
use crate::portfolio::{self, Cashflow, HoldingView, SsbCurvePoint, SsbSwitch, Summary};
use crate::ssb_projection::{self, Projection};

pub type Result<T> = std::result::Result<T, String>;

const NOT_FOUND: &str = "holding not found";

// ------------------------------------------------------------ holdings

pub fn list(holdings: &[Holding], as_of: Date) -> Vec<HoldingView> {
    let mut views: Vec<_> = holdings.iter().map(|h| portfolio::view(h, as_of)).collect();
    views.sort_by_key(|v| {
        (
            v.holding.input.maturity_date,
            v.holding.input.issue_code.clone(),
        )
    });
    views
}

fn normalize(mut input: HoldingInput) -> Result<HoldingInput> {
    input.issue_code = input.issue_code.trim().to_uppercase();
    input.note = input.note.trim().to_string();
    if input.purchase_date == Some(input.issue_date) {
        input.purchase_date = None;
    }
    input.validate()?;
    Ok(input)
}

/// The holdings after a change, and the view of the holding changed.
#[derive(Debug, Serialize)]
pub struct Changed {
    pub holdings: Vec<Holding>,
    pub view: HoldingView,
}

fn find(holdings: &mut [Holding], id: Uuid) -> Result<&mut Holding> {
    holdings
        .iter_mut()
        .find(|h| h.id == id)
        .ok_or_else(|| NOT_FOUND.to_string())
}

pub fn create(
    mut holdings: Vec<Holding>,
    input: HoldingInput,
    id: Uuid,
    today: Date,
) -> Result<Changed> {
    let h = Holding {
        id,
        input: normalize(input)?,
        redemptions: Vec::new(),
    };
    let view = portfolio::view(&h, today);
    holdings.push(h);
    Ok(Changed { holdings, view })
}

pub fn replace(
    mut holdings: Vec<Holding>,
    id: Uuid,
    input: HoldingInput,
    today: Date,
) -> Result<Changed> {
    let input = normalize(input)?;
    let h = find(&mut holdings, id)?;
    if h.input.kind() != input.kind() {
        return Err("cannot change the instrument type of a holding".into());
    }
    h.input = input;
    let view = portfolio::view(h, today);
    Ok(Changed { holdings, view })
}

pub fn remove(mut holdings: Vec<Holding>, id: Uuid) -> Result<Vec<Holding>> {
    let before = holdings.len();
    holdings.retain(|h| h.id != id);
    if holdings.len() == before {
        return Err(NOT_FOUND.into());
    }
    Ok(holdings)
}

pub fn add_redemption(
    mut holdings: Vec<Holding>,
    id: Uuid,
    r: RedemptionInput,
    rid: Uuid,
    today: Date,
) -> Result<Changed> {
    let h = find(&mut holdings, id)?;
    h.validate_redemption(&r)?;
    h.redemptions.push(Redemption {
        id: rid,
        date: r.date,
        amount: r.amount,
        price: r.price,
    });
    h.redemptions.sort_by_key(|r| r.date);
    let view = portfolio::view(h, today);
    Ok(Changed { holdings, view })
}

pub fn remove_redemption(
    mut holdings: Vec<Holding>,
    id: Uuid,
    rid: Uuid,
    today: Date,
) -> Result<Changed> {
    let h = find(&mut holdings, id)?;
    h.redemptions.retain(|r| r.id != rid);
    let view = portfolio::view(h, today);
    Ok(Changed { holdings, view })
}

/// A sample portfolio picked from the latest MAS data, for visitors to look around with.
pub fn sample(mas: &MasData, today: Date) -> Vec<Holding> {
    crate::sample::portfolio(mas, today)
}

/// Check an imported file's holdings before they replace the saved ones.
pub fn import(holdings: Vec<Holding>) -> Result<Vec<Holding>> {
    for h in &holdings {
        h.input
            .validate()
            .map_err(|e| format!("{}: {e}", h.input.issue_code))?;
    }
    Ok(holdings)
}

pub fn summary(holdings: &[Holding], as_of: Date, months: u32) -> Summary {
    portfolio::summarize(holdings, as_of, months.clamp(1, 240))
}

pub fn cashflows(holdings: &[Holding], from: Date, to: Date) -> Vec<Cashflow> {
    let mut flows: Vec<Cashflow> = holdings
        .iter()
        .flat_map(portfolio::cashflows)
        .filter(|c| c.date >= from && c.date <= to)
        .collect();
    flows.sort_by(|a, b| a.date.cmp(&b.date).then(a.issue_code.cmp(&b.issue_code)));
    flows
}

// ------------------------------------------------------------ MAS data

pub fn ssb_projection(mas: &MasData) -> Result<Projection> {
    ssb_projection::project(mas)
}

pub fn mas_lookup(mas: &MasData, code: &str) -> Result<Lookup> {
    mas::lookup(mas, code)?.ok_or_else(|| {
        format!(
            "No issue {} in the MAS data (it may be too new: the data is refreshed every few hours)",
            code.trim().to_uppercase()
        )
    })
}

pub fn calendar(mas: &MasData, today: Date, days: i64) -> Calendar {
    calendar::build(mas, today, days.clamp(1, 366))
}

/// One held SSB compared with a new issue over the same dates.
#[derive(Debug, Serialize)]
pub struct SsbCompareRow {
    pub holding_id: Uuid,
    pub issue_code: String,
    pub note: String,
    pub outstanding: f64,
    /// Against the projected issue (best estimate, and the likely range if any).
    pub projected: SsbSwitch,
    pub projected_low: Option<f64>,
    pub projected_high: Option<f64>,
    /// Against the issue open for applications now, if there is one.
    pub open: Option<SsbSwitch>,
}

pub fn ssb_compare(holdings: &[Holding], p: &Projection, today: Date) -> Vec<SsbCompareRow> {
    let Some(date) = p.projected.issue_date else {
        return Vec::new();
    };
    let open = p
        .latest_announced
        .as_ref()
        .filter(|i| i.last_day_to_apply.is_some_and(|d| d >= today))
        .and_then(|i| Some((i.issue_date?, i.coupons.clone())));
    let mut rows = Vec::new();
    for h in holdings {
        let Some(projected) = portfolio::ssb_switch(h, &p.projected.coupons, date) else {
            continue;
        };
        let at = |rates: &[f64]| portfolio::ssb_switch(h, rates, date).map(|s| s.switch);
        rows.push(SsbCompareRow {
            holding_id: h.id,
            issue_code: h.input.issue_code.clone(),
            note: h.input.note.clone(),
            outstanding: portfolio::view(h, today).outstanding,
            projected,
            projected_low: p.range.as_ref().and_then(|r| at(&r.coupons_low)),
            projected_high: p.range.as_ref().and_then(|r| at(&r.coupons_high)),
            open: open
                .as_ref()
                .and_then(|(d, c)| portfolio::ssb_switch(h, c, *d)),
        });
    }
    rows.sort_by(|a, b| {
        (b.projected.switch - b.projected.keep).total_cmp(&(a.projected.switch - a.projected.keep))
    });
    rows
}

/// The SSBs held, kept 1..=10 more years (or to maturity, if sooner) from the projected
/// issue's date.
#[derive(Debug, Serialize)]
pub struct SsbPortfolioCurve {
    pub from: Option<Date>,
    pub points: Vec<SsbCurvePoint>,
}

pub fn ssb_portfolio_curve(holdings: &[Holding], p: &Projection) -> SsbPortfolioCurve {
    let from = p.projected.issue_date;
    SsbPortfolioCurve {
        from,
        points: from.map_or_else(Vec::new, |d| portfolio::ssb_hold_curve(holdings, d)),
    }
}

#[derive(Debug, Serialize)]
pub struct NpvRow {
    pub holding_id: Uuid,
    pub issue_code: String,
    pub kind: Kind,
    /// Today's value (SSBs: what redeeming would pay).
    pub value: f64,
    pub npv: f64,
}

/// What the holdings' remaining payments are worth on the latest SGS curve.
#[derive(Debug, Serialize)]
pub struct NpvReport {
    pub curve_date: Date,
    /// 1, 2, 5 and 10-year SGS yields, % p.a.
    pub yields: [f64; 4],
    pub value: f64,
    pub npv: f64,
    pub holdings: Vec<NpvRow>,
}

pub fn npv(holdings: &[Holding], mas: &MasData, today: Date) -> Result<NpvReport> {
    let last = mas
        .daily
        .iter()
        .max_by_key(|d| d.date)
        .ok_or("no SGS yields in the MAS data")?;
    let yields = [last.y1, last.y2, last.y5, last.y10];
    let df = ssb_projection::curve_discount(yields);
    let rows: Vec<NpvRow> = holdings
        .iter()
        .filter_map(|h| {
            Some(NpvRow {
                npv: portfolio::npv(h, today, &df)?,
                holding_id: h.id,
                issue_code: h.input.issue_code.clone(),
                kind: h.input.kind(),
                value: portfolio::view(h, today).current_value,
            })
        })
        .collect();
    Ok(NpvReport {
        curve_date: last.date,
        yields,
        value: rows.iter().map(|r| r.value).sum(),
        npv: rows.iter().map(|r| r.npv).sum(),
        holdings: rows,
    })
}

// ------------------------------------------------------------ calculators

#[derive(Debug, Serialize)]
pub struct TbillOut {
    pub price: f64,
    pub cost: f64,
    pub interest: f64,
}

pub fn calc_tbill(yield_pct: f64, days: i64, face: f64) -> Result<TbillOut> {
    if days <= 0 || days > 3650 {
        return Err("days must be between 1 and 3650".into());
    }
    let price = calc::tbill_price(yield_pct, days);
    let cost = face * price / 100.0;
    Ok(TbillOut {
        price,
        cost,
        interest: face - cost,
    })
}

#[derive(Debug, Serialize)]
pub struct SgsOut {
    pub clean_price: f64,
    pub accrued: f64,
    pub dirty_price: f64,
    pub yield_pct: f64,
    pub next_coupon: Date,
    pub remaining_coupons: usize,
}

pub fn calc_sgs(
    coupon_rate: f64,
    maturity: Date,
    settle: Date,
    clean_price: Option<f64>,
    yield_pct: Option<f64>,
) -> Result<SgsOut> {
    if settle >= maturity {
        return Err("settlement must be before maturity".into());
    }
    let (clean, y) = match (clean_price, yield_pct) {
        (Some(p), _) => (
            p,
            calc::sgs_ytm(coupon_rate, maturity, settle, p).ok_or("could not solve for yield")?,
        ),
        (None, Some(y)) => (calc::sgs_clean_price(coupon_rate, maturity, settle, y), y),
        (None, None) => return Err("give either clean_price or yield_pct".into()),
    };
    let accrued = calc::sgs_accrued(coupon_rate, maturity, settle);
    Ok(SgsOut {
        clean_price: clean,
        accrued,
        dirty_price: clean + accrued,
        yield_pct: y,
        next_coupon: calc::sgs_coupon_period(maturity, settle).1,
        remaining_coupons: calc::sgs_coupon_dates_after(maturity, settle).len(),
    })
}

#[derive(Debug, Serialize)]
pub struct SsbOut {
    pub average_returns: Vec<f64>,
    /// Interest per $1,000 for each year.
    pub interest_per_1000: Vec<f64>,
}

pub fn calc_ssb(rates: &[f64]) -> Result<SsbOut> {
    if rates.is_empty() || rates.len() > 10 {
        return Err("give 1 to 10 yearly rates".into());
    }
    Ok(SsbOut {
        average_returns: calc::ssb_average_returns(rates),
        interest_per_1000: rates.iter().map(|r| r * 10.0).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Funding, Terms};

    fn d(s: &str) -> Date {
        s.parse().unwrap()
    }

    fn ssb() -> HoldingInput {
        HoldingInput {
            issue_code: " gx26120a ".into(),
            note: " test ".into(),
            face_value: 10_000.0,
            issue_date: d("2026-12-01"),
            maturity_date: d("2036-12-01"),
            purchase_date: Some(d("2026-12-01")),
            funding: Funding::Cash,
            terms: Terms::Ssb {
                rates: vec![1.6, 1.75, 1.85, 1.95, 2.0, 2.05, 2.1, 2.15, 2.2, 2.25],
            },
        }
    }

    #[test]
    fn holdings_round_trip() {
        let today = d("2026-12-13");
        let (a, r) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let c = create(Vec::new(), ssb(), a, today).unwrap();
        let h = &c.holdings[0];
        assert_eq!((h.id, h.input.issue_code.as_str()), (a, "GX26120A"));
        assert_eq!(
            (h.input.note.as_str(), h.input.purchase_date),
            ("test", None)
        );

        let redeem = |date: &str, amount| RedemptionInput {
            date: d(date),
            amount,
            price: None,
        };
        let c = add_redemption(c.holdings, a, redeem("2027-03-01", 2_500.0), r, today).unwrap();
        assert_eq!(c.holdings[0].redemptions.len(), 1);
        let err = add_redemption(c.holdings.clone(), a, redeem("2027-04-01", 600.0), r, today);
        assert!(err.unwrap_err().contains("multiple of $500"));

        let c = remove_redemption(c.holdings, a, r, today).unwrap();
        assert!(c.holdings[0].redemptions.is_empty());

        let mut tbill = ssb();
        tbill.terms = Terms::Tbill { cutoff_yield: 2.0 };
        let err = replace(c.holdings.clone(), a, tbill, today).unwrap_err();
        assert!(err.contains("instrument type"));

        assert!(remove(c.holdings.clone(), Uuid::from_u128(9)).is_err());
        assert!(remove(c.holdings, a).unwrap().is_empty());
    }

    #[test]
    fn rejects_an_invalid_import() {
        let mut bad = ssb();
        bad.face_value = 700.0;
        let h = Holding::new(bad);
        assert!(import(vec![h]).unwrap_err().contains("$500"));
    }
}

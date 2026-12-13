//! Cashflow projection, valuation and portfolio aggregation.

use std::collections::BTreeMap;

use jiff::civil::Date;
use serde::Serialize;
use uuid::Uuid;

use crate::calc;
use crate::model::{Funding, Holding, HoldingInput, Kind, Redemption, SSB_INDIVIDUAL_LIMIT, Terms};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FlowType {
    /// Coupon, or T-bill discount earned at maturity.
    Interest,
    /// Return of capital (maturity or early redemption).
    Principal,
}

#[derive(Debug, Clone, Serialize)]
pub struct Cashflow {
    pub date: Date,
    pub holding_id: Uuid,
    pub issue_code: String,
    pub kind: Kind,
    pub funding: Funding,
    pub flow_type: FlowType,
    pub amount: f64,
}

/// Cost of the purchase, including accrued interest paid on SGS bought mid-period.
pub fn cost(h: &Holding) -> f64 {
    let i = &h.input;
    match &i.terms {
        Terms::Tbill { cutoff_yield } => {
            let days = calc::days_between(i.settle_date(), i.maturity_date);
            i.face_value * calc::tbill_price(*cutoff_yield, days) / 100.0
        }
        Terms::Ssb { .. } => i.face_value,
        Terms::Sgs {
            coupon_rate, price, ..
        } => {
            let ai = calc::sgs_accrued(*coupon_rate, i.maturity_date, i.settle_date());
            i.face_value * (price + ai) / 100.0
        }
    }
}

/// Yield locked in at purchase (% p.a.).
pub fn purchase_yield(h: &Holding) -> f64 {
    let i = &h.input;
    match &i.terms {
        Terms::Tbill { cutoff_yield } => *cutoff_yield,
        Terms::Ssb { rates } => {
            let years = ((i.maturity_date.year() - i.issue_date.year()) as usize).clamp(1, 10);
            calc::ssb_average_returns(rates)
                .get(years - 1)
                .copied()
                .unwrap_or(f64::NAN)
        }
        Terms::Sgs {
            coupon_rate, price, ..
        } => calc::sgs_ytm(*coupon_rate, i.maturity_date, i.settle_date(), *price)
            .unwrap_or(f64::NAN),
    }
}

/// Every cashflow the holding pays after purchase, in date order.
pub fn cashflows(h: &Holding) -> Vec<Cashflow> {
    let i = &h.input;
    let flow = |date, flow_type, amount| Cashflow {
        date,
        holding_id: h.id,
        issue_code: i.issue_code.clone(),
        kind: i.kind(),
        funding: i.funding,
        flow_type,
        amount,
    };
    let mut out = Vec::new();
    match &i.terms {
        Terms::Tbill { .. } => {
            for r in &h.redemptions {
                let p = r.price.unwrap_or(100.0);
                out.push(flow(r.date, FlowType::Principal, r.amount * p / 100.0));
            }
            let held = (i.face_value - h.redeemed_by(i.maturity_date)) / i.face_value;
            let c = cost(h);
            out.push(flow(i.maturity_date, FlowType::Principal, c * held));
            out.push(flow(
                i.maturity_date,
                FlowType::Interest,
                (i.face_value - c) * held,
            ));
        }
        Terms::Sgs { coupon_rate, .. } => {
            for r in &h.redemptions {
                let p = r.price.unwrap_or(100.0);
                let ai = calc::sgs_accrued(*coupon_rate, i.maturity_date, r.date);
                out.push(flow(r.date, FlowType::Principal, r.amount * p / 100.0));
                out.push(flow(r.date, FlowType::Interest, r.amount * ai / 100.0));
            }
            // A coupon goes to whoever holds the bond on the coupon date.
            for d in calc::sgs_coupon_dates_after(i.maturity_date, i.settle_date()) {
                let held = i.face_value - h.sold_before(d);
                out.push(flow(
                    calc::next_business_day(d),
                    FlowType::Interest,
                    held * coupon_rate / 200.0,
                ));
            }
            out.push(flow(
                calc::next_business_day(i.maturity_date),
                FlowType::Principal,
                i.face_value - h.sold_before(i.maturity_date),
            ));
        }
        Terms::Ssb { rates } => {
            let mut k = 0u32;
            loop {
                let start = calc::ssb_payment_date(i.issue_date, k);
                if start >= i.maturity_date {
                    break;
                }
                let end = calc::ssb_payment_date(i.issue_date, k + 1).min(i.maturity_date);
                let rate = rates.get((k / 2) as usize).copied().unwrap_or(0.0);
                let period_days = calc::days_between(start, end) as f64;
                let outstanding_start = i.face_value - h.redeemed_by(start);
                let mut redeemed_in_period = 0.0;
                for r in h
                    .redemptions
                    .iter()
                    .filter(|r| r.date > start && r.date <= end)
                {
                    redeemed_in_period += r.amount;
                    let accrued = r.amount * rate / 200.0
                        * calc::days_between(start, r.date) as f64
                        / period_days;
                    out.push(flow(r.date, FlowType::Principal, r.amount));
                    out.push(flow(r.date, FlowType::Interest, accrued));
                }
                let remaining = outstanding_start - redeemed_in_period;
                if remaining > 0.0 {
                    out.push(flow(end, FlowType::Interest, remaining * rate / 200.0));
                }
                k += 1;
            }
            let remaining = i.face_value - h.redeemed_by(i.maturity_date);
            if remaining > 0.0 {
                out.push(flow(i.maturity_date, FlowType::Principal, remaining));
            }
        }
    }
    out.retain(|c| c.amount > 1e-9);
    out.sort_by_key(|c| c.date);
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Pending,
    Active,
    Matured,
    Redeemed,
}

#[derive(Debug, Clone, Serialize)]
pub struct NextPayment {
    pub date: Date,
    pub amount: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct HoldingView {
    #[serde(flatten)]
    pub holding: Holding,
    pub status: Status,
    /// Face value still held as of the valuation date.
    pub outstanding: f64,
    pub cost: f64,
    pub current_value: f64,
    pub accrued_interest: f64,
    /// Yield locked in at purchase.
    pub yield_pct: f64,
    /// Yield to maturity from today's value, counting only payments still to come.
    /// `None` once the holding has matured or been fully redeemed.
    pub yield_to_maturity: Option<f64>,
    /// Macaulay duration in years: the payments still to come, weighted by their present
    /// value at `yield_to_maturity`. SSBs count their scheduled coupons to maturity, though
    /// they can be redeemed at par in any month. `None` once matured or redeemed.
    pub duration: Option<f64>,
    /// Change in value if its yield rose / fell by 1 percentage point: the payments still to
    /// come revalued. An SSB can be redeemed at par plus accrued interest, so a rise costs it
    /// nothing. Zero once matured or redeemed.
    pub rate_up: f64,
    pub rate_down: f64,
    /// All interest (coupons / discount) earned over the life of the holding.
    pub total_interest: f64,
    pub interest_received: f64,
    /// Gain (or loss) on the price of any part sold so far, against what it cost.
    /// Accrued interest received on a sale is counted as interest, not here.
    pub realised_gain: f64,
    pub next_payment: Option<NextPayment>,
    pub days_to_maturity: i64,
}

/// Present value on `as_of` of a live holding's payments still to come, each discounted by
/// `df` (years away → discount factor). `None` once matured or redeemed.
pub fn npv(h: &Holding, as_of: Date, df: impl Fn(f64) -> f64) -> Option<f64> {
    let i = &h.input;
    if as_of >= i.maturity_date || i.face_value - h.redeemed_by(as_of) <= 1e-9 {
        return None;
    }
    Some(
        cashflows(h)
            .iter()
            .filter(|f| f.date > as_of)
            .map(|f| f.amount * df(calc::days_between(as_of, f.date) as f64 / 365.0))
            .sum(),
    )
}

/// Price gain on secondary-market sales settled by `as_of`.
pub fn realised_gain(h: &Holding, as_of: Date) -> f64 {
    let i = &h.input;
    // Cost per $100 face, excluding accrued interest paid at purchase.
    let basis = match &i.terms {
        Terms::Ssb { .. } => return 0.0,
        Terms::Sgs { price, .. } => *price,
        Terms::Tbill { .. } => cost(h) / i.face_value * 100.0,
    };
    h.redemptions
        .iter()
        .filter(|r| r.date <= as_of)
        .filter_map(|r| Some(r.amount * (r.price? - basis) / 100.0))
        .sum::<f64>()
        + 0.0
}

/// Value a holding as of a date.
pub fn view(h: &Holding, as_of: Date) -> HoldingView {
    let i = &h.input;
    let flows = cashflows(h);
    let c = cost(h);
    let total_interest: f64 = flows
        .iter()
        .filter(|f| f.flow_type == FlowType::Interest)
        .map(|f| f.amount)
        .sum();
    let interest_received: f64 = flows
        .iter()
        .filter(|f| f.flow_type == FlowType::Interest && f.date <= as_of)
        .map(|f| f.amount)
        .sum();
    let next = flows.iter().find(|f| f.date > as_of).map(|f| NextPayment {
        date: f.date,
        amount: flows
            .iter()
            .filter(|g| g.date == f.date)
            .map(|g| g.amount)
            .sum(),
    });
    let outstanding = i.face_value - h.redeemed_by(as_of);
    let status = if as_of < i.settle_date() {
        Status::Pending
    } else if as_of >= i.maturity_date {
        Status::Matured
    } else if outstanding <= 1e-9 {
        Status::Redeemed
    } else {
        Status::Active
    };

    let (current_value, accrued_interest, yield_to_maturity) = match status {
        Status::Matured | Status::Redeemed => (0.0, 0.0, None),
        Status::Pending => (c, 0.0, Some(purchase_yield(h))),
        Status::Active => match &i.terms {
            Terms::Tbill { cutoff_yield } => {
                let days = calc::days_between(as_of, i.maturity_date);
                let v = outstanding * calc::tbill_price(*cutoff_yield, days) / 100.0;
                // Carried at the purchase yield, so the remaining yield is that yield.
                (v, v - c * outstanding / i.face_value, Some(*cutoff_yield))
            }
            Terms::Ssb { rates } => {
                let mut k = 0;
                while calc::ssb_payment_date(i.issue_date, k + 1) <= as_of {
                    k += 1;
                }
                let start = calc::ssb_payment_date(i.issue_date, k);
                let end = calc::ssb_payment_date(i.issue_date, k + 1).min(i.maturity_date);
                let rate = rates.get((k / 2) as usize).copied().unwrap_or(0.0);
                let ai = outstanding * rate / 200.0 * calc::days_between(start, as_of) as f64
                    / calc::days_between(start, end) as f64;
                let value = outstanding + ai;
                // Remaining coupons step up, so this usually beats the purchase yield.
                let remaining: Vec<(f64, f64)> = flows
                    .iter()
                    .filter(|f| f.date > as_of)
                    .map(|f| (calc::days_between(as_of, f.date) as f64 / 365.0, f.amount))
                    .collect();
                (value, ai, calc::irr(value, &remaining))
            }
            Terms::Sgs {
                coupon_rate,
                market_price,
                ..
            } => {
                let ai = calc::sgs_accrued(*coupon_rate, i.maturity_date, as_of);
                // Without a market quote, carry at amortised cost (purchase yield).
                let clean = market_price.unwrap_or_else(|| {
                    calc::sgs_clean_price(*coupon_rate, i.maturity_date, as_of, purchase_yield(h))
                });
                (
                    outstanding * (clean + ai) / 100.0,
                    outstanding * ai / 100.0,
                    calc::sgs_ytm(*coupon_rate, i.maturity_date, as_of, clean),
                )
            }
        },
    };

    let remaining: Vec<(f64, f64)> = flows
        .iter()
        .filter(|f| f.date > as_of)
        .map(|f| (calc::days_between(as_of, f.date) as f64 / 365.0, f.amount))
        .collect();
    let duration = yield_to_maturity.and_then(|y| calc::macaulay(&remaining, y));
    let (rate_up, rate_down) = yield_to_maturity.map_or((0.0, 0.0), |y| {
        let base = calc::pv(&remaining, y);
        let up = calc::pv(&remaining, y + 1.0) - base;
        let down = calc::pv(&remaining, y - 1.0) - base;
        match i.terms {
            Terms::Ssb { .. } => (up.max(0.0), down),
            _ => (up, down),
        }
    });

    HoldingView {
        holding: h.clone(),
        status,
        outstanding: if matches!(status, Status::Matured) {
            0.0
        } else {
            outstanding
        },
        // Cost of the position still held (pro-rated after partial SSB redemptions).
        cost: if matches!(status, Status::Matured | Status::Redeemed) {
            c
        } else {
            c * outstanding / i.face_value
        },
        current_value,
        accrued_interest,
        yield_pct: purchase_yield(h),
        realised_gain: realised_gain(h, as_of),
        yield_to_maturity,
        duration,
        rate_up,
        rate_down,
        total_interest,
        interest_received,
        next_payment: next,
        days_to_maturity: calc::days_between(as_of, i.maturity_date).max(0),
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Bucket {
    pub key: String,
    pub count: usize,
    pub face: f64,
    pub cost: f64,
    pub value: f64,
    pub weighted_yield: f64,
    /// Value-weighted yield to maturity on remaining payments.
    pub weighted_ytm: f64,
    /// Value-weighted Macaulay duration, years.
    pub duration: f64,
    /// Change in value if yields rose / fell 1 point (see [`HoldingView::rate_up`]).
    pub rate_up: f64,
    pub rate_down: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct LadderRung {
    pub label: String,
    pub tbill: f64,
    pub ssb: f64,
    pub sgs: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonthFlow {
    /// `YYYY-MM`
    pub month: String,
    pub tbill: f64,
    pub ssb: f64,
    pub sgs: f64,
    pub interest: f64,
    pub principal: f64,
    /// Interest only, split by instrument.
    pub tbill_interest: f64,
    pub ssb_interest: f64,
    pub sgs_interest: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub as_of: Date,
    pub holdings: usize,
    pub active: usize,
    pub total_face: f64,
    pub total_cost: f64,
    pub total_value: f64,
    pub accrued_interest: f64,
    pub weighted_yield: f64,
    pub weighted_ytm: f64,
    /// Value-weighted Macaulay duration of everything held, years.
    pub duration: f64,
    /// Change in total value if every yield rose / fell by 1 percentage point (SSBs floored
    /// at their redemption value).
    pub rate_up: f64,
    pub rate_down: f64,
    pub income_next_12m: f64,
    pub interest_received: f64,
    pub by_kind: Vec<Bucket>,
    pub by_funding: Vec<Bucket>,
    pub maturity_ladder: Vec<LadderRung>,
    pub monthly_cashflows: Vec<MonthFlow>,
    pub ssb_held: f64,
    pub ssb_limit: f64,
}

fn bucket<'a>(key: &str, views: impl Iterator<Item = &'a HoldingView>) -> Bucket {
    let mut b = Bucket {
        key: key.to_string(),
        ..Default::default()
    };
    let (mut wy, mut wytm, mut ytm_value) = (0.0, 0.0, 0.0);
    let (mut wdur, mut dur_value) = (0.0, 0.0);
    for v in views {
        if let Some(d) = v.duration.filter(|d| d.is_finite()) {
            wdur += d * v.current_value;
            dur_value += v.current_value;
        }
        if let Some(y) = v.yield_to_maturity.filter(|y| y.is_finite()) {
            wytm += y * v.current_value;
            ytm_value += v.current_value;
        }
        b.count += 1;
        b.face += v.outstanding;
        b.cost += v.cost;
        b.value += v.current_value;
        b.rate_up += v.rate_up;
        b.rate_down += v.rate_down;
        if v.yield_pct.is_finite() {
            wy += v.yield_pct * v.cost;
        }
    }
    b.weighted_yield = if b.cost > 0.0 { wy / b.cost } else { 0.0 };
    b.duration = if dur_value > 0.0 {
        wdur / dur_value
    } else {
        0.0
    };
    b.weighted_ytm = if ytm_value > 0.0 {
        wytm / ytm_value
    } else {
        0.0
    };
    b
}

const LADDER: [(&str, i64); 7] = [
    ("< 3m", 91),
    ("3–6m", 183),
    ("6–12m", 366),
    ("1–2y", 731),
    ("2–5y", 1827),
    ("5–10y", 3653),
    ("10y+", i64::MAX),
];

/// Keep-or-switch comparison for an SSB, with both sides measured over the same window:
/// from `switch_date` (the new issue's date) to this bond's maturity.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct SsbSwitch {
    /// Years from the switch date to this bond's maturity.
    pub years: f64,
    /// Yield on this bond's payments after the switch date, against its redemption value
    /// (outstanding + accrued) on that date.
    pub keep: f64,
    /// Yield from buying the new issue at par on the switch date and redeeming it on this
    /// bond's maturity date (with accrued interest).
    pub switch: f64,
}

pub fn ssb_switch(h: &Holding, new_rates: &[f64], switch_date: Date) -> Option<SsbSwitch> {
    let v = view(h, switch_date);
    if v.status != Status::Active || !matches!(h.input.terms, Terms::Ssb { .. }) {
        return None;
    }
    let keep = v.yield_to_maturity?;
    let maturity = h.input.maturity_date;
    let mut new = Holding::new(HoldingInput {
        issue_code: "NEW".into(),
        note: String::new(),
        face_value: 100.0,
        issue_date: switch_date,
        maturity_date: calc::add_months(switch_date, 120),
        purchase_date: None,
        funding: Funding::Cash,
        terms: Terms::Ssb {
            rates: new_rates.to_vec(),
        },
    });
    if maturity < new.input.maturity_date {
        new.redemptions.push(Redemption {
            id: Uuid::nil(),
            date: maturity,
            amount: 100.0,
            price: None,
        });
    }
    let flows: Vec<(f64, f64)> = cashflows(&new)
        .iter()
        .map(|f| {
            (
                calc::days_between(switch_date, f.date) as f64 / 365.0,
                f.amount,
            )
        })
        .collect();
    Some(SsbSwitch {
        years: calc::days_between(switch_date, maturity) as f64 / 365.0,
        keep,
        switch: calc::irr(100.0, &flows)?,
    })
}

/// What a held SSB earns (% p.a.) if kept for `years` more years from `from` and then
/// redeemed, against what redeeming it on `from` would pay (outstanding + accrued): the
/// same measure as [`SsbSwitch::keep`], over a shorter window. `None` if the bond isn't
/// active on `from` or has fewer than `years` years left (counted in issue months, since
/// SSB dates fall on the first business day of a month).
pub fn ssb_keep_for(h: &Holding, from: Date, years: u32) -> Option<f64> {
    if !matches!(h.input.terms, Terms::Ssb { .. }) {
        return None;
    }
    let months = |d: Date| i32::from(d.year()) * 12 + i32::from(d.month());
    let maturity = h.input.maturity_date;
    if months(maturity) - months(from) < 12 * years as i32 {
        return None;
    }
    let end = calc::ssb_payment_date(from, 2 * years);
    let mut kept = h.clone();
    if end < maturity {
        let left = h.input.face_value - h.redeemed_by(end);
        if left > 1e-9 {
            kept.redemptions.push(Redemption {
                id: Uuid::nil(),
                date: end,
                amount: left,
                price: None,
            });
        }
    }
    let v = view(&kept, from);
    if v.status != Status::Active {
        return None;
    }
    v.yield_to_maturity
}

/// One point of the combined SSB curve: what all the SSBs held on the start date earn if
/// kept `years` more years, weighted by the face value still held. A bond that matures
/// sooner counts at its yield to maturity, so every point covers the whole holding.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct SsbCurvePoint {
    pub years: u32,
    #[serde(rename = "yield")]
    pub yield_pct: f64,
    /// Face value counted at this horizon: all the SSBs held on the start date.
    pub face: f64,
    /// The part of `face` in bonds that mature within `years`, counted to maturity.
    pub to_maturity: f64,
}

/// [`ssb_keep_for`] for 1..=10 years, face-weighted across the SSBs in `holdings`; a bond
/// with fewer than `years` left counts kept to maturity. The points stop at the first
/// horizon where every bond is held to maturity: its yield is the holding's yield to
/// maturity from `from`, and longer horizons would repeat it.
pub fn ssb_hold_curve(holdings: &[Holding], from: Date) -> Vec<SsbCurvePoint> {
    let mut out = Vec::new();
    for years in 1..=10 {
        let (mut face, mut weighted, mut to_maturity) = (0.0, 0.0, 0.0);
        for h in holdings {
            if !matches!(h.input.terms, Terms::Ssb { .. }) {
                continue;
            }
            let v = view(h, from);
            if v.status != Status::Active || v.outstanding <= 1e-9 {
                continue;
            }
            let (y, matures) = match ssb_keep_for(h, from, years) {
                Some(y) => (Some(y), false),
                None => (v.yield_to_maturity, true),
            };
            let Some(y) = y.filter(|y| y.is_finite()) else {
                continue;
            };
            face += v.outstanding;
            weighted += y * v.outstanding;
            if matures {
                to_maturity += v.outstanding;
            }
        }
        if face <= 0.0 {
            break;
        }
        out.push(SsbCurvePoint {
            years,
            yield_pct: weighted / face,
            face,
            to_maturity,
        });
        if to_maturity >= face - 1e-9 {
            break;
        }
    }
    out
}

pub fn summarize(holdings: &[Holding], as_of: Date, months_ahead: u32) -> Summary {
    let views: Vec<HoldingView> = holdings.iter().map(|h| view(h, as_of)).collect();
    let live: Vec<&HoldingView> = views
        .iter()
        .filter(|v| matches!(v.status, Status::Active | Status::Pending))
        .collect();
    let all = bucket("all", live.iter().copied());

    let by_kind = Kind::ALL
        .iter()
        .map(|k| {
            bucket(
                k.as_str(),
                live.iter()
                    .copied()
                    .filter(|v| v.holding.input.kind() == *k),
            )
        })
        .collect();
    let by_funding = Funding::ALL
        .iter()
        .map(|f| {
            bucket(
                f.as_str(),
                live.iter()
                    .copied()
                    .filter(|v| v.holding.input.funding == *f),
            )
        })
        .collect();

    let mut maturity_ladder: Vec<LadderRung> = LADDER
        .iter()
        .map(|(label, _)| LadderRung {
            label: label.to_string(),
            tbill: 0.0,
            ssb: 0.0,
            sgs: 0.0,
        })
        .collect();
    for v in &live {
        let idx = LADDER
            .iter()
            .position(|(_, max)| v.days_to_maturity < *max)
            .unwrap_or(LADDER.len() - 1);
        let rung = &mut maturity_ladder[idx];
        match v.holding.input.kind() {
            Kind::Tbill => rung.tbill += v.outstanding,
            Kind::Ssb => rung.ssb += v.outstanding,
            Kind::Sgs => rung.sgs += v.outstanding,
        }
    }

    let horizon = calc::add_months(as_of, months_ahead as i32);
    let year_out = calc::add_months(as_of, 12);
    let mut months: BTreeMap<String, MonthFlow> = BTreeMap::new();
    for m in 0..months_ahead {
        let d = calc::add_months(as_of, m as i32);
        let key = format!("{:04}-{:02}", d.year(), d.month());
        months.insert(
            key.clone(),
            MonthFlow {
                month: key,
                tbill: 0.0,
                ssb: 0.0,
                sgs: 0.0,
                interest: 0.0,
                principal: 0.0,
                tbill_interest: 0.0,
                ssb_interest: 0.0,
                sgs_interest: 0.0,
            },
        );
    }
    let mut income_next_12m = 0.0;
    for f in holdings.iter().flat_map(cashflows) {
        if f.date <= as_of {
            continue;
        }
        if f.flow_type == FlowType::Interest && f.date <= year_out {
            income_next_12m += f.amount;
        }
        if f.date > horizon {
            continue;
        }
        let key = format!("{:04}-{:02}", f.date.year(), f.date.month());
        if let Some(m) = months.get_mut(&key) {
            match f.kind {
                Kind::Tbill => m.tbill += f.amount,
                Kind::Ssb => m.ssb += f.amount,
                Kind::Sgs => m.sgs += f.amount,
            }
            match f.flow_type {
                FlowType::Interest => {
                    m.interest += f.amount;
                    match f.kind {
                        Kind::Tbill => m.tbill_interest += f.amount,
                        Kind::Ssb => m.ssb_interest += f.amount,
                        Kind::Sgs => m.sgs_interest += f.amount,
                    }
                }
                FlowType::Principal => m.principal += f.amount,
            }
        }
    }

    let ssb_held = live
        .iter()
        .filter(|v| v.holding.input.kind() == Kind::Ssb)
        .map(|v| v.outstanding)
        .sum();

    Summary {
        as_of,
        holdings: views.len(),
        active: live.len(),
        total_face: all.face,
        total_cost: all.cost,
        total_value: all.value,
        accrued_interest: live.iter().map(|v| v.accrued_interest).sum(),
        weighted_yield: all.weighted_yield,
        weighted_ytm: all.weighted_ytm,
        duration: all.duration,
        rate_up: live.iter().map(|v| v.rate_up).sum(),
        rate_down: live.iter().map(|v| v.rate_down).sum(),
        income_next_12m,
        interest_received: views.iter().map(|v| v.interest_received).sum(),
        by_kind,
        by_funding,
        maturity_ladder,
        monthly_cashflows: months.into_values().collect(),
        ssb_held,
        ssb_limit: SSB_INDIVIDUAL_LIMIT,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{HoldingInput, Redemption, RedemptionInput};

    fn d(s: &str) -> Date {
        s.parse().unwrap()
    }

    fn input(terms: Terms, face: f64, issue: &str, mat: &str) -> HoldingInput {
        HoldingInput {
            issue_code: "TEST".into(),
            note: String::new(),
            face_value: face,
            issue_date: d(issue),
            maturity_date: d(mat),
            purchase_date: None,
            funding: Funding::Cash,
            terms,
        }
    }

    #[test]
    fn tbill_flows_and_accretion() {
        let h = Holding::new(input(
            Terms::Tbill { cutoff_yield: 3.0 },
            10_000.0,
            "2026-07-02",
            "2026-12-31",
        ));
        let flows = cashflows(&h);
        assert_eq!(flows.len(), 2);
        let total: f64 = flows.iter().map(|f| f.amount).sum();
        assert!((total - 10_000.0).abs() < 1e-9);
        let v = view(&h, d("2026-10-01"));
        assert_eq!(v.status, Status::Active);
        assert!(v.current_value > v.cost && v.current_value < 10_000.0);
        assert_eq!(view(&h, d("2027-01-05")).status, Status::Matured);
    }

    #[test]
    fn ssb_full_term_interest() {
        let h = Holding::new(input(
            Terms::Ssb {
                rates: vec![3.0; 10],
            },
            10_000.0,
            "2025-01-02",
            "2035-01-02",
        ));
        let flows = cashflows(&h);
        let interest: f64 = flows
            .iter()
            .filter(|f| f.flow_type == FlowType::Interest)
            .map(|f| f.amount)
            .sum();
        assert!((interest - 3_000.0).abs() < 1e-6, "{interest}");
        assert_eq!(
            flows
                .iter()
                .filter(|f| f.flow_type == FlowType::Interest)
                .count(),
            20
        );
        // Payments land on the first business day: 1 Jul 2025 is a Tuesday.
        assert_eq!(flows[0].date, d("2025-07-01"));
    }

    #[test]
    fn ssb_partial_redemption() {
        let mut h = Holding::new(input(
            Terms::Ssb {
                rates: vec![2.0; 10],
            },
            10_000.0,
            "2025-01-02",
            "2035-01-02",
        ));
        h.redemptions.push(Redemption {
            id: Uuid::from_u128(1),
            date: d("2026-04-02"),
            amount: 4_000.0,
            price: None,
        });
        let flows = cashflows(&h);
        let principal: f64 = flows
            .iter()
            .filter(|f| f.flow_type == FlowType::Principal)
            .map(|f| f.amount)
            .sum();
        assert!((principal - 10_000.0).abs() < 1e-9);
        // Coupon on 1 Jul 2026 is on the remaining 6,000.
        let jul = flows
            .iter()
            .find(|f| f.date == d("2026-07-01") && f.flow_type == FlowType::Interest)
            .unwrap();
        assert!((jul.amount - 60.0).abs() < 1e-9);
        assert_eq!(view(&h, d("2026-05-01")).outstanding, 6_000.0);
    }

    #[test]
    fn ssb_yield_to_maturity() {
        let flat = Holding::new(input(
            Terms::Ssb {
                rates: vec![3.0; 10],
            },
            10_000.0,
            "2025-01-02",
            "2035-01-02",
        ));
        let y = view(&flat, d("2026-07-01")).yield_to_maturity.unwrap();
        assert!((y - 3.0).abs() < 0.02, "{y}");

        let step = Holding::new(input(
            Terms::Ssb {
                rates: vec![2.0, 2.2, 2.4, 2.6, 2.8, 3.0, 3.2, 3.4, 3.6, 3.8],
            },
            10_000.0,
            "2025-01-02",
            "2035-01-02",
        ));
        let v = view(&step, d("2030-01-02"));
        // Only the higher later coupons remain.
        assert!(v.yield_to_maturity.unwrap() > v.yield_pct + 0.4);
        assert!(view(&step, d("2035-02-01")).yield_to_maturity.is_none());
    }

    #[test]
    fn sgs_secondary_purchase() {
        let mut i = input(
            Terms::Sgs {
                coupon_rate: 3.0,
                price: 101.0,
                market_price: None,
            },
            5_000.0,
            "2024-03-01",
            "2029-03-01",
        );
        i.purchase_date = Some(d("2025-05-01"));
        let h = Holding::new(i);
        let flows = cashflows(&h);
        // Coupons Sep 25, Mar 26, Sep 26, Mar 27, Sep 27, Mar 28, Sep 28, Mar 29 + principal.
        assert_eq!(flows.len(), 9);
        assert!(cost(&h) > 5_050.0);
        assert!(purchase_yield(&h) < 3.0);
    }

    #[test]
    fn summary_aggregates() {
        let hs = vec![
            Holding::new(input(
                Terms::Tbill { cutoff_yield: 3.0 },
                10_000.0,
                "2026-07-02",
                "2026-12-31",
            )),
            Holding::new(input(
                Terms::Ssb {
                    rates: vec![3.0; 10],
                },
                20_000.0,
                "2025-01-02",
                "2035-01-02",
            )),
        ];
        let s = summarize(&hs, d("2026-11-23"), 24);
        assert_eq!(s.active, 2);
        assert!((s.total_face - 30_000.0).abs() < 1e-9);
        assert_eq!(s.ssb_held, 20_000.0);
        assert_eq!(s.monthly_cashflows.len(), 24);
        assert!(s.monthly_cashflows[1].tbill > 9_000.0);
        let rungs: f64 = s
            .maturity_ladder
            .iter()
            .map(|r| r.tbill + r.ssb + r.sgs)
            .sum();
        assert!((rungs - 30_000.0).abs() < 1e-9);
        // The T-bill's one payment is 38 days away; the SSB's 8 years of coupons sit well
        // inside its 8.1 years to maturity; the whole lies between, nearer the bigger SSB.
        let dur = |k: &str| s.by_kind.iter().find(|b| b.key == k).unwrap().duration;
        assert!((dur("tbill") - 38.0 / 365.0).abs() < 1e-9);
        assert!((6.0..8.1).contains(&dur("ssb")), "{}", dur("ssb"));
        assert!(s.duration > dur("tbill") && s.duration < dur("ssb"));
        assert!(s.duration > (dur("tbill") + dur("ssb")) / 2.0);
        // +1%: the T-bill loses about value x duration x 1%; the SSB can be redeemed at par.
        // -1%: both gain, the SSB by roughly its duration x 1% of its value.
        let tbill = view(&hs[0], d("2026-11-23"));
        assert!(
            tbill.rate_up < 0.0 && tbill.rate_up > -11.0,
            "{}",
            tbill.rate_up
        );
        assert!((s.rate_up - tbill.rate_up).abs() < 1e-9);
        let kind = |k: &str| s.by_kind.iter().find(|b| b.key == k).unwrap();
        assert_eq!(kind("ssb").rate_up, 0.0);
        assert!((kind("tbill").rate_down + kind("ssb").rate_down - s.rate_down).abs() < 1e-9);
        assert!(s.rate_down > 20_000.0 * 0.01 * 5.5, "{}", s.rate_down);
    }

    #[test]
    fn npv_discounts_remaining_payments() {
        let bill = Holding::new(input(
            Terms::Tbill { cutoff_yield: 3.0 },
            10_000.0,
            "2026-07-02",
            "2026-12-31",
        ));
        let df = |t: f64| 1.02f64.powf(-t);
        let n = npv(&bill, d("2026-11-23"), df).unwrap();
        assert!((n - 10_000.0 * 1.02f64.powf(-38.0 / 365.0)).abs() < 1e-6);
        assert_eq!(npv(&bill, d("2026-12-31"), df), None);
        // A 3% SSB on a 2% curve is worth more than par.
        let ssb = Holding::new(input(
            Terms::Ssb {
                rates: vec![3.0; 10],
            },
            10_000.0,
            "2025-01-02",
            "2035-01-02",
        ));
        assert!(npv(&ssb, d("2026-11-23"), df).unwrap() > 10_500.0);
    }

    #[test]
    fn ssb_switch_same_window() {
        // Old bond at a flat 3%, new at a flat 2%: switching must lose ~1 point.
        let old = Holding::new(input(
            Terms::Ssb {
                rates: vec![3.0; 10],
            },
            10_000.0,
            "2023-01-03",
            "2033-01-03",
        ));
        let s = ssb_switch(&old, &[2.0; 10], d("2027-01-04")).unwrap();
        assert!((s.years - 6.0).abs() < 0.01, "{s:?}");
        assert!((s.keep - 3.0).abs() < 0.02, "{s:?}");
        assert!((s.switch - 2.0).abs() < 0.02, "{s:?}");
        // Mid-period maturity: the new bond is redeemed with accrued interest.
        let s = ssb_switch(&old, &[2.0; 10], d("2027-04-01")).unwrap();
        assert!((s.switch - 2.0).abs() < 0.02, "{s:?}");
        // A step-up new bond only earns its early, lower rates over a short window.
        let short = Holding::new(input(
            Terms::Ssb {
                rates: vec![3.0; 10],
            },
            10_000.0,
            "2018-01-02",
            "2028-01-03",
        ));
        let step = [1.0, 1.0, 2.0, 2.0, 3.0, 3.0, 4.0, 4.0, 5.0, 5.0];
        let s = ssb_switch(&short, &step, d("2027-01-04")).unwrap();
        assert!((s.switch - 1.0).abs() < 0.02, "{s:?}");
    }

    #[test]
    fn ssb_hold_curve_weights_and_counts_to_maturity() {
        // Flat 3% for 10 years and flat 2%: each earns its rate over any window.
        let long = Holding::new(input(
            Terms::Ssb {
                rates: vec![3.0; 10],
            },
            30_000.0,
            "2025-01-02",
            "2035-01-02",
        ));
        let mut short = Holding::new(input(
            Terms::Ssb {
                rates: vec![2.0; 10],
            },
            20_000.0,
            "2019-01-02",
            "2029-01-02",
        ));
        // Half of the short one already redeemed: only 10,000 counts.
        short.redemptions.push(Redemption {
            id: Uuid::from_u128(1),
            date: d("2026-03-02"),
            amount: 10_000.0,
            price: None,
        });
        let from = d("2027-01-04");
        // Kept to maturity, it is the keep yield the compare uses.
        let keep = ssb_switch(&long, &[2.0; 10], from).unwrap().keep;
        assert!((ssb_keep_for(&long, from, 8).unwrap() - keep).abs() < 1e-9);
        assert!(ssb_keep_for(&long, from, 9).is_none());
        // A step-up bond kept only 1 year earns its current rate, not its 10-year average.
        let step = Holding::new(input(
            Terms::Ssb {
                rates: vec![1.0, 1.0, 2.0, 2.0, 3.0, 3.0, 4.0, 4.0, 5.0, 5.0],
            },
            10_000.0,
            "2025-01-02",
            "2035-01-02",
        ));
        assert!((ssb_keep_for(&step, from, 1).unwrap() - 2.0).abs() < 0.02);

        let c = ssb_hold_curve(&[long, short], from);
        // Up to 8 years the long bond is kept that long; at 9 it too is held to maturity
        // (8 years left), and the curve stops there.
        assert_eq!(c.len(), 9, "{c:?}");
        assert!(c.iter().all(|p| p.face == 40_000.0), "{c:?}");
        assert_eq!(c[0].years, 1);
        assert_eq!(c[0].to_maturity, 0.0);
        assert!((c[0].yield_pct - 2.75).abs() < 0.02, "{c:?}");
        // The short bond matures after 2 years and counts to maturity from then on.
        assert_eq!(c[2].to_maturity, 10_000.0);
        assert!((c[2].yield_pct - 2.75).abs() < 0.02, "{c:?}");
        assert_eq!(c[8].years, 9);
        assert_eq!(c[8].to_maturity, 40_000.0);
    }

    #[test]
    fn sgs_partial_sale() {
        let mut h = Holding::new(input(
            Terms::Sgs {
                coupon_rate: 3.0,
                price: 100.0,
                market_price: None,
            },
            10_000.0,
            "2025-03-01",
            "2030-03-01",
        ));
        // Sell 4,000 at 102 on 1 Jun 2026, between the Mar and Sep coupons.
        h.redemptions.push(Redemption {
            id: Uuid::from_u128(1),
            date: d("2026-06-01"),
            amount: 4_000.0,
            price: Some(102.0),
        });
        let flows = cashflows(&h);
        let on = |date: &str, t: FlowType| -> f64 {
            flows
                .iter()
                .filter(|f| f.date == d(date) && f.flow_type == t)
                .map(|f| f.amount)
                .sum()
        };
        assert!((on("2026-06-01", FlowType::Principal) - 4_080.0).abs() < 1e-9);
        // 92 of 184 days of a 1.5% half-year coupon, on 4,000.
        assert!((on("2026-06-01", FlowType::Interest) - 30.0).abs() < 0.01);
        assert!((on("2026-03-02", FlowType::Interest) - 150.0).abs() < 1e-9);
        assert!((on("2026-09-01", FlowType::Interest) - 90.0).abs() < 1e-9);
        assert!((on("2030-03-01", FlowType::Principal) - 6_000.0).abs() < 1e-9);

        let v = view(&h, d("2026-07-01"));
        assert_eq!(v.outstanding, 6_000.0);
        assert!((v.realised_gain - 80.0).abs() < 1e-9);
        assert!((v.cost - 6_000.0).abs() < 1e-6);
        assert!(v.current_value > 6_000.0 && v.current_value < 6_100.0);

        h.redemptions.push(Redemption {
            id: Uuid::from_u128(1),
            date: d("2026-08-03"),
            amount: 6_000.0,
            price: Some(99.0),
        });
        let v = view(&h, d("2026-09-01"));
        assert_eq!(v.status, Status::Redeemed);
        assert_eq!(v.current_value, 0.0);
        assert!((v.realised_gain - 20.0).abs() < 1e-9);
    }

    #[test]
    fn tbill_sale_before_maturity() {
        let mut h = Holding::new(input(
            Terms::Tbill { cutoff_yield: 2.0 },
            10_000.0,
            "2026-07-02",
            "2026-12-31",
        ));
        let c = cost(&h);
        h.redemptions.push(Redemption {
            id: Uuid::from_u128(1),
            date: d("2026-10-01"),
            amount: 5_000.0,
            price: Some(99.6),
        });
        let flows = cashflows(&h);
        let total = |t: FlowType| -> f64 {
            flows
                .iter()
                .filter(|f| f.flow_type == t)
                .map(|f| f.amount)
                .sum()
        };
        assert!((total(FlowType::Principal) - (4_980.0 + c / 2.0)).abs() < 1e-6);
        assert!((total(FlowType::Interest) - (10_000.0 - c) / 2.0).abs() < 1e-6);
        let v = view(&h, d("2026-10-02"));
        assert!((v.realised_gain - (4_980.0 - c / 2.0)).abs() < 1e-6);
        assert_eq!(v.outstanding, 5_000.0);
    }

    #[test]
    fn sale_validation() {
        let sgs = Holding::new(input(
            Terms::Sgs {
                coupon_rate: 3.0,
                price: 100.0,
                market_price: None,
            },
            10_000.0,
            "2025-03-01",
            "2030-03-01",
        ));
        let sale = |amount, price| RedemptionInput {
            date: d("2026-06-01"),
            amount,
            price,
        };
        assert!(sgs.validate_redemption(&sale(1_000.0, Some(101.0))).is_ok());
        assert!(sgs.validate_redemption(&sale(1_000.0, None)).is_err());
        assert!(sgs.validate_redemption(&sale(500.0, Some(101.0))).is_err());
        assert!(
            sgs.validate_redemption(&sale(11_000.0, Some(101.0)))
                .is_err()
        );
        let ssb = Holding::new(input(
            Terms::Ssb {
                rates: vec![3.0; 10],
            },
            10_000.0,
            "2025-01-02",
            "2035-01-02",
        ));
        assert!(ssb.validate_redemption(&sale(500.0, None)).is_ok());
        assert!(ssb.validate_redemption(&sale(500.0, Some(100.0))).is_err());
    }
}

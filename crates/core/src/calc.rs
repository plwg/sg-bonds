//! Pricing and date maths for SGS instruments.
//!
//! Conventions used:
//! * T-bills: simple-yield discount, Actual/365.
//! * SGS bonds: semi-annual coupons rolled back from maturity, Actual/Actual accrual,
//!   yield quoted with semi-annual compounding.
//! * Savings Bonds: coupons on the first business day of every sixth month after issue.
//!
//! Business days skip weekends and Singapore's fixed-date public holidays (with the
//! Sunday-to-Monday rule); moving holidays such as Chinese New Year are not modelled.

use jiff::ToSpan;
use jiff::civil::{Date, Weekday};

/// Add calendar months, clamping to the last day of a shorter month (31 Jan + 1 → 28 Feb).
pub fn add_months(d: Date, months: i32) -> Date {
    d.checked_add(months.months()).expect("date in range")
}

pub fn is_weekend(d: Date) -> bool {
    matches!(d.weekday(), Weekday::Saturday | Weekday::Sunday)
}

/// Singapore public holidays that fall on a fixed date every year. Lunar/Islamic/Hindu
/// holidays move year to year and are not modelled.
const FIXED_HOLIDAYS: [(i8, i8); 4] = [(1, 1), (5, 1), (8, 9), (12, 25)];

fn is_fixed_holiday(d: Date) -> bool {
    FIXED_HOLIDAYS.contains(&(d.month(), d.day()))
}

/// Fixed-date holiday, or the Monday after one that fell on a Sunday.
pub fn is_holiday(d: Date) -> bool {
    is_fixed_holiday(d)
        || (d.weekday() == Weekday::Monday && d.yesterday().is_ok_and(is_fixed_holiday))
}

pub fn is_business_day(d: Date) -> bool {
    !is_weekend(d) && !is_holiday(d)
}

/// Roll a date forward to the next business day.
pub fn next_business_day(mut d: Date) -> Date {
    while !is_business_day(d) {
        d = d.tomorrow().expect("date in range");
    }
    d
}

pub fn first_business_day(year: i16, month: i8) -> Date {
    next_business_day(Date::new(year, month, 1).expect("valid month"))
}

pub fn days_between(a: Date, b: Date) -> i64 {
    a.until(b).expect("date in range").get_days().into()
}

/// Bisection root finder on a monotone function.
fn solve(f: impl Fn(f64) -> f64, mut lo: f64, mut hi: f64) -> Option<f64> {
    let (mut flo, fhi) = (f(lo), f(hi));
    if flo.signum() == fhi.signum() {
        return None;
    }
    for _ in 0..200 {
        let mid = 0.5 * (lo + hi);
        let fm = f(mid);
        if fm == 0.0 || (hi - lo) < 1e-12 {
            return Some(mid);
        }
        if fm.signum() == flo.signum() {
            lo = mid;
            flo = fm;
        } else {
            hi = mid;
        }
    }
    Some(0.5 * (lo + hi))
}

// ---------------------------------------------------------------- T-bills

/// Price per 100 face for a T-bill with `days` to maturity at simple yield `yield_pct`.
pub fn tbill_price(yield_pct: f64, days: i64) -> f64 {
    100.0 / (1.0 + yield_pct / 100.0 * days as f64 / 365.0)
}

/// Simple yield (% p.a.) implied by a price per 100.
pub fn tbill_yield(price: f64, days: i64) -> f64 {
    (100.0 / price - 1.0) * 365.0 / days as f64 * 100.0
}

// ------------------------------------------------------------- SGS bonds

/// Regular coupon dates (unadjusted) strictly after `after`, up to and including maturity.
pub fn sgs_coupon_dates_after(maturity: Date, after: Date) -> Vec<Date> {
    let mut dates = Vec::new();
    let mut k = 0;
    loop {
        let d = add_months(maturity, -6 * k);
        if d <= after {
            break;
        }
        dates.push(d);
        k += 1;
    }
    dates.reverse();
    dates
}

/// (previous coupon date, next coupon date) around `settle`, previous <= settle < next.
pub fn sgs_coupon_period(maturity: Date, settle: Date) -> (Date, Date) {
    let mut k = 0;
    loop {
        let prev = add_months(maturity, -6 * (k + 1));
        if prev <= settle {
            return (prev, add_months(maturity, -6 * k));
        }
        k += 1;
    }
}

/// Accrued interest per 100 face at `settle` (Actual/Actual).
pub fn sgs_accrued(coupon_rate: f64, maturity: Date, settle: Date) -> f64 {
    if settle >= maturity {
        return 0.0;
    }
    let (prev, next) = sgs_coupon_period(maturity, settle);
    coupon_rate / 2.0 * days_between(prev, settle) as f64 / days_between(prev, next) as f64
}

/// Dirty price per 100 face from a yield (% p.a., semi-annual compounding).
pub fn sgs_dirty_price(coupon_rate: f64, maturity: Date, settle: Date, yld: f64) -> f64 {
    if settle >= maturity {
        return 100.0;
    }
    let (prev, next) = sgs_coupon_period(maturity, settle);
    let w = days_between(settle, next) as f64 / days_between(prev, next) as f64;
    let n = sgs_coupon_dates_after(maturity, settle).len();
    let v = 1.0 / (1.0 + yld / 200.0);
    let c = coupon_rate / 2.0;
    let mut pv = 0.0;
    for k in 0..n {
        pv += c * v.powf(k as f64 + w);
    }
    pv + 100.0 * v.powf((n - 1) as f64 + w)
}

pub fn sgs_clean_price(coupon_rate: f64, maturity: Date, settle: Date, yld: f64) -> f64 {
    sgs_dirty_price(coupon_rate, maturity, settle, yld) - sgs_accrued(coupon_rate, maturity, settle)
}

/// Yield to maturity (% p.a.) from a clean price per 100.
pub fn sgs_ytm(coupon_rate: f64, maturity: Date, settle: Date, clean: f64) -> Option<f64> {
    if settle >= maturity {
        return None;
    }
    let dirty = clean + sgs_accrued(coupon_rate, maturity, settle);
    solve(
        |y| sgs_dirty_price(coupon_rate, maturity, settle, y) - dirty,
        -50.0,
        100.0,
    )
}

/// Yield (% p.a., semi-annual compounding) that discounts `flows` — (years from now,
/// amount) — back to `price`. Used for the forward-looking yield on remaining payments.
pub fn irr(price: f64, flows: &[(f64, f64)]) -> Option<f64> {
    if price <= 0.0 || flows.is_empty() {
        return None;
    }
    solve(
        |y| {
            let base = 1.0 + y / 200.0;
            flows
                .iter()
                .map(|(t, a)| a / base.powf(2.0 * t))
                .sum::<f64>()
                - price
        },
        -50.0,
        100.0,
    )
}

/// Present value of `flows` — (years from now, amount) — at `yld` (% p.a., semi-annual
/// compounding, as in [`irr`]).
pub fn pv(flows: &[(f64, f64)], yld: f64) -> f64 {
    let base = 1.0 + yld / 200.0;
    flows.iter().map(|(t, a)| a / base.powf(2.0 * t)).sum()
}

/// Macaulay duration in years of `flows` — (years from now, amount) — discounted at `yld`
/// (% p.a., semi-annual compounding, as in [`irr`]): the present-value-weighted average time
/// to each payment.
pub fn macaulay(flows: &[(f64, f64)], yld: f64) -> Option<f64> {
    let base = 1.0 + yld / 200.0;
    let (mut pv, mut tpv) = (0.0, 0.0);
    for (t, a) in flows {
        let p = a / base.powf(2.0 * t);
        pv += p;
        tpv += t * p;
    }
    (pv > 0.0).then_some(tpv / pv)
}

// ---------------------------------------------------------- Savings Bonds

/// Payment date of the `k`-th SSB coupon (k = 0 is the issue date itself).
pub fn ssb_payment_date(issue: Date, k: u32) -> Date {
    let d = add_months(issue, 6 * k as i32);
    first_business_day(d.year(), d.month())
}

/// Average return per year (% p.a., semi-annual compounding) if the bond is held for
/// 1..=10 years — the "average return" figure MAS publishes for each SSB.
pub fn ssb_average_returns(rates: &[f64]) -> Vec<f64> {
    (1..=rates.len())
        .map(|years| {
            let periods = years * 2;
            let flows: Vec<f64> = (0..periods).map(|p| rates[p / 2] / 2.0).collect();
            let pv = |y: f64| {
                let v = 1.0 / (1.0 + y / 200.0);
                let coupons: f64 = flows
                    .iter()
                    .enumerate()
                    .map(|(i, c)| c * v.powi(i as i32 + 1))
                    .sum();
                coupons + 100.0 * v.powi(periods as i32) - 100.0
            };
            solve(pv, -50.0, 100.0).unwrap_or(f64::NAN)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Date {
        s.parse().unwrap()
    }

    #[test]
    fn add_months_clamps_to_month_end() {
        assert_eq!(add_months(d("2026-01-31"), 1), d("2026-02-28"));
        assert_eq!(add_months(d("2024-03-31"), -1), d("2024-02-29"));
        assert_eq!(add_months(d("2026-08-01"), 120), d("2036-08-01"));
        assert_eq!(days_between(d("2026-11-01"), d("2026-12-25")), 54);
        assert_eq!(days_between(d("2026-12-25"), d("2026-11-01")), -54);
    }

    #[test]
    fn tbill_round_trip() {
        let p = tbill_price(3.70, 182);
        assert!((p - 98.1878).abs() < 1e-3, "{p}");
        assert!((tbill_yield(p, 182) - 3.70).abs() < 1e-9);
    }

    #[test]
    fn business_days() {
        // 1 Mar 2025 is a Saturday.
        assert_eq!(first_business_day(2025, 3), d("2025-03-03"));
        assert_eq!(next_business_day(d("2025-03-04")), d("2025-03-04"));
        // New Year's Day 2027 is a Friday; Christmas 2022 fell on a Sunday.
        assert_eq!(first_business_day(2027, 1), d("2027-01-04"));
        assert_eq!(next_business_day(d("2022-12-26")), d("2022-12-27"));
    }

    #[test]
    fn sgs_period_and_accrual() {
        let mat = d("2034-07-01");
        let (prev, next) = sgs_coupon_period(mat, d("2025-03-15"));
        assert_eq!((prev, next), (d("2025-01-01"), d("2025-07-01")));
        // On a coupon date accrual restarts at zero.
        assert_eq!(sgs_accrued(3.0, mat, d("2025-01-01")), 0.0);
        let ai = sgs_accrued(3.0, mat, d("2025-03-15"));
        assert!((ai - 1.5 * 73.0 / 181.0).abs() < 1e-12);
    }

    #[test]
    fn sgs_par_bond_yields_coupon() {
        let mat = d("2035-06-01");
        let settle = d("2025-06-01");
        let y = sgs_ytm(2.875, mat, settle, 100.0).unwrap();
        assert!((y - 2.875).abs() < 1e-8, "{y}");
        let y2 = sgs_ytm(2.875, mat, d("2025-09-17"), 100.0).unwrap();
        assert!((y2 - 2.875).abs() < 0.01, "{y2}");
    }

    #[test]
    fn sgs_price_yield_inverse() {
        let mat = d("2030-03-01");
        let settle = d("2026-11-23");
        let clean = sgs_clean_price(2.5, mat, settle, 3.1);
        assert!(clean < 100.0);
        let y = sgs_ytm(2.5, mat, settle, clean).unwrap();
        assert!((y - 3.1).abs() < 1e-8);
    }

    #[test]
    fn coupon_dates() {
        let dates = sgs_coupon_dates_after(d("2027-02-01"), d("2025-12-31"));
        assert_eq!(
            dates,
            vec![d("2026-02-01"), d("2026-08-01"), d("2027-02-01")]
        );
    }

    #[test]
    fn irr_matches_par_bond() {
        let flows: Vec<(f64, f64)> = (1..=4)
            .map(|k| (k as f64 / 2.0, if k == 4 { 101.5 } else { 1.5 }))
            .collect();
        assert!((irr(100.0, &flows).unwrap() - 3.0).abs() < 1e-9);
        assert!(irr(99.0, &flows).unwrap() > 3.0);
    }

    #[test]
    fn macaulay_zero_and_par_bond() {
        // A single payment's duration is its time.
        assert!((macaulay(&[(0.5, 100.0)], 3.7).unwrap() - 0.5).abs() < 1e-12);
        // Par bond: D = (1 + y) / y * (1 - (1 + y)^-n) periods, y the rate per period.
        let flows: Vec<(f64, f64)> = (1..=4)
            .map(|k| (k as f64 / 2.0, if k == 4 { 101.5 } else { 1.5 }))
            .collect();
        let y: f64 = 0.015;
        let want = (1.0 + y) / y * (1.0 - (1.0 + y).powi(-4)) / 2.0;
        assert!((macaulay(&flows, 3.0).unwrap() - want).abs() < 1e-12);
        assert_eq!(macaulay(&[], 3.0), None);
        assert!((pv(&flows, 3.0) - 100.0).abs() < 1e-9);
        assert!(pv(&flows, 4.0) < 100.0 && pv(&flows, 2.0) > 100.0);
    }

    #[test]
    fn ssb_flat_rates_average_equals_rate() {
        let r = ssb_average_returns(&[3.0; 10]);
        assert_eq!(r.len(), 10);
        assert!(r.iter().all(|x| (x - 3.0).abs() < 1e-8));
    }

    #[test]
    fn ssb_step_up_average_rises() {
        let rates = [2.5, 2.6, 2.7, 2.8, 2.9, 3.0, 3.0, 3.1, 3.1, 3.2];
        let r = ssb_average_returns(&rates);
        assert!((r[0] - 2.5).abs() < 1e-8);
        assert!(r.windows(2).all(|w| w[1] > w[0]));
        assert!(r[9] < 3.2 && r[9] > 2.5);
    }
}

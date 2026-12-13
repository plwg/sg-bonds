//! The SGS yield curve the NPV view discounts on, out to 50 years.
//!
//! MAS quotes benchmark yields at 1, 2, 5, 10, 15, 20, 30 and 50 years, but each benchmark
//! is a real bond with less time left than its label: in Dec 2026 the "50-year" one matures
//! in 2072, 45.6 years away. So each benchmark is matched to its bond by the price and yield
//! MAS quotes, and goes on the curve at the years that bond has left. The curve is then built
//! the way MAS builds the SSB curve (a Hermite spline through par yields, bootstrapped into
//! yearly discount factors), only longer.
//!
//! The SSB projection keeps MAS's own method on nominal 1, 2, 5 and 10 years.

use std::collections::BTreeMap;

use jiff::civil::Date;
use serde::Serialize;

use crate::calc;
use crate::mas_data::{Benchmark, MasData};

/// One point of the curve.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CurvePoint {
    /// MAS's label, in years.
    pub tenor: u32,
    /// Years its bond has left (the label, if it couldn't be matched to a bond).
    pub years: f64,
    /// % p.a.
    pub yield_pct: f64,
    /// The bond the benchmark was matched to.
    pub issue_code: Option<String>,
}

/// A benchmark matches a bond whose yield at the quoted price is within this of the quoted
/// yield (MAS quotes yields to 2 dp).
const MATCH_TOLERANCE: f64 = 0.015;

/// The latest curve in the MAS data: its date and points, shortest first. Falls back to the
/// 1, 2, 5 and 10-year yields at their nominal tenors for data without the full benchmarks.
pub fn latest(mas: &MasData) -> Option<(Date, Vec<CurvePoint>)> {
    if let Some(b) = &mas.benchmarks {
        let points = place(mas, b.date, &b.points);
        if !points.is_empty() {
            return Some((b.date, points));
        }
    }
    let last = mas.daily.iter().max_by_key(|d| d.date)?;
    let nominal = [(1, last.y1), (2, last.y2), (5, last.y5), (10, last.y10)];
    Some((
        last.date,
        nominal
            .into_iter()
            .map(|(tenor, y)| CurvePoint {
                tenor,
                years: tenor.into(),
                yield_pct: y,
                issue_code: None,
            })
            .collect(),
    ))
}

/// A bond the data knows: coupon, maturity and every tenor it was auctioned as.
struct Bond<'a> {
    code: &'a str,
    coupon: f64,
    maturity: Date,
    tenors: Vec<f64>,
}

fn bonds(mas: &MasData, day: Date) -> Vec<Bond<'_>> {
    let mut by_code: BTreeMap<&str, Bond> = BTreeMap::new();
    for r in &mas.bills_bonds {
        let (Some(coupon), Some(maturity)) = (r.rate, r.maturity_date) else {
            continue;
        };
        if r.bill_bond_ind != "bond" || r.issue_date > day || maturity <= day {
            continue;
        }
        let b = by_code.entry(&r.issue_code).or_insert(Bond {
            code: &r.issue_code,
            coupon,
            maturity,
            tenors: Vec::new(),
        });
        b.tenors.extend(r.auction_tenor);
    }
    by_code.into_values().collect()
}

fn years_between(a: Date, b: Date) -> f64 {
    calc::days_between(a, b) as f64 / 365.0
}

/// Put each benchmark at the years its bond has left on `day`, shortest first.
fn place(mas: &MasData, day: Date, benchmarks: &[Benchmark]) -> Vec<CurvePoint> {
    let bonds = bonds(mas, day);
    let mut points: Vec<CurvePoint> = benchmarks
        .iter()
        .filter(|b| b.yield_pct.is_finite())
        .map(|b| {
            let bond = b.price.and_then(|p| match_bond(&bonds, day, b, p));
            CurvePoint {
                tenor: b.tenor,
                years: bond.map_or(b.tenor.into(), |x| years_between(day, x.maturity)),
                yield_pct: b.yield_pct,
                issue_code: bond.map(|x| x.code.to_string()),
            }
        })
        .collect();
    points.sort_by(|a, b| a.years.total_cmp(&b.years));
    // Two benchmarks on one bond, or out of order: keep the first of each.
    points.dedup_by(|b, a| b.years - a.years < 0.05);
    points
}

/// The bond whose yield at the quoted price is the quoted yield. Bonds last auctioned at this
/// tenor win a tie (two 2.25% bonds both price near par), then the closest maturity.
fn match_bond<'a>(bonds: &'a [Bond], day: Date, b: &Benchmark, price: f64) -> Option<&'a Bond<'a>> {
    let tenor = f64::from(b.tenor);
    bonds
        .iter()
        .filter_map(|x| {
            let y = calc::sgs_ytm(x.coupon, x.maturity, day, price)?;
            let miss = (y - b.yield_pct).abs();
            (miss <= MATCH_TOLERANCE).then_some((x, miss))
        })
        .min_by(|(x, mx), (y, my)| {
            let other_tenor = |b: &Bond| !b.tenors.contains(&tenor);
            other_tenor(x)
                .cmp(&other_tenor(y))
                .then(mx.total_cmp(my))
                .then(
                    (years_between(day, x.maturity) - tenor)
                        .abs()
                        .total_cmp(&(years_between(day, y.maturity) - tenor).abs()),
                )
        })
        .map(|(x, _)| x)
}

/// The cubic Hermite spline through `(ts, ys)` whose slope at each knot is the average of the
/// neighbouring secant slopes (one-sided at the ends): the one MAS uses for the SSB par curve.
/// Flat beyond the first and last knots.
pub(crate) fn hermite(ts: &[f64], ys: &[f64], t: f64) -> f64 {
    let n = ts.len();
    if n == 1 || t <= ts[0] {
        return ys[0];
    }
    if t >= ts[n - 1] {
        return ys[n - 1];
    }
    let secant = |k: usize| (ys[k + 1] - ys[k]) / (ts[k + 1] - ts[k]);
    let slope = |k: usize| match k {
        0 => secant(0),
        k if k == n - 1 => secant(n - 2),
        k => 0.5 * (secant(k - 1) + secant(k)),
    };
    let k = ts[..n - 1].iter().rposition(|&x| x <= t).unwrap_or(0);
    let h = ts[k + 1] - ts[k];
    let s = (t - ts[k]) / h;
    let (s2, s3) = (s * s, s * s * s);
    (2.0 * s3 - 3.0 * s2 + 1.0) * ys[k]
        + (s3 - 2.0 * s2 + s) * h * slope(k)
        + (-2.0 * s3 + 3.0 * s2) * ys[k + 1]
        + (s3 - s2) * h * slope(k + 1)
}

/// Discount factors for years 1, 2, … bootstrapped from annual-coupon par yields (% p.a.).
pub(crate) fn bootstrap(par_pct: &[f64]) -> Vec<f64> {
    let mut sum = 0.0;
    par_pct
        .iter()
        .map(|y| {
            let y = y / 100.0;
            let d = (1.0 - y * sum) / (1.0 + y);
            sum += d;
            d
        })
        .collect()
}

/// Discount factor for a payment `t` years away, from yearly discount factors: log-linear
/// between whole years, the 1-year rate inside a year, the last year's zero rate past the end.
pub(crate) fn discount_from(df: Vec<f64>) -> impl Fn(f64) -> f64 {
    let n = df.len();
    move |t: f64| {
        if t <= 1.0 {
            df[0].powf(t)
        } else if t >= n as f64 {
            df[n - 1].powf(t / n as f64)
        } else {
            let a = t.floor();
            let w = t - a;
            let (lo, hi) = (df[a as usize - 1], df[a as usize]);
            ((1.0 - w) * lo.ln() + w * hi.ln()).exp()
        }
    }
}

/// Discount factor for a payment `t` years away on the curve through `points` (shortest
/// first): par yields for every whole year to the last point, then bootstrapped.
pub fn discount(points: &[CurvePoint]) -> impl Fn(f64) -> f64 + use<> {
    let ts: Vec<f64> = points.iter().map(|p| p.years).collect();
    let ys: Vec<f64> = points.iter().map(|p| p.yield_pct).collect();
    let last = ts.last().copied().unwrap_or(1.0).ceil().clamp(1.0, 60.0) as usize;
    let par: Vec<f64> = (1..=last).map(|t| hermite(&ts, &ys, t as f64)).collect();
    discount_from(bootstrap(&par))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mas_data::{BillBondRow, DailyYields};

    fn d(s: &str) -> Date {
        s.parse().unwrap()
    }

    fn point(years: f64, y: f64) -> CurvePoint {
        CurvePoint {
            tenor: years.round() as u32,
            years,
            yield_pct: y,
            issue_code: None,
        }
    }

    fn bond(code: &str, coupon: f64, issue: &str, maturity: &str, tenor: f64) -> BillBondRow {
        BillBondRow {
            issue_code: code.into(),
            product_type: "N".into(),
            bill_bond_ind: "bond".into(),
            issue_no: None,
            issue_date: d(issue),
            first_issue_date: None,
            auction_date: None,
            maturity_date: Some(d(maturity)),
            auction_tenor: Some(tenor),
            rate: Some(coupon),
            cutoff_yield: None,
            cutoff_price: None,
        }
    }

    fn bench(tenor: u32, y: f64, price: Option<f64>) -> Benchmark {
        Benchmark {
            tenor,
            yield_pct: y,
            price,
        }
    }

    #[test]
    fn flat_curve_discounts_at_its_yield() {
        let pts: Vec<_> = [1.0, 2.0, 5.0, 10.0, 30.0, 45.6]
            .map(|t| point(t, 3.0))
            .into();
        let df = discount(&pts);
        for t in [0.25, 1.0, 2.5, 9.75, 12.0, 45.6, 55.0] {
            assert!((df(t) - 1.03f64.powf(-t)).abs() < 1e-12, "{t}");
        }
    }

    #[test]
    fn prices_a_par_bond_at_each_point_at_par() {
        let pts: Vec<_> = [
            (1.0, 1.95),
            (2.0, 2.03),
            (5.0, 2.02),
            (10.0, 2.18),
            (20.0, 2.24),
            (30.0, 2.3),
            (46.0, 2.49),
        ]
        .map(|(t, y)| point(t, y))
        .into();
        let df = discount(&pts);
        for p in &pts {
            let n = p.years as usize;
            let c = p.yield_pct / 100.0;
            let pv: f64 = (1..=n).map(|t| c * df(t as f64)).sum::<f64>() + df(n as f64);
            assert!((pv - 1.0).abs() < 1e-12, "{}y: {pv}", p.years);
        }
        // A rising long end discounts the far payments harder than the 10-year rate would.
        assert!(df(45.0) < 1.0218f64.powf(-45.0));
    }

    #[test]
    fn hermite_reproduces_the_ssb_par_curve_knots() {
        let ts = [1.0, 2.0, 5.0, 10.0];
        let ys = [1.83, 1.91, 2.15, 2.38];
        for (t, y) in ts.iter().zip(ys) {
            assert!((hermite(&ts, &ys, *t) - y).abs() < 1e-12);
        }
        assert_eq!(hermite(&ts, &ys, 0.5), 1.83);
        assert_eq!(hermite(&ts, &ys, 12.0), 2.38);
    }

    /// MAS's benchmarks of 11 Dec 2026 and the bonds behind them.
    fn dec_2026() -> MasData {
        MasData {
            bills_bonds: vec![
                bond("NZ16100X", 2.25, "2016-08-01", "2036-08-01", 20.0),
                bond("NZ16100X", 2.25, "2026-09-01", "2036-08-01", 10.0),
                bond("NY25200N", 2.25, "2025-07-01", "2040-07-01", 15.0),
                bond("NZ26300E", 2.375, "2026-08-03", "2046-08-01", 20.0),
                bond("NA24300E", 3.25, "2024-06-03", "2054-06-01", 30.0),
                bond("NC22300W", 3.0, "2022-08-01", "2072-08-01", 50.0),
            ],
            benchmarks: Some(crate::mas_data::Benchmarks {
                date: d("2026-12-11"),
                points: vec![
                    bench(1, 1.95, None),
                    bench(10, 2.18, Some(100.57)),
                    bench(15, 2.25, Some(100.02)),
                    bench(20, 2.24, Some(102.16)),
                    bench(30, 2.3, Some(119.25)),
                    bench(50, 2.49, Some(113.98)),
                    // Not in the data above: stays at its label.
                    bench(5, 2.02, Some(99.9)),
                ],
            }),
            ..Default::default()
        }
    }

    #[test]
    fn places_each_benchmark_at_its_bond() {
        let (date, pts) = latest(&dec_2026()).unwrap();
        assert_eq!(date, d("2026-12-11"));
        let got: Vec<_> = pts
            .iter()
            .map(|p| {
                (
                    p.tenor,
                    p.issue_code.as_deref(),
                    (p.years * 10.0).round() / 10.0,
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                (1, None, 1.0),
                (5, None, 5.0),
                (10, Some("NZ16100X"), 9.6),
                // NZ16100X prices the same at par, but NY25200N is the 15-year bond.
                (15, Some("NY25200N"), 13.6),
                (20, Some("NZ26300E"), 19.7),
                // NC22300W also yields 2.30% at 119.25, but NA24300E is the 30-year bond.
                (30, Some("NA24300E"), 27.5),
                (50, Some("NC22300W"), 45.7),
            ]
        );
    }

    #[test]
    fn falls_back_to_the_ten_year_curve() {
        let mas = MasData {
            daily: vec![DailyYields {
                date: d("2026-12-11"),
                y1: 1.95,
                y2: 2.03,
                y5: 2.02,
                y10: 2.18,
            }],
            ..Default::default()
        };
        let (_, pts) = latest(&mas).unwrap();
        let years: Vec<_> = pts.iter().map(|p| p.years).collect();
        assert_eq!(years, [1.0, 2.0, 5.0, 10.0]);
    }
}

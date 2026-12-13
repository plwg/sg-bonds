//! Projection of the next Savings Bond's step-up rates from MAS data.
//!
//! MAS sets each SSB's coupons from the average 1, 2, 5 and 10-year SGS benchmark yields
//! of the month two months before issue (e.g. November yields → January issue), as laid
//! out in MAS's "Singapore Savings Bonds: Technical Specifications", section 4: a Hermite
//! spline par curve, bootstrapped discount factors, coupons that make every holding period
//! earn its SGS yield, and a least-squares adjustment when that would break the step-up.
//!
//! Backtested against all 135 issues from Oct 2015 to Dec 2026: 98.6% of the 1,350 yearly
//! rates match MAS exactly and the rest are off by 0.01.

use jiff::civil::Date;
use serde::Serialize;

use crate::calc;
use crate::mas_data::{DailyYields, MasData};

/// Benchmark tenors (years) MAS takes reference yields for.
const TENORS: [f64; 4] = [1.0, 2.0, 5.0, 10.0];

/// SGS par yields (% p.a.) for 1..=10 years from the 1, 2, 5 and 10-year reference yields.
///
/// MAS (Technical Specifications 4.2) interpolates "using a hermite spline function". The
/// cubic Hermite spline whose slope at each knot is the average of the neighbouring secant
/// slopes (one-sided at the ends) is the one that reproduces MAS's published coupons.
pub fn par_curve(yields: [f64; 4]) -> [f64; 10] {
    let secant: [f64; 3] =
        std::array::from_fn(|k| (yields[k + 1] - yields[k]) / (TENORS[k + 1] - TENORS[k]));
    let slope = [
        secant[0],
        0.5 * (secant[0] + secant[1]),
        0.5 * (secant[1] + secant[2]),
        secant[2],
    ];
    std::array::from_fn(|i| {
        let t = (i + 1) as f64;
        let k = TENORS[..3]
            .iter()
            .rposition(|&x| x <= t)
            .unwrap_or(0)
            .min(2);
        let h = TENORS[k + 1] - TENORS[k];
        let s = (t - TENORS[k]) / h;
        let (s2, s3) = (s * s, s * s * s);
        (2.0 * s3 - 3.0 * s2 + 1.0) * yields[k]
            + (s3 - 2.0 * s2 + s) * h * slope[k]
            + (-2.0 * s3 + 3.0 * s2) * yields[k + 1]
            + (s3 - s2) * h * slope[k + 1]
    })
}

/// Discount factors for 1..=10 years bootstrapped from annual-coupon par yields (spec 4.3a).
fn discount_factors(par_pct: &[f64; 10]) -> [f64; 10] {
    let mut df = [0.0; 10];
    let mut sum = 0.0;
    for (d, y) in df.iter_mut().zip(par_pct) {
        let y = y / 100.0;
        *d = (1.0 - y * sum) / (1.0 + y);
        sum += *d;
    }
    df
}

/// Discount factor for a payment `t` years away on the SGS curve given by the 1, 2, 5 and
/// 10-year reference yields: the par curve and its bootstrapped yearly discount factors, as
/// MAS builds them for SSB coupons, joined log-linearly between whole years. Inside a year it
/// uses the 1-year rate; past ten, the 10-year zero rate.
pub fn curve_discount(yields: [f64; 4]) -> impl Fn(f64) -> f64 {
    let df = discount_factors(&par_curve(yields));
    move |t: f64| {
        if t <= 1.0 {
            df[0].powf(t)
        } else if t >= 10.0 {
            df[9].powf(t / 10.0)
        } else {
            let a = t.floor();
            let w = t - a;
            let (lo, hi) = (df[a as usize - 1], df[a as usize]);
            ((1.0 - w) * lo.ln() + w * hi.ln()).exp()
        }
    }
}

/// MAS's step-up coupons (% p.a., 2 dp) from the average 1, 2, 5 and 10-year SGS yields
/// of the reference month, following the Technical Specifications section 4:
///
/// 1. interpolate the par curve ([`par_curve`]) and bootstrap discount factors;
/// 2. set each year's coupon so a bond held for N years is worth par (spec 4.3b), which
///    makes the N-year average return equal the N-year SGS yield;
/// 3. if those coupons ever step down, lower them by the least amount that restores the
///    step-up (spec 4.5): minimise Σ eₜ², where eₜ is how far below par a bond held t years
///    is worth, subject to eₜ ≥ 0, e₁₀ = 0 and coupons that never fall.
///
/// Backtested against all 135 issues from Oct 2015 to Dec 2026 (`tests/data/ssb_history.json`):
/// 98% of coupons match MAS exactly and every one is within 0.01.
pub fn project_coupons(yields: [f64; 4]) -> [f64; 10] {
    let df = discount_factors(&par_curve(yields));
    let mut coupons = [0.0; 10];
    let mut paid = 0.0;
    for t in 0..10 {
        coupons[t] = ((1.0 - paid) / df[t] - 1.0) * 100.0;
        paid += df[t] * coupons[t] / 100.0;
    }
    if coupons.windows(2).any(|w| w[1] < w[0]) {
        coupons = step_up_adjusted(&df);
    }
    coupons.map(round2)
}

/// The spec 4.5 least-squares adjustment, solved as a QP over the step-ups αⱼ ≥ 0
/// (coupon t = α₁ + … + αₜ), in percent.
fn step_up_adjusted(df: &[f64; 10]) -> [f64; 10] {
    use clarabel::algebra::CscMatrix;
    use clarabel::solver::{
        DefaultSettingsBuilder, DefaultSolver, IPSolver, NonnegativeConeT, ZeroConeT,
    };

    // e = b − M·α, with b_t = 100(1 − DF_t) and M[t][j] = DF_j + … + DF_t for j ≤ t.
    let b: [f64; 10] = std::array::from_fn(|t| 100.0 * (1.0 - df[t]));
    let mut m = [[0.0; 10]; 10];
    for (t, row) in m.iter_mut().enumerate() {
        for (j, cell) in row.iter_mut().enumerate().take(t + 1) {
            *cell = df[j..=t].iter().sum();
        }
    }
    // Objective ½αᵀPα + qᵀα with P = 2MᵀM (upper triangle) and q = −2Mᵀb.
    let mut p = [[0.0; 10]; 10];
    let mut q = [0.0; 10];
    for i in 0..10 {
        for j in i..10 {
            p[i][j] = 2.0 * (0..10).map(|t| m[t][i] * m[t][j]).sum::<f64>();
        }
        q[i] = -2.0 * (0..10).map(|t| m[t][i] * b[t]).sum::<f64>();
    }
    // Constraints A·α + s = rhs: s ∈ {0} for e₁₀ = 0, s ≥ 0 for e₁..e₉ ≥ 0 and α ≥ 0.
    let mut a = [[0.0; 10]; 20];
    let mut rhs = [0.0; 20];
    a[0] = m[9];
    rhs[0] = b[9];
    a[1..10].copy_from_slice(&m[..9]);
    rhs[1..10].copy_from_slice(&b[..9]);
    for j in 0..10 {
        a[10 + j][j] = -1.0;
    }
    let cones = [ZeroConeT(1), NonnegativeConeT(19)];
    let settings = DefaultSettingsBuilder::default()
        .verbose(false)
        .build()
        .expect("valid solver settings");
    let mut solver = DefaultSolver::new(
        &CscMatrix::from(&p),
        &q,
        &CscMatrix::from(&a),
        &rhs,
        &cones,
        settings,
    )
    .expect("well-formed QP");
    solver.solve();
    let mut out = [0.0; 10];
    let mut c = 0.0;
    for (o, alpha) in out.iter_mut().zip(&solver.solution.x) {
        c += alpha.max(0.0);
        *o = c;
    }
    out
}

/// Widening of the textbook band, found by backtesting Nov 2024 – Oct 2026 month-to-date
/// estimates against final monthly averages, to cover about 90% of outcomes. The 1-year
/// yield trends within months, so it needs more.
const BAND_SCALE: [f64; 4] = [2.0, 1.3, 1.3, 1.3];
const Z90: f64 = 1.645;

#[derive(Debug, Clone, PartialEq)]
pub struct MonthEstimate {
    /// Expected full-month average yield (1, 2, 5, 10 years).
    pub center: [f64; 4],
    /// Half-width of the ~90% range around `center`.
    pub half_width: [f64; 4],
}

/// Estimate the full-month average from `n` days so far out of `total`.
///
/// Remaining days are assumed to start from the latest yield (this beat the plain
/// month-to-date average in backtests) and to wander like a random walk with the given
/// daily standard deviation; the average of `m` such days has variance
/// σ²·m(m+1)(2m+1)/(6m²), weighted by m/total in the monthly mean.
pub fn estimate_month_average(
    mtd: [f64; 4],
    latest: [f64; 4],
    n: usize,
    total: usize,
    daily_sd: [f64; 4],
) -> MonthEstimate {
    let total = total.max(n).max(1);
    let m = (total - n) as f64;
    let (n, total) = (n as f64, total as f64);
    let spread = (m * (m + 1.0) * (2.0 * m + 1.0) / 6.0).sqrt() / total;
    let mut center = [0.0; 4];
    let mut half_width = [0.0; 4];
    for i in 0..4 {
        center[i] = (n * mtd[i] + m * latest[i]) / total;
        half_width[i] = Z90 * BAND_SCALE[i] * daily_sd[i] * spread;
    }
    MonthEstimate { center, half_width }
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

// ---------------------------------------------------------------- output

#[derive(Debug, Clone, Serialize)]
pub struct Issue {
    /// `YYYY-MM` of the issue.
    pub issue_month: String,
    pub issue_code: Option<String>,
    pub issue_date: Option<Date>,
    pub announce_date: Option<Date>,
    pub last_day_to_apply: Option<Date>,
    pub coupons: Vec<f64>,
    pub average_returns: Vec<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Projection {
    /// Month whose average yields set the projected issue.
    pub reference_month: String,
    pub latest_data: Date,
    pub days_of_data: usize,
    /// Business days in the reference month (excluding moving holidays).
    pub days_in_month: usize,
    /// Expected full-month average yields (1, 2, 5, 10 years) used for the projection.
    pub average_yields: [f64; 4],
    /// Plain average of the days published so far.
    pub month_to_date_yields: [f64; 4],
    /// How far the projection could still move; `None` once MAS has announced the issue.
    pub range: Option<Range>,
    pub daily: Vec<DailyYields>,
    pub projected: Issue,
    /// MAS has already announced the projected issue (early in a month).
    pub already_announced: bool,
    pub latest_announced: Option<Issue>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    Low,
    Medium,
    High,
}

/// ~90% range for the projection, from yields still to be published this month.
#[derive(Debug, Clone, Serialize)]
pub struct Range {
    pub confidence: Confidence,
    pub remaining_days: usize,
    pub yields_low: [f64; 4],
    pub yields_high: [f64; 4],
    pub coupons_low: Vec<f64>,
    pub coupons_high: Vec<f64>,
    pub average_returns_low: Vec<f64>,
    pub average_returns_high: Vec<f64>,
}

fn ym(d: Date) -> String {
    format!("{:04}-{:02}", d.year(), d.month())
}

fn business_days_in_month(year: i16, month: i8) -> usize {
    let first = Date::new(year, month, 1).expect("valid month");
    first
        .series(jiff::Span::new().days(1))
        .take(first.days_in_month() as usize)
        .filter(|d| calc::is_business_day(*d))
        .count()
}

/// The projection of the next SSB from MAS data.
pub fn project(mas: &MasData) -> Result<Projection, String> {
    let rows: Vec<DailyYields> = mas.daily.clone();
    let latest = rows
        .iter()
        .map(|r| r.date)
        .max()
        .ok_or("MAS returned no SGS yields")?;
    let reference_month = ym(latest);

    // Typical day-to-day move of each yield, for the uncertainty band.
    let mut sorted: Vec<&DailyYields> = rows.iter().collect();
    sorted.sort_by_key(|r| r.date);
    let tenor = |r: &DailyYields| [r.y1, r.y2, r.y5, r.y10];
    let mut daily_sd = [0.0; 4];
    for (i, sd) in daily_sd.iter_mut().enumerate() {
        let diffs: Vec<f64> = sorted
            .windows(2)
            .map(|w| tenor(w[1])[i] - tenor(w[0])[i])
            .collect();
        let mean = diffs.iter().sum::<f64>() / diffs.len().max(1) as f64;
        *sd = (diffs.iter().map(|d| (d - mean).powi(2)).sum::<f64>() / diffs.len().max(1) as f64)
            .sqrt();
    }

    let mut month_rows: Vec<DailyYields> = rows
        .into_iter()
        .filter(|r| ym(r.date) == reference_month)
        .collect();
    month_rows.sort_by_key(|r| r.date);
    let n = month_rows.len();
    let mut mtd = [0.0; 4];
    for r in &month_rows {
        for (m, v) in mtd.iter_mut().zip(tenor(r)) {
            *m += v / n as f64;
        }
    }
    let last = tenor(month_rows.last().expect("latest month has a row"));
    let days_in_month = business_days_in_month(latest.year(), latest.month()).max(n);
    let est = estimate_month_average(mtd, last, n, days_in_month, daily_sd);
    // MAS works from the unrounded monthly averages; rounding first costs accuracy.
    let y = est.center.map(round2);
    let shifted = |sign: f64| -> [f64; 4] {
        std::array::from_fn(|i| est.center[i] + sign * est.half_width[i])
    };
    let (y_low, y_high) = (shifted(-1.0), shifted(1.0));
    let coupons = project_coupons(est.center);
    let coupons_low = project_coupons(y_low);
    let coupons_high = project_coupons(y_high);
    let avg_low = calc::ssb_average_returns(&coupons_low);
    let avg_high = calc::ssb_average_returns(&coupons_high);
    let width10 = (avg_high[9] - avg_low[9]) / 2.0;
    let confidence = if width10 <= 0.03 {
        Confidence::High
    } else if width10 <= 0.08 {
        Confidence::Medium
    } else {
        Confidence::Low
    };
    let issue_first = calc::add_months(latest.first_of_month(), 2);
    let issue_month = ym(issue_first);

    let issue_from_mas = |code: &str| -> Option<Issue> {
        let l = mas.ssbs.iter().find(|l| l.issue_code == code)?;
        let coupons = mas.ssb_coupons(code)?;
        Some(Issue {
            issue_month: ym(l.issue_date),
            issue_code: Some(code.to_string()),
            issue_date: Some(l.issue_date),
            announce_date: l.ann_date,
            last_day_to_apply: l.last_day_to_apply,
            average_returns: calc::ssb_average_returns(&coupons),
            coupons,
        })
    };

    let mut announced: Vec<&crate::mas_data::SsbRow> = mas
        .ssbs
        .iter()
        .filter(|l| mas.ssb_coupons(&l.issue_code).is_some())
        .collect();
    announced.sort_by_key(|l| std::cmp::Reverse(l.issue_date));
    let already = announced.iter().find(|l| ym(l.issue_date) == issue_month);
    let latest_announced = announced
        .iter()
        .find(|l| ym(l.issue_date) < issue_month)
        .and_then(|l| issue_from_mas(&l.issue_code));

    let announce_month = calc::add_months(issue_first, -1);
    // Once MAS has published the issue, show its real rates instead of a projection.
    let announced_issue = already.and_then(|l| issue_from_mas(&l.issue_code));
    let range = announced_issue.is_none().then(|| Range {
        confidence,
        remaining_days: days_in_month - n,
        yields_low: y_low.map(round2),
        yields_high: y_high.map(round2),
        coupons_low: coupons_low.to_vec(),
        coupons_high: coupons_high.to_vec(),
        average_returns_low: avg_low,
        average_returns_high: avg_high,
    });
    Ok(Projection {
        days_in_month,
        days_of_data: n,
        reference_month,
        latest_data: latest,
        average_yields: y,
        month_to_date_yields: mtd.map(round2),
        range,
        daily: month_rows,
        already_announced: announced_issue.is_some(),
        projected: announced_issue.unwrap_or(Issue {
            issue_month,
            issue_code: already.map(|l| l.issue_code.clone()),
            issue_date: Some(calc::first_business_day(
                issue_first.year(),
                issue_first.month(),
            )),
            announce_date: Some(calc::first_business_day(
                announce_month.year(),
                announce_month.month(),
            )),
            last_day_to_apply: None,
            average_returns: calc::ssb_average_returns(&coupons),
            coupons: coupons.to_vec(),
        }),
        latest_announced,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Historical {
        issue_code: String,
        yields: [f64; 4],
        coupons: [f64; 10],
    }

    fn history() -> Vec<Historical> {
        serde_json::from_str(include_str!("../tests/data/ssb_history.json")).unwrap()
    }

    /// Every issue from Oct 2015 to Dec 2026, from its reference month's average yields.
    #[test]
    fn backtest_matches_mas_history() {
        let hist = history();
        assert!(hist.len() >= 135);
        let (mut exact, mut total) = (0, 0);
        for h in &hist {
            let c = project_coupons(h.yields);
            for (p, a) in c.iter().zip(h.coupons) {
                assert!(
                    (p - a).abs() < 0.0101,
                    "{}: {c:?} vs {:?}",
                    h.issue_code,
                    h.coupons
                );
                exact += usize::from((p - a).abs() < 0.001);
                total += 1;
            }
        }
        assert!(exact as f64 / total as f64 >= 0.97, "{exact}/{total} exact");
    }

    #[test]
    fn reproduces_normal_and_adjusted_issues() {
        let hist = history();
        // GX26120A: upward curve, no adjustment. GX23080N, GX22120S: inverted curves where
        // the step-up adjustment (spec 4.5) flattens the early years.
        for code in ["GX26120A", "GX23080N", "GX22120S", "GX25070Z", "GX24100H"] {
            let h = hist.iter().find(|h| h.issue_code == code).unwrap();
            assert_eq!(project_coupons(h.yields), h.coupons, "{code}");
        }
    }

    #[test]
    fn par_curve_passes_through_benchmarks() {
        let y = [1.83, 1.91, 2.15, 2.38];
        let c = par_curve(y);
        for (t, v) in [(1, y[0]), (2, y[1]), (5, y[2]), (10, y[3])] {
            assert!((c[t - 1] - v).abs() < 1e-12);
        }
    }

    #[test]
    fn flat_curve_discounts_at_its_yield() {
        let df = curve_discount([3.0; 4]);
        for t in [0.25, 1.0, 2.5, 7.0, 9.75, 12.0] {
            assert!((df(t) - 1.03f64.powf(-t)).abs() < 1e-12, "{t}");
        }
    }

    #[test]
    fn estimate_narrows_to_month_to_date_at_month_end() {
        let mtd = [1.9, 2.0, 2.1, 2.3];
        let last = [2.0, 2.1, 2.2, 2.4];
        let sd = [0.02, 0.03, 0.035, 0.04];
        let done = estimate_month_average(mtd, last, 21, 21, sd);
        assert_eq!(done.center, mtd);
        assert_eq!(done.half_width, [0.0; 4]);

        let early = estimate_month_average(mtd, last, 3, 21, sd);
        let late = estimate_month_average(mtd, last, 18, 21, sd);
        // Remaining days start from the latest yield.
        assert!((early.center[3] - (3.0 * 2.3 + 18.0 * 2.4) / 21.0).abs() < 1e-12);
        assert!(early.half_width[3] > 3.0 * late.half_width[3]);
    }

    #[test]
    fn inverted_curve_keeps_step_up_and_10y_return() {
        let c = project_coupons([3.6, 3.4, 3.2, 3.3]);
        assert!(c.windows(2).all(|w| w[1] >= w[0]), "{c:?}");
        let avg = calc::ssb_average_returns(&c);
        assert!((avg[9] - 3.3).abs() < 0.03, "{avg:?}");
        // No holding period beats its SGS yield.
        let par = par_curve([3.6, 3.4, 3.2, 3.3]);
        assert!(avg.iter().zip(par).all(|(a, y)| *a <= y + 0.03), "{avg:?}");
    }
}

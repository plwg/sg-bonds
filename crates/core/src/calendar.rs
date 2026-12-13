//! Key dates for buying SGS issues: SSB application windows, T-bill auctions and SGS bond
//! auctions.
//!
//! MAS publishes an issue about a week before its auction (an SSB a month before its issue),
//! so only the next week or so is ever confirmed. Past that, the dates follow MAS's regular
//! cadence and are marked as expected:
//!
//! * 6-month T-bills: every other Thursday, continuing from the latest one.
//! * 1-year T-bills: in January, April, July and October, on the Thursday between two
//!   6-month auctions that falls on the 14th to 24th.
//! * SGS bonds: January to September, on the third-last business day of the month (MAS's
//!   yearly issuance calendar sets the exact date and sometimes adds one in October).
//! * SSBs: applications open on the first business day of the month before issue and close
//!   on its fourth-last business day.
//!
//! Business days skip weekends and fixed-date holidays only (see [`crate::calc`]), so an
//! expected date can be a day off around a moving holiday.

use jiff::ToSpan;
use jiff::civil::{Date, Weekday};
use serde::Serialize;

use crate::calc;
use crate::mas_data::{BillBondRow, MasData};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyKind {
    SsbOpen,
    SsbClose,
    TbillAuction,
    SgsAuction,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct KeyDate {
    pub date: Date,
    pub kind: KeyKind,
    pub title: String,
    pub issue_code: Option<String>,
    /// When the bought issue settles: the T-bill or bond's issue date, the SSB's issue date.
    pub issue_date: Option<Date>,
    /// The last day to apply through a bank (by 9pm): the business day before an auction,
    /// the closing day of an SSB. None for an SSB's opening.
    pub apply_by: Option<Date>,
    /// MAS has announced it; otherwise the date is expected from the usual cadence.
    pub confirmed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Calendar {
    pub today: Date,
    /// An SSB open for applications today, if any.
    pub ssb_open_now: Option<KeyDate>,
    /// Key dates from today on, soonest first.
    pub dates: Vec<KeyDate>,
}

fn prev_business_day(mut d: Date) -> Date {
    while !calc::is_business_day(d) {
        d = d.yesterday().expect("date in range");
    }
    d
}

/// The `n`th-last business day of a month (1 = the last).
fn nth_last_business_day(year: i16, month: i8, n: usize) -> Date {
    let first = Date::new(year, month, 1).expect("valid month");
    let mut d = first.last_of_month();
    let mut seen = 0;
    loop {
        if calc::is_business_day(d) {
            seen += 1;
            if seen == n {
                return d;
            }
        }
        d = d.yesterday().expect("date in range");
    }
}

fn months_from(d: Date) -> impl Iterator<Item = (i16, i8)> {
    let first = d.first_of_month();
    (0..).map(move |k| {
        let m = calc::add_months(first, k);
        (m.year(), m.month())
    })
}

fn tenor_label(t: f64) -> String {
    if t < 1.0 {
        format!("{}-month", (t * 12.0).round())
    } else {
        format!("{}-year", t.round())
    }
}

fn same_auction(a: &KeyDate, kind: KeyKind, title: &str, d: Date) -> bool {
    a.kind == kind && a.title == title && calc::days_between(a.date, d).abs() <= 4
}

/// The key dates from `today` to `today + days`.
pub fn build(mas: &MasData, today: Date, days: i64) -> Calendar {
    let end = today.checked_add(days.days()).expect("date in range");
    let in_window = |d: Date| d >= today && d <= end;
    let mut out: Vec<KeyDate> = Vec::new();

    // ---- confirmed T-bill and bond auctions
    let retail = |r: &&BillBondRow| {
        matches!(
            (r.bill_bond_ind.as_str(), r.product_type.as_str()),
            ("bill", "B" | "C") | ("bond", "N")
        )
    };
    for r in mas.bills_bonds.iter().filter(retail) {
        let Some(date) = r.auction_date.filter(|d| in_window(*d)) else {
            continue;
        };
        let bill = r.bill_bond_ind == "bill";
        let tenor = r.auction_tenor.map(tenor_label);
        let title = match (bill, tenor) {
            (true, Some(t)) => format!("{t} T-bill auction"),
            (true, None) => "T-bill auction".to_string(),
            (false, Some(t)) => format!("{t} SGS bond auction"),
            (false, None) => "SGS bond auction".to_string(),
        };
        out.push(KeyDate {
            date,
            kind: if bill {
                KeyKind::TbillAuction
            } else {
                KeyKind::SgsAuction
            },
            title,
            issue_code: Some(r.issue_code.clone()),
            issue_date: Some(r.issue_date),
            apply_by: None,
            confirmed: true,
        });
    }

    // ---- expected T-bill auctions, on the two-week grid of the latest 6-month auction
    let anchor = mas
        .bills_bonds
        .iter()
        .filter(|r| r.product_type == "B" && r.auction_tenor == Some(0.5))
        .filter_map(|r| r.auction_date)
        .max();
    if let Some(anchor) = anchor {
        // Move a holiday-shifted anchor (e.g. a Wednesday) back onto its Thursday.
        let mut slot = anchor;
        while slot.weekday() != Weekday::Thursday {
            slot = slot.tomorrow().expect("date in range");
        }
        let mut expected = Vec::new();
        while slot <= end {
            let off_week = slot.checked_add(7.days()).expect("date in range");
            for (date, title) in [
                (slot, "6-month T-bill auction"),
                (off_week, "1-year T-bill auction"),
            ] {
                let one_year_slot =
                    matches!(date.month(), 1 | 4 | 7 | 10) && (14..=24).contains(&date.day());
                if title.starts_with('1') && !one_year_slot {
                    continue;
                }
                let date = prev_business_day(date);
                if in_window(date) && date > anchor {
                    expected.push((date, title));
                }
            }
            slot = slot.checked_add(14.days()).expect("date in range");
        }
        for (date, title) in expected {
            if !out
                .iter()
                .any(|k| same_auction(k, KeyKind::TbillAuction, title, date))
            {
                out.push(KeyDate {
                    date,
                    kind: KeyKind::TbillAuction,
                    title: title.to_string(),
                    issue_code: None,
                    issue_date: None,
                    apply_by: None,
                    confirmed: false,
                });
            }
        }
    }

    // ---- expected SGS bond auctions: one a month, January to September
    for (y, m) in months_from(today) {
        if Date::new(y, m, 1).expect("valid month") > end {
            break;
        }
        if m > 9 {
            continue;
        }
        let announced = mas.bills_bonds.iter().any(|r| {
            r.bill_bond_ind == "bond"
                && r.product_type == "N"
                && r.auction_date
                    .is_some_and(|d| d.year() == y && d.month() == m)
        });
        let date = nth_last_business_day(y, m, 3);
        if !announced && in_window(date) {
            out.push(KeyDate {
                date,
                kind: KeyKind::SgsAuction,
                title: "SGS bond auction".to_string(),
                issue_code: None,
                issue_date: None,
                apply_by: None,
                confirmed: false,
            });
        }
    }

    // ---- SSB application windows
    let mut ssb_open_now = None;
    let mut announced_issue_months = Vec::new();
    for s in &mas.ssbs {
        announced_issue_months.push((s.issue_date.year(), s.issue_date.month()));
        let (Some(open), Some(close)) = (s.ann_date, s.last_day_to_apply) else {
            continue;
        };
        let issue = s.issue_date.strftime("%b %Y");
        let mk = |date, kind, verb: &str| KeyDate {
            date,
            kind,
            title: format!("SSB {issue} {verb}"),
            issue_code: Some(s.issue_code.clone()),
            issue_date: Some(s.issue_date),
            apply_by: None,
            confirmed: true,
        };
        if open <= today && today <= close {
            ssb_open_now = Some(KeyDate {
                apply_by: Some(close),
                ..mk(close, KeyKind::SsbClose, "closes")
            });
        }
        if in_window(open) {
            out.push(mk(open, KeyKind::SsbOpen, "opens"));
        }
        if in_window(close) {
            out.push(mk(close, KeyKind::SsbClose, "closes"));
        }
    }
    // Expected windows for the issues after the announced ones.
    for (y, m) in months_from(today) {
        let first = Date::new(y, m, 1).expect("valid month");
        if first > end {
            break;
        }
        let issue_month = calc::add_months(first, 1);
        if announced_issue_months.contains(&(issue_month.year(), issue_month.month())) {
            continue;
        }
        let issue = calc::first_business_day(issue_month.year(), issue_month.month());
        let label = issue_month.strftime("%b %Y");
        for (date, kind, verb) in [
            (calc::first_business_day(y, m), KeyKind::SsbOpen, "opens"),
            (nth_last_business_day(y, m, 4), KeyKind::SsbClose, "closes"),
        ] {
            if in_window(date) {
                out.push(KeyDate {
                    date,
                    kind,
                    title: format!("SSB {label} {verb}"),
                    issue_code: None,
                    issue_date: Some(issue),
                    apply_by: None,
                    confirmed: false,
                });
            }
        }
    }

    for k in &mut out {
        k.apply_by = match k.kind {
            KeyKind::SsbOpen => None,
            KeyKind::SsbClose => Some(k.date),
            KeyKind::TbillAuction | KeyKind::SgsAuction => Some(prev_business_day(
                k.date.yesterday().expect("date in range"),
            )),
        };
    }
    out.sort_by(|a, b| (a.date, &a.title).cmp(&(b.date, &b.title)));
    Calendar {
        today,
        ssb_open_now,
        dates: out,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mas_data::SsbRow;

    fn d(s: &str) -> Date {
        s.parse().unwrap()
    }

    fn bill(code: &str, auction: &str, issue: &str, tenor: f64) -> BillBondRow {
        row(code, "B", "bill", auction, issue, tenor)
    }

    fn row(code: &str, pt: &str, ind: &str, auction: &str, issue: &str, tenor: f64) -> BillBondRow {
        BillBondRow {
            issue_code: code.into(),
            product_type: pt.into(),
            bill_bond_ind: ind.into(),
            issue_no: Some("1".into()),
            issue_date: d(issue),
            first_issue_date: None,
            auction_date: Some(d(auction)),
            maturity_date: None,
            auction_tenor: Some(tenor),
            rate: None,
            cutoff_yield: None,
            cutoff_price: None,
        }
    }

    /// MAS's data as of 13 Dec 2026.
    fn dec_2026() -> MasData {
        MasData {
            bills_bonds: vec![
                bill("BS26125F", "2026-12-17", "2026-12-22", 0.5),
                bill("BS26124E", "2026-12-03", "2026-12-08", 0.5),
                bill("BY26103X", "2026-10-15", "2026-10-20", 1.0),
                row("N526100H", "N", "bond", "2026-10-28", "2026-11-02", 5.0),
                row("MD26149S", "M", "bill", "2026-12-18", "2026-12-21", 4.0),
            ],
            ssbs: vec![SsbRow {
                issue_code: "GX27010V".into(),
                issue_date: d("2027-01-04"),
                maturity_date: d("2037-01-01"),
                ann_date: Some(d("2026-12-01")),
                last_day_to_apply: Some(d("2026-12-28")),
            }],
            ..Default::default()
        }
    }

    fn summary(c: &Calendar) -> Vec<(String, String, bool)> {
        c.dates
            .iter()
            .map(|k| (k.date.to_string(), k.title.clone(), k.confirmed))
            .collect()
    }

    #[test]
    fn next_two_months_from_mas_and_cadence() {
        let c = build(&dec_2026(), d("2026-12-13"), 60);
        let s = |a: &str, b: &str, c: bool| (a.to_string(), b.to_string(), c);
        assert_eq!(
            summary(&c),
            vec![
                s("2026-12-17", "6-month T-bill auction", true),
                s("2026-12-28", "SSB Jan 2027 closes", true),
                s("2026-12-31", "6-month T-bill auction", false),
                s("2027-01-04", "SSB Feb 2027 opens", false),
                s("2027-01-14", "6-month T-bill auction", false),
                s("2027-01-21", "1-year T-bill auction", false),
                s("2027-01-26", "SSB Feb 2027 closes", false),
                s("2027-01-27", "SGS bond auction", false),
                s("2027-01-28", "6-month T-bill auction", false),
                s("2027-02-01", "SSB Mar 2027 opens", false),
                s("2027-02-11", "6-month T-bill auction", false),
            ]
        );
        let open = c.ssb_open_now.unwrap();
        assert_eq!(open.issue_code.as_deref(), Some("GX27010V"));
        assert_eq!(open.date, d("2026-12-28"));
        assert_eq!(open.apply_by, Some(d("2026-12-28")));
        // Apply by the business day before an auction.
        assert_eq!(c.dates[2].apply_by, Some(d("2026-12-30")));
        assert_eq!(c.dates[4].apply_by, Some(d("2027-01-13")));
    }

    #[test]
    fn cadence_matches_mas_history() {
        // From the 6-month auction of 18 Dec 2025, MAS held the next ones on 31 Dec
        // (a Wednesday, before New Year's Day), 15 Jan and 29 Jan, the 1-year on 22 Jan and
        // the SGS bond auction on 28 Jan; the Feb 2026 SSB closed on 27 Jan.
        let mas = MasData {
            bills_bonds: vec![bill("BS25125Z", "2025-12-18", "2025-12-23", 0.5)],
            ..Default::default()
        };
        let c = build(&mas, d("2025-12-19"), 45);
        let s = summary(&c);
        let has = |date: &str, title: &str| s.iter().any(|(a, b, _)| a == date && b == title);
        assert!(has("2025-12-31", "6-month T-bill auction"));
        assert!(has("2026-01-15", "6-month T-bill auction"));
        assert!(has("2026-01-22", "1-year T-bill auction"));
        assert!(has("2026-01-28", "SGS bond auction"));
        assert!(has("2026-01-29", "6-month T-bill auction"));
        assert!(has("2026-01-27", "SSB Feb 2026 closes"));
    }
}

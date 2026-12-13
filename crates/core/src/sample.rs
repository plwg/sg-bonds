//! A sample portfolio for visitors to look around with before entering their own holdings.
//!
//! It is picked from the latest MAS data rather than fixed, so it never goes stale: recent
//! 6-month and 1-year T-bills, an older and a recent Savings Bond, and a 10-year SGS bond bought
//! at its latest auction. An issue the data doesn't have is left out.

use jiff::ToSpan;
use jiff::civil::Date;
use uuid::Uuid;

use crate::mas::{self, Lookup};
use crate::mas_data::{BillBondRow, MasData};
use crate::model::{Funding, Holding, HoldingInput, Terms};

/// Latest auction of a T-bill or SGS bond of this tenor that has settled and not yet matured.
fn latest_auction<'a>(
    mas: &'a MasData,
    today: Date,
    ind: &str,
    tenor: f64,
    priced: impl Fn(&BillBondRow) -> bool,
) -> Option<&'a BillBondRow> {
    mas.bills_bonds
        .iter()
        .filter(|r| {
            r.bill_bond_ind == ind
                && (ind != "bill" || r.product_type == "B")
                && r.auction_tenor == Some(tenor)
                && r.issue_date <= today
                && r.maturity_date.is_some_and(|m| m > today)
                && priced(r)
        })
        .max_by_key(|r| r.issue_date)
}

fn lookup(mas: &MasData, code: &str) -> Option<Lookup> {
    mas::lookup(mas, code).ok().flatten()
}

fn tbill(
    mas: &MasData,
    today: Date,
    tenor: f64,
    face: f64,
    funding: Funding,
) -> Option<HoldingInput> {
    let row = latest_auction(mas, today, "bill", tenor, |r| {
        r.cutoff_yield.is_some_and(|y| y > 0.0)
    })?;
    Some(HoldingInput {
        issue_code: row.issue_code.clone(),
        note: String::new(),
        face_value: face,
        issue_date: row.issue_date,
        maturity_date: row.maturity_date?,
        purchase_date: None,
        funding,
        terms: Terms::Tbill {
            cutoff_yield: row.cutoff_yield?,
        },
    })
}

/// The latest Savings Bond issued on or before `by`, with its rates.
fn ssb(mas: &MasData, by: Date, face: f64, note: &str) -> Option<HoldingInput> {
    let row = mas
        .ssbs
        .iter()
        .filter(|r| r.issue_date <= by && mas.ssb_coupons(&r.issue_code).is_some())
        .max_by_key(|r| r.issue_date)?;
    Some(HoldingInput {
        issue_code: row.issue_code.clone(),
        note: note.into(),
        face_value: face,
        issue_date: row.issue_date,
        maturity_date: row.maturity_date,
        purchase_date: None,
        funding: Funding::Cash,
        terms: Terms::Ssb {
            rates: mas.ssb_coupons(&row.issue_code)?,
        },
    })
}

/// A 10-year SGS bond bought at its latest auction (often a reopening of an older issue).
fn sgs(mas: &MasData, today: Date, face: f64, funding: Funding) -> Option<HoldingInput> {
    let row = latest_auction(mas, today, "bond", 10.0, |r| {
        r.cutoff_price.is_some_and(|p| p > 0.0)
    })?;
    let l = lookup(mas, &row.issue_code)?;
    Some(HoldingInput {
        issue_code: l.issue_code,
        note: String::new(),
        face_value: face,
        issue_date: l.issue_date,
        maturity_date: l.maturity_date,
        purchase_date: (row.issue_date != l.issue_date).then_some(row.issue_date),
        funding,
        terms: Terms::Sgs {
            coupon_rate: l.coupon_rate?,
            price: row.cutoff_price?,
            market_price: None,
        },
    })
}

/// The sample holdings as of `today`, with fixed ids so they're the same on every load.
pub fn portfolio(mas: &MasData, today: Date) -> Vec<Holding> {
    let older = today.saturating_sub(30.months());
    [
        tbill(mas, today, 0.5, 30_000.0, Funding::Cash),
        tbill(mas, today, 1.0, 20_000.0, Funding::Srs),
        ssb(mas, older, 40_000.0, "Bought a couple of years ago"),
        ssb(mas, today, 10_000.0, "Latest issue"),
        sgs(mas, today, 25_000.0, Funding::CpfOa),
    ]
    .into_iter()
    .enumerate()
    .filter_map(|(i, input)| {
        let input = input.filter(|h| h.validate().is_ok())?;
        Some(Holding {
            id: Uuid::from_u128(0x5a4d_0000_0000_4000_8000_0000_0000_0000 + i as u128 + 1),
            input,
            redemptions: Vec::new(),
        })
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mas_data::{SsbRates, SsbRow};
    use crate::model::Kind;

    fn d(s: &str) -> Date {
        s.parse().unwrap()
    }

    #[allow(clippy::too_many_arguments)]
    fn row(
        code: &str,
        ind: &str,
        no: &str,
        issue: &str,
        maturity: &str,
        tenor: f64,
        rate: f64,
        cutoff_yield: f64,
        cutoff_price: f64,
    ) -> BillBondRow {
        BillBondRow {
            issue_code: code.into(),
            product_type: if ind == "bill" { "B" } else { "N" }.into(),
            bill_bond_ind: ind.into(),
            issue_no: Some(no.into()),
            issue_date: d(issue),
            first_issue_date: Some(d(issue)),
            auction_date: None,
            maturity_date: Some(d(maturity)),
            auction_tenor: Some(tenor),
            rate: Some(rate),
            cutoff_yield: Some(cutoff_yield),
            cutoff_price: Some(cutoff_price),
        }
    }

    fn ssb_issue(code: &str, issue: &str, maturity: &str) -> (SsbRow, SsbRates) {
        (
            SsbRow {
                issue_code: code.into(),
                issue_date: d(issue),
                maturity_date: d(maturity),
                ann_date: None,
                last_day_to_apply: None,
            },
            SsbRates {
                issue_code: code.into(),
                coupons: vec![2.5, 2.6, 2.7, 2.8, 2.9, 3.0, 3.0, 3.0, 3.1, 3.2],
            },
        )
    }

    /// MAS's data as of 13 Dec 2026, cut down.
    fn mas() -> MasData {
        let ssbs = [
            ssb_issue("GX24050A", "2024-05-01", "2034-05-01"),
            ssb_issue("GX24060B", "2024-06-03", "2034-06-01"),
            ssb_issue("GX26120A", "2026-12-01", "2036-12-01"),
            ssb_issue("GX27010V", "2027-01-04", "2037-01-01"),
        ];
        MasData {
            bills_bonds: vec![
                row(
                    "BS26124E",
                    "bill",
                    "1",
                    "2026-12-08",
                    "2027-06-08",
                    0.5,
                    0.0,
                    2.09,
                    98.958,
                ),
                // Not auctioned yet: MAS reports zeros.
                row(
                    "BS26125F",
                    "bill",
                    "1",
                    "2026-12-22",
                    "2027-06-22",
                    0.5,
                    0.0,
                    0.0,
                    0.0,
                ),
                row(
                    "BY26103X",
                    "bill",
                    "1",
                    "2026-10-20",
                    "2027-10-19",
                    1.0,
                    0.0,
                    1.92,
                    98.085,
                ),
                row(
                    "NZ16100X",
                    "bond",
                    "1",
                    "2016-08-01",
                    "2036-08-01",
                    20.0,
                    2.25,
                    2.4,
                    98.0,
                ),
                row(
                    "NZ16100X",
                    "bond",
                    "9",
                    "2026-09-01",
                    "2036-08-01",
                    10.0,
                    2.25,
                    2.3,
                    99.748,
                ),
                row(
                    "N526100H",
                    "bond",
                    "1",
                    "2026-11-02",
                    "2031-11-01",
                    5.0,
                    2.0,
                    2.09,
                    99.575,
                ),
            ],
            ssbs: ssbs.iter().map(|s| s.0.clone()).collect(),
            ssb_rates: ssbs.iter().map(|s| s.1.clone()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn picks_recent_issues_of_each_kind() {
        let p = portfolio(&mas(), d("2026-12-13"));
        let got: Vec<_> = p
            .iter()
            .map(|h| (h.input.kind(), h.input.issue_code.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                (Kind::Tbill, "BS26124E"),
                (Kind::Tbill, "BY26103X"),
                (Kind::Ssb, "GX24060B"),
                (Kind::Ssb, "GX26120A"),
                (Kind::Sgs, "NZ16100X"),
            ]
        );
        let sgs = &p[4].input;
        assert_eq!(sgs.issue_date, d("2016-08-01"));
        assert_eq!(sgs.purchase_date, Some(d("2026-09-01")));
        assert_eq!(
            sgs.terms,
            Terms::Sgs {
                coupon_rate: 2.25,
                price: 99.748,
                market_price: None
            }
        );
        // Stable ids, all different.
        assert_eq!(p, portfolio(&mas(), d("2026-12-13")));
        let mut ids: Vec<_> = p.iter().map(|h| h.id).collect();
        ids.dedup();
        assert_eq!(ids.len(), 5);
    }

    #[test]
    fn leaves_out_what_the_data_lacks() {
        assert!(portfolio(&MasData::default(), d("2026-12-13")).is_empty());
    }
}

//! Look up an issue in the MAS data by its code, to prefill a new holding.

use jiff::civil::Date;
use serde::Serialize;

use crate::mas_data::{BillBondRow, MasData};
use crate::model::Kind;

/// One auction of an SGS bond (the first issue, or a reopening).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Tranche {
    pub issue_date: Date,
    pub auction_date: Option<Date>,
    pub cutoff_yield: Option<f64>,
    pub cutoff_price: Option<f64>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Lookup {
    pub kind: Kind,
    pub issue_code: String,
    pub issue_date: Date,
    pub maturity_date: Date,
    /// T-bill: auction cut-off yield. `None` until the auction has happened.
    pub cutoff_yield: Option<f64>,
    /// SGS bond: annual coupon rate.
    pub coupon_rate: Option<f64>,
    /// SGS bond: every auction of this code, oldest first.
    pub tranches: Vec<Tranche>,
    /// SSB: the ten yearly step-up rates.
    pub rates: Option<Vec<f64>>,
}

/// MAS reports zero for figures of an auction that hasn't happened yet.
fn known(x: Option<f64>) -> Option<f64> {
    x.filter(|v| *v > 0.0)
}

pub fn lookup(mas: &MasData, code: &str) -> Result<Option<Lookup>, String> {
    let code = code.trim().to_uppercase();
    if code.is_empty() || !code.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Ok(None);
    }
    if code.starts_with("GX") {
        let Some(row) = mas.ssbs.iter().find(|r| r.issue_code == code) else {
            return Ok(None);
        };
        return Ok(Some(Lookup {
            kind: Kind::Ssb,
            issue_code: code.clone(),
            issue_date: row.issue_date,
            maturity_date: row.maturity_date,
            cutoff_yield: None,
            coupon_rate: None,
            tranches: Vec::new(),
            rates: mas.ssb_coupons(&code),
        }));
    }

    let mut rows: Vec<&BillBondRow> = mas
        .bills_bonds
        .iter()
        .filter(|r| r.issue_code == code)
        .collect();
    rows.sort_by_key(|r| r.issue_date);
    let Some(first) = rows.first() else {
        return Ok(None);
    };
    let Some(maturity) = rows.iter().find_map(|r| r.maturity_date) else {
        return Ok(None);
    };
    match (first.bill_bond_ind.as_str(), first.product_type.as_str()) {
        // B: T-bills, C: cash management bills. MAS Bills (M, F) aren't sold to individuals.
        ("bill", "B" | "C") => Ok(Some(Lookup {
            kind: Kind::Tbill,
            issue_code: code,
            issue_date: first.issue_date,
            maturity_date: maturity,
            cutoff_yield: known(first.cutoff_yield),
            coupon_rate: None,
            tranches: Vec::new(),
            rates: None,
        })),
        ("bond", _) => {
            let original = rows
                .iter()
                .find(|r| r.issue_no.as_deref() == Some("1"))
                .copied()
                .unwrap_or(first);
            Ok(Some(Lookup {
                kind: Kind::Sgs,
                issue_code: code,
                issue_date: original.first_issue_date.unwrap_or(original.issue_date),
                maturity_date: maturity,
                cutoff_yield: None,
                coupon_rate: rows.iter().find_map(|r| r.rate),
                tranches: rows
                    .iter()
                    .map(|r| Tranche {
                        issue_date: r.issue_date,
                        auction_date: r.auction_date,
                        cutoff_yield: known(r.cutoff_yield),
                        cutoff_price: known(r.cutoff_price),
                    })
                    .collect(),
                rates: None,
            }))
        }
        _ => Err(format!(
            "{code} is a MAS Bill, which isn't sold to individual investors"
        )),
    }
}

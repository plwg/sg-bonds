//! The MAS data everything else is computed from, as the `fetch` tool saves it.
//!
//! The site has no server: a scheduled job fetches MAS's bonds-and-bills API into one JSON
//! file of these records, and the page computes projections, look-ups and the calendar from it.

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

/// One auction of a T-bill or an SGS bond (a first issue or a reopening).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BillBondRow {
    pub issue_code: String,
    /// B: T-bill, C: cash management bill, N: SGS bond (MAS Bills, M and F, are left out).
    pub product_type: String,
    /// "bill" or "bond".
    pub bill_bond_ind: String,
    #[serde(default)]
    pub issue_no: Option<String>,
    pub issue_date: Date,
    #[serde(default)]
    pub first_issue_date: Option<Date>,
    #[serde(default)]
    pub auction_date: Option<Date>,
    #[serde(default)]
    pub maturity_date: Option<Date>,
    /// Years.
    #[serde(default)]
    pub auction_tenor: Option<f64>,
    /// SGS bond coupon, % p.a.
    #[serde(default)]
    pub rate: Option<f64>,
    /// Zero until the auction has happened.
    #[serde(default)]
    pub cutoff_yield: Option<f64>,
    #[serde(default)]
    pub cutoff_price: Option<f64>,
}

/// One Savings Bond issue.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SsbRow {
    pub issue_code: String,
    pub issue_date: Date,
    pub maturity_date: Date,
    /// Applications open.
    #[serde(default)]
    pub ann_date: Option<Date>,
    #[serde(default)]
    pub last_day_to_apply: Option<Date>,
}

/// A Savings Bond's ten yearly step-up rates, % p.a.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SsbRates {
    pub issue_code: String,
    pub coupons: Vec<f64>,
}

/// One day's 1, 2, 5 and 10-year SGS benchmark yields, % p.a.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DailyYields {
    pub date: Date,
    pub y1: f64,
    pub y2: f64,
    pub y5: f64,
    pub y10: f64,
}

/// One SGS benchmark on a day: its nominal tenor, yield and (for bonds) clean price.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Benchmark {
    /// Years, as MAS labels it (1 is the 1-year T-bill). The bond behind it usually has less
    /// time left: the "50-year" benchmark was issued in 2022.
    pub tenor: u32,
    /// % p.a.
    pub yield_pct: f64,
    /// Clean price per 100; none for the T-bill.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price: Option<f64>,
}

/// Every benchmark MAS quoted on the latest day, 1 to 50 years.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Benchmarks {
    pub date: Date,
    pub points: Vec<Benchmark>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MasData {
    /// When the data was fetched (RFC 3339).
    #[serde(default)]
    pub fetched_at: String,
    /// Every auction of T-bills and SGS bonds.
    pub bills_bonds: Vec<BillBondRow>,
    pub ssbs: Vec<SsbRow>,
    pub ssb_rates: Vec<SsbRates>,
    /// Recent daily benchmark yields, oldest first.
    pub daily: Vec<DailyYields>,
    /// The latest day's full set of benchmarks, out to 50 years (absent in older data).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub benchmarks: Option<Benchmarks>,
}

impl MasData {
    pub fn ssb_coupons(&self, code: &str) -> Option<Vec<f64>> {
        self.ssb_rates
            .iter()
            .find(|r| r.issue_code == code && r.coupons.len() == 10)
            .map(|r| r.coupons.clone())
    }
}

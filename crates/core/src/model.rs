//! Domain types for Singapore Government Securities holdings.

use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Maximum SSB holdings per individual (S$200,000 since Jan 2023).
pub const SSB_INDIVIDUAL_LIMIT: f64 = 200_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Tbill,
    Ssb,
    Sgs,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Tbill, Kind::Ssb, Kind::Sgs];

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Tbill => "tbill",
            Kind::Ssb => "ssb",
            Kind::Sgs => "sgs",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Funding {
    Cash,
    Srs,
    CpfOa,
}

impl Funding {
    pub const ALL: [Funding; 3] = [Funding::Cash, Funding::Srs, Funding::CpfOa];

    pub fn as_str(self) -> &'static str {
        match self {
            Funding::Cash => "cash",
            Funding::Srs => "srs",
            Funding::CpfOa => "cpf_oa",
        }
    }
}

/// Instrument-specific terms, tagged by `kind`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Terms {
    /// Treasury bill: discount instrument bought at the auction cut-off yield (% p.a.).
    Tbill { cutoff_yield: f64 },
    /// Savings Bond: ten step-up yearly coupon rates (% p.a.), paid semi-annually.
    Ssb { rates: Vec<f64> },
    /// SGS bond: fixed coupon (% p.a.) paid semi-annually, bought at a clean price per 100.
    Sgs {
        coupon_rate: f64,
        price: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        market_price: Option<f64>,
    },
}

impl Terms {
    pub fn kind(&self) -> Kind {
        match self {
            Terms::Tbill { .. } => Kind::Tbill,
            Terms::Ssb { .. } => Kind::Ssb,
            Terms::Sgs { .. } => Kind::Sgs,
        }
    }
}

/// What the user submits when creating or editing a holding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HoldingInput {
    pub issue_code: String,
    #[serde(default)]
    pub note: String,
    pub face_value: f64,
    pub issue_date: Date,
    pub maturity_date: Date,
    /// Settlement date of the purchase. Defaults to the issue date (bought at auction).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purchase_date: Option<Date>,
    pub funding: Funding,
    #[serde(flatten)]
    pub terms: Terms,
}

impl HoldingInput {
    pub fn kind(&self) -> Kind {
        self.terms.kind()
    }

    pub fn settle_date(&self) -> Date {
        self.purchase_date.unwrap_or(self.issue_date)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.issue_code.trim().is_empty() {
            return Err("issue code is required".into());
        }
        if !(self.face_value.is_finite() && self.face_value > 0.0) {
            return Err("face value must be positive".into());
        }
        if self.maturity_date <= self.issue_date {
            return Err("maturity date must be after issue date".into());
        }
        let settle = self.settle_date();
        if settle < self.issue_date || settle >= self.maturity_date {
            return Err("purchase date must be between issue and maturity".into());
        }
        let multiple = |m: f64| (self.face_value / m).fract().abs() < 1e-9;
        match &self.terms {
            Terms::Tbill { cutoff_yield } => {
                if !multiple(1000.0) {
                    return Err("T-bill amounts are in multiples of $1,000".into());
                }
                if !(0.0..50.0).contains(cutoff_yield) {
                    return Err("cut-off yield must be between 0% and 50%".into());
                }
            }
            Terms::Ssb { rates } => {
                if !multiple(500.0) {
                    return Err("SSB amounts are in multiples of $500".into());
                }
                if self.funding == Funding::CpfOa {
                    return Err("SSB cannot be bought with CPF OA (cash or SRS only)".into());
                }
                if rates.len() != 10 {
                    return Err("SSB needs exactly 10 yearly step-up rates".into());
                }
                if rates.iter().any(|r| !(0.0..50.0).contains(r)) {
                    return Err("SSB rates must be between 0% and 50%".into());
                }
            }
            Terms::Sgs {
                coupon_rate,
                price,
                market_price,
            } => {
                if !multiple(1000.0) {
                    return Err("SGS bond amounts are in multiples of $1,000".into());
                }
                if !(0.0..50.0).contains(coupon_rate) {
                    return Err("coupon rate must be between 0% and 50%".into());
                }
                let ok_price = |p: f64| p.is_finite() && p > 0.0 && p < 1000.0;
                if !ok_price(*price) || market_price.is_some_and(|p| !ok_price(p)) {
                    return Err("prices are quoted per $100 face value".into());
                }
            }
        }
        Ok(())
    }
}

/// Early redemption of (part of) a Savings Bond at par, or a sale of a T-bill or SGS bond
/// on the secondary market.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Redemption {
    pub id: Uuid,
    /// Date the money is received (settlement date for a sale).
    pub date: Date,
    /// Face value redeemed or sold.
    pub amount: f64,
    /// Sale price per $100 face (clean, for SGS bonds). `None` for SSB redemptions at par.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RedemptionInput {
    pub date: Date,
    pub amount: f64,
    #[serde(default)]
    pub price: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Holding {
    pub id: Uuid,
    #[serde(flatten)]
    pub input: HoldingInput,
    #[serde(default)]
    pub redemptions: Vec<Redemption>,
}

impl Holding {
    /// A holding with a nil id, for working out what-ifs. Saved holdings get an id from the page.
    pub fn new(input: HoldingInput) -> Self {
        Self {
            id: Uuid::nil(),
            input,
            redemptions: Vec::new(),
        }
    }

    pub fn redeemed_by(&self, date: Date) -> f64 {
        self.redemptions
            .iter()
            .filter(|r| r.date <= date)
            .map(|r| r.amount)
            .sum()
    }

    /// Face value sold or redeemed strictly before `date`.
    pub fn sold_before(&self, date: Date) -> f64 {
        self.redemptions
            .iter()
            .filter(|r| r.date < date)
            .map(|r| r.amount)
            .sum()
    }

    pub fn validate_redemption(&self, r: &RedemptionInput) -> Result<(), String> {
        let ssb = self.input.kind() == Kind::Ssb;
        let lot = if ssb { 500.0 } else { 1000.0 };
        if ssb && r.price.is_some() {
            return Err("Savings Bonds are redeemed at par, not sold at a price".into());
        }
        if !ssb && !r.price.is_some_and(|p| p > 0.0 && p.is_finite()) {
            return Err("a sale needs a price per $100 face".into());
        }
        if !(r.amount > 0.0 && (r.amount / lot).fract().abs() < 1e-9) {
            return Err(format!("amount must be a positive multiple of ${lot:.0}"));
        }
        if r.date <= self.input.settle_date() || r.date >= self.input.maturity_date {
            return Err(format!(
                "{} date must be after purchase and before maturity",
                if ssb { "redemption" } else { "sale" }
            ));
        }
        let already: f64 = self.redemptions.iter().map(|x| x.amount).sum();
        if already + r.amount > self.input.face_value + 1e-9 {
            return Err(format!(
                "cannot redeem more than the remaining ${:.0}",
                self.input.face_value - already
            ));
        }
        Ok(())
    }
}

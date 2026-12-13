//! Fetch MAS's bonds-and-bills data into the one JSON file the site computes from.
//!
//! `sgbonds-fetch <out.json>`. The scheduled GitHub Action runs this before each deploy. It
//! exits with an error, writing nothing, if MAS fails or returns too little, so a MAS outage
//! leaves the last good data live.

use std::collections::BTreeMap;
use std::process::ExitCode;

use jiff::civil::Date;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use sgbonds_core::mas_data::{
    Benchmark, Benchmarks, BillBondRow, DailyYields, MasData, SsbRates, SsbRow,
};
use sgbonds_core::ssb_projection;

const MAS_BASE: &str = "https://eservices.mas.gov.sg/statistics/api/v1/bondsandbills/m";

#[derive(Deserialize)]
struct Envelope<T> {
    result: Records<T>,
}

#[derive(Deserialize)]
struct Records<T> {
    records: Vec<T>,
}

#[derive(Deserialize)]
struct DailyRow {
    end_of_period: Date,
    product_type: String,
    bid_1y_tbill_yield: Option<f64>,
    bid_2y_bond_yield: Option<f64>,
    bid_5y_bond_yield: Option<f64>,
    bid_10y_bond_yield: Option<f64>,
    bid_2y_bond_price: Option<f64>,
    bid_5y_bond_price: Option<f64>,
    bid_10y_bond_price: Option<f64>,
    bid_15y_bond_yield: Option<f64>,
    bid_15y_bond_price: Option<f64>,
    bid_20y_bond_yield: Option<f64>,
    bid_20y_bond_price: Option<f64>,
    bid_30y_bond_yield: Option<f64>,
    bid_30y_bond_price: Option<f64>,
    bid_50y_bond_yield: Option<f64>,
    bid_50y_bond_price: Option<f64>,
}

impl DailyRow {
    /// Every benchmark quoted on this day; one MAS left blank is left out.
    fn benchmarks(&self) -> Vec<Benchmark> {
        [
            (1, self.bid_1y_tbill_yield, None),
            (2, self.bid_2y_bond_yield, self.bid_2y_bond_price),
            (5, self.bid_5y_bond_yield, self.bid_5y_bond_price),
            (10, self.bid_10y_bond_yield, self.bid_10y_bond_price),
            (15, self.bid_15y_bond_yield, self.bid_15y_bond_price),
            (20, self.bid_20y_bond_yield, self.bid_20y_bond_price),
            (30, self.bid_30y_bond_yield, self.bid_30y_bond_price),
            (50, self.bid_50y_bond_yield, self.bid_50y_bond_price),
        ]
        .into_iter()
        .filter_map(|(tenor, y, price)| {
            Some(Benchmark {
                tenor,
                yield_pct: y?,
                price,
            })
        })
        .collect()
    }
}

#[derive(Deserialize)]
struct SsbInterestRow {
    issue_code: String,
    #[serde(flatten)]
    fields: BTreeMap<String, serde_json::Value>,
}

fn fetch<T: DeserializeOwned>(endpoint: &str, sort: &str, rows: u32) -> Result<Vec<T>, String> {
    let url = format!("{MAS_BASE}/{endpoint}");
    let env: Envelope<T> = ureq::get(&url)
        .header("user-agent", "sg-bonds-site")
        .query("rows", rows.to_string())
        .query("sort", sort)
        .call()
        .map_err(|e| format!("MAS {endpoint}: {e}"))?
        .body_mut()
        .with_config()
        .limit(64 * 1024 * 1024)
        .read_json()
        .map_err(|e| format!("MAS {endpoint}: unexpected response ({e})"))?;
    Ok(env.result.records)
}

fn run(out: &str) -> Result<(), String> {
    // Every auction: MAS has about 4,000, and the API returns them in one page.
    let mut bills_bonds: Vec<BillBondRow> =
        fetch("listbondsandbills", "auction_date desc", 20_000)?;
    // MAS Bills (M) and floating-rate MAS Bills (F) aren't sold to individuals.
    bills_bonds.retain(|r| matches!(r.product_type.as_str(), "B" | "C" | "N"));
    bills_bonds
        .sort_by(|a, b| (a.auction_date, &a.issue_code).cmp(&(b.auction_date, &b.issue_code)));

    let mut ssbs: Vec<SsbRow> = fetch("listsavingbonds", "issue_date desc", 1_000)?;
    ssbs.sort_by_key(|r| r.issue_date);

    let ssb_rates: Vec<SsbRates> =
        fetch::<SsbInterestRow>("savingbondsinterest", "issue_code desc", 1_000)?
            .into_iter()
            .filter_map(|r| {
                let coupons: Option<Vec<f64>> = (1..=10)
                    .map(|i| {
                        r.fields
                            .get(&format!("year{i}_coupon"))
                            .and_then(serde_json::Value::as_f64)
                    })
                    .collect();
                Some(SsbRates {
                    issue_code: r.issue_code,
                    coupons: coupons?,
                })
            })
            .collect();

    // The same window of daily yields the original server used for the projection's band.
    let rows: Vec<DailyRow> =
        fetch::<DailyRow>("pricesandyields_chart", "end_of_period desc", 600)?
            .into_iter()
            .filter(|r| r.product_type == "B")
            .collect();
    // The NPV curve: the latest day with the 1 to 10-year yields, and whatever longer ones it has.
    let benchmarks = rows
        .iter()
        .filter(|r| r.bid_10y_bond_yield.is_some())
        .max_by_key(|r| r.end_of_period)
        .map(|r| Benchmarks {
            date: r.end_of_period,
            points: r.benchmarks(),
        });
    let mut daily: Vec<DailyYields> = rows
        .iter()
        .filter_map(|r| {
            Some(DailyYields {
                date: r.end_of_period,
                y1: r.bid_1y_tbill_yield?,
                y2: r.bid_2y_bond_yield?,
                y5: r.bid_5y_bond_yield?,
                y10: r.bid_10y_bond_yield?,
            })
        })
        .collect();
    daily.sort_by_key(|d| d.date);

    if bills_bonds.len() < 1_000 || ssbs.len() < 100 || ssb_rates.len() < 100 || daily.len() < 100 {
        return Err(format!(
            "MAS returned too little: {} auctions, {} SSBs, {} SSB rate sets, {} days of yields",
            bills_bonds.len(),
            ssbs.len(),
            ssb_rates.len(),
            daily.len()
        ));
    }

    let mas = MasData {
        fetched_at: jiff::Timestamp::now().to_string(),
        bills_bonds,
        ssbs,
        ssb_rates,
        daily,
        benchmarks,
    };
    // Make sure the page will be able to work from it.
    ssb_projection::project(&mas)?;

    let json = serde_json::to_string(&mas).map_err(|e| e.to_string())?;
    if let Some(dir) = std::path::Path::new(out)
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
    {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(out, &json).map_err(|e| format!("{out}: {e}"))?;
    eprintln!(
        "wrote {out}: {} auctions, {} SSBs, yields to {} ({} KB)",
        mas.bills_bonds.len(),
        mas.ssbs.len(),
        mas.daily
            .last()
            .map(|d| d.date.to_string())
            .unwrap_or_default(),
        json.len() / 1024
    );
    Ok(())
}

fn main() -> ExitCode {
    let Some(out) = std::env::args().nth(1) else {
        eprintln!("usage: sgbonds-fetch <out.json>");
        return ExitCode::from(2);
    };
    match run(&out) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

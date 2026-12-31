//! Fetch MAS's bonds-and-bills data into the one JSON file the site computes from.
//!
//! `sgbonds-fetch <out.json>`. The scheduled GitHub Action runs this before each deploy. It
//! exits with an error, writing nothing, if MAS fails or returns too little, so a MAS outage
//! leaves the last good data live.

use std::collections::BTreeMap;
use std::process::ExitCode;
use std::time::Duration;

use jiff::civil::Date;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use sgbonds_core::mas_data::{
    Benchmark, Benchmarks, BillBondRow, DailyYields, MasData, SsbRates, SsbRow,
};
use sgbonds_core::ssb_projection;

const MAS_BASE: &str = "https://eservices.mas.gov.sg/statistics/api/v1/bondsandbills/m";

/// How long to wait before each new try of a request that failed in a way that may pass.
const RETRY_WAITS: [Duration; 3] = [
    Duration::from_secs(2),
    Duration::from_secs(5),
    Duration::from_secs(15),
];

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

/// Whether a failed request is worth trying again: the connection broke or the server had a
/// fault, rather than MAS refusing the request or sending something unexpected.
fn is_transient(e: &ureq::Error) -> bool {
    use ureq::Error;
    match e {
        Error::StatusCode(code) => *code >= 500,
        // The connection broke partway through the body.
        Error::Json(e) => e.is_io(),
        Error::Io(_)
        | Error::Timeout(_)
        | Error::HostNotFound
        | Error::ConnectionFailed
        | Error::Protocol(_) => true,
        _ => false,
    }
}

/// Call `attempt` until it succeeds, fails for good, or `waits` runs out.
fn with_retry<T>(
    what: &str,
    waits: &[Duration],
    mut attempt: impl FnMut() -> Result<T, ureq::Error>,
) -> Result<T, String> {
    let mut waits = waits.iter();
    loop {
        let e = match attempt() {
            Ok(v) => return Ok(v),
            Err(e) => e,
        };
        match waits.next() {
            Some(wait) if is_transient(&e) => {
                eprintln!("{what}: {e}; trying again in {}s", wait.as_secs());
                std::thread::sleep(*wait);
            }
            _ => return Err(format!("{what}: {e}")),
        }
    }
}

fn fetch<T: DeserializeOwned>(endpoint: &str, sort: &str, rows: u32) -> Result<Vec<T>, String> {
    let url = format!("{MAS_BASE}/{endpoint}");
    let env: Envelope<T> = with_retry(&format!("MAS {endpoint}"), &RETRY_WAITS, || {
        ureq::get(&url)
            .header("user-agent", "sg-bonds-site")
            .query("rows", rows.to_string())
            .query("sort", sort)
            .call()?
            .body_mut()
            .with_config()
            .limit(64 * 1024 * 1024)
            .read_json()
    })?;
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Run `with_retry` with two retries against these outcomes; return its result and the
    /// number of tries it made.
    fn tries(outcomes: Vec<Result<u32, ureq::Error>>) -> (Result<u32, String>, usize) {
        let mut outcomes = outcomes.into_iter();
        let mut n = 0;
        let result = with_retry("test", &[Duration::ZERO; 2], || {
            n += 1;
            outcomes.next().expect("more tries than expected")
        });
        (result, n)
    }

    fn broken() -> ureq::Error {
        ureq::Error::Io(std::io::Error::other("received fatal alert: InternalError"))
    }

    #[test]
    fn retries_broken_connections_and_server_errors() {
        let (result, n) = tries(vec![
            Err(broken()),
            Err(ureq::Error::StatusCode(503)),
            Ok(7),
        ]);
        assert_eq!((result, n), (Ok(7), 3));
    }

    #[test]
    fn gives_up_when_the_waits_run_out() {
        let (result, n) = tries(vec![Err(broken()), Err(broken()), Err(broken())]);
        assert!(result.unwrap_err().contains("InternalError"));
        assert_eq!(n, 3);
    }

    #[test]
    fn does_not_retry_refusals_or_unexpected_data() {
        assert_eq!(tries(vec![Err(ureq::Error::StatusCode(404))]).1, 1);
        let bad_json = serde_json::from_str::<u32>("<html>").unwrap_err();
        assert_eq!(tries(vec![Err(ureq::Error::Json(bad_json))]).1, 1);
    }
}

//! Singapore Government Securities: pricing, portfolio views, the next SSB's projected rates
//! and the auction calendar, computed from a visitor's holdings and saved MAS data. No I/O:
//! the same code runs natively (tests, the `fetch` tool) and in the browser as WebAssembly.

pub mod calc;
pub mod calendar;
pub mod curve;
pub mod mas;
pub mod mas_data;
pub mod model;
pub mod portfolio;
pub mod sample;
pub mod service;
pub mod ssb_projection;

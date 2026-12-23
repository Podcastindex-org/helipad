use chrono::DateTime;
use reqwest::header::USER_AGENT;
use serde::Deserialize;
use std::collections::HashMap;

use crate::http::REQUEST_TIMEOUT;

#[derive(Debug, Deserialize, Clone)]
pub struct BtcPrices {
    pub bpi: HashMap<String, f64>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct BlockchainResponse {
    values: Vec<BlockchainDataPoint>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct BlockchainDataPoint {
    x: i64,  // timestamp
    y: f64,  // price value
}

pub async fn fetch_btc_prices(start_date: u64, end_date: u64) -> Result<Option<BtcPrices>, reqwest::Error> {
    if start_date > end_date {
        return Ok(None); // nothing can be in range
    }

    println!("** Fetching BTC prices from {} to {}", start_date, end_date);

    // Calculate time span in days
    let time_diff = end_date - start_date;
    let days = (time_diff / 86400) + 1; // Convert seconds to days and add 1 to include end date
    let timespan = format!("{}days", days);

    let app_version = env!("CARGO_PKG_VERSION");
    let client = reqwest::Client::new();

    // Use Blockchain.com's market price chart API
    let response = client.get("https://api.blockchain.info/charts/market-price")
        .timeout(REQUEST_TIMEOUT)
        .header(USER_AGENT, format!("Helipad/{}", app_version))
        .query(&[
            ("timespan", timespan.as_str()),
            ("format", "json")
        ])
        .send()
        .await?;

    let blockchain_data = response.json::<BlockchainResponse>().await?;

    println!("** Received {} data points from Blockchain.com", blockchain_data.values.len());

    // Convert Blockchain.com data to the format expected by the application
    let mut bpi = HashMap::new();

    for point in &blockchain_data.values {
        let timestamp = point.x;

        // Only include points within our requested range
        if timestamp >= start_date as i64 && timestamp <= end_date as i64 {
            if let Some(dt) = DateTime::from_timestamp(timestamp, 0) {
                let date = dt.format("%Y-%m-%d").to_string();
                bpi.insert(date, point.y);
            }
        }
    }

    if bpi.is_empty() {
        println!("** No BTC price data found in the requested date range");
        return Ok(None);
    }

    println!("** Processed {} daily price points", bpi.len());
    Ok(Some(BtcPrices { bpi }))
}

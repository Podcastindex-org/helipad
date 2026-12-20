use chrono::{DateTime, Utc};
use crate::btc_price::{fetch_btc_prices, BtcPrices};
use dbif::{ActionType, BoostFilters, BoostRecord};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::error::Error;

//Columns shared by both exports. They differ in the columns before these.
const COMMON_COLUMNS: &str = "time,timezone,value_sat,value_sat_total,value_msat,value_msat_total,action,action_name,sender,app,message,podcast,episode,remote_podcast,remote_episode,custom_key,custom_value,memo";

//What to include in a report
#[derive(Debug, Default, Deserialize, Clone)]
pub struct ReportOptions {
    list_boosts: Option<bool>,
    list_streams: Option<bool>,
    list_auto: Option<bool>,
    list_sent: Option<bool>,
    list_invoices: Option<bool>,
    podcast: String,
    start_date: Option<u64>,
    end_date: Option<u64>,
    include_usd: Option<bool>,
}

#[derive(Debug)]
pub enum ReportError {
    BtcPrices(reqwest::Error),
    Boosts(Box<dyn Error>),
}

impl ReportOptions {
    //The lists to read and the filters to apply to them
    fn lists_and_filters(&self) -> (BTreeSet<&'static str>, BoostFilters) {
        let mut lists = BTreeSet::new(); //sorted, so the lists always come out in the same order
        let mut filters = BoostFilters::new();

        if self.list_boosts.is_some() {
            lists.insert("boost");
            filters.actions.push(ActionType::Boost);
        }

        if self.list_auto.is_some() {
            lists.insert("boost");
            filters.actions.push(ActionType::Auto);
        }

        if self.list_streams.is_some() {
            lists.insert("stream");
            filters.actions.push(ActionType::Stream);
        }

        if self.list_sent.is_some() {
            lists.insert("sent");
        }

        if self.list_invoices.is_some() {
            lists.insert("boost");
            filters.actions.push(ActionType::Invoice);
        }

        if !self.podcast.is_empty() {
            filters.podcast = Some(self.podcast.clone());
        }

        filters.start_date = self.start_date;
        filters.end_date = self.end_date;

        (lists, filters)
    }
}

//Build the csv for a report
pub async fn generate_report(db_filepath: &str, options: &ReportOptions) -> Result<String, ReportError> {
    let (lists, filters) = options.lists_and_filters();

    let btc_prices = match (options.include_usd, options.start_date, options.end_date) {
        (Some(_), Some(start), Some(end)) => fetch_btc_prices(start, end).await.map_err(ReportError::BtcPrices)?,
        _ => None,
    };

    let mut csv = format!("index,type,{}", COMMON_COLUMNS);

    if btc_prices.is_some() {
        csv.push_str(",btc_close,value_usd,value_usd_total");
    }

    csv.push('\n');

    for list in lists {
        let boosts = match list {
            "stream" => dbif::get_streams_from_db(db_filepath, 0, 0, false, false, filters.clone()),
            "sent" => dbif::get_payments_from_db(db_filepath, 0, 0, false, false, filters.clone()),
            _ => dbif::get_boosts_from_db(db_filepath, 0, 0, false, false, filters.clone()),
        }.map_err(ReportError::Boosts)?;

        for boost in boosts {
            csv.push_str(&report_row(list, boost, btc_prices.as_ref()).map_err(ReportError::Boosts)?);
        }
    }

    Ok(csv)
}

//Build the csv for a list of boosts, stopping at the end index. Zero means no end index.
//Boosts are newest first when going back through old boosts and oldest first otherwise.
pub fn export_boosts(boosts: Vec<BoostRecord>, old: bool, endex: u64) -> Result<String, Box<dyn Error>> {
    let mut csv = format!("count,index,{}\n", COMMON_COLUMNS);

    let boosts = boosts.into_iter().filter(|boost| old || endex == 0 || boost.index <= endex);

    for (count, boost) in (1u64..).zip(boosts) {
        let index = boost.index;
        let value_sat = msat_to_sat(boost.value_msat).to_string();
        let action_name = quoted(boost.action_name());

        csv.push_str(&format!("{},{},{}\n", count, index, common_columns(boost, value_sat, action_name)?));

        //If an exit point was given then bail when it's reached
        if old && index <= endex {
            break;
        }
    }

    Ok(csv)
}

fn report_row(list: &str, boost: BoostRecord, btc_prices: Option<&BtcPrices>) -> Result<String, Box<dyn Error>> {
    let index = boost.index;
    let time = boost_time(&boost)?;
    let value_sat = msat_to_sat(boost.value_msat);
    let value_sat_total = msat_to_sat(boost.value_msat_total);

    let action_name = boost.action_name();

    let mut row = format!("{},{},{}", index, list, common_columns(boost, quoted(value_sat.to_string()), action_name)?);

    //Include BTC/USD conversion if set
    if let Some(btc_prices) = btc_prices {
        if let Some(btc_price) = btc_prices.bpi.get(&time.format("%Y-%m-%d").to_string()) {
            let sat_price = btc_price / 100_000_000.0;
            let value_usd = (value_sat as f64) * sat_price;
            let value_usd_total = (value_sat_total as f64) * sat_price;

            row.push_str(&format!(",{},{},{}", btc_price, value_usd, value_usd_total));
        } else {
            row.push_str(",,,");
        }
    }

    row.push('\n');
    Ok(row)
}

fn boost_time(boost: &BoostRecord) -> Result<DateTime<Utc>, Box<dyn Error>> {
    DateTime::from_timestamp(boost.time, 0).ok_or_else(|| format!("Unable to parse boost time: {}", boost.time).into())
}

//Whole sats, or zero for anything under one
fn msat_to_sat(msat: i64) -> i64 {
    msat.max(0) / 1000
}

fn quoted(field: String) -> String {
    format!("\"{}\"", BoostRecord::escape_for_csv(field))
}

//The values for COMMON_COLUMNS. The caller formats value_sat and action_name because
//the report only quotes the first and the export only quotes the second.
fn common_columns(boost: BoostRecord, value_sat: String, action_name: String) -> Result<String, Box<dyn Error>> {
    let time = boost_time(&boost)?;

    Ok([
        quoted(time.format("%Y-%m-%d %H:%M:%S").to_string()),
        quoted(time.format("%Z").to_string()),
        value_sat,
        msat_to_sat(boost.value_msat_total).to_string(),
        boost.value_msat.to_string(),
        boost.value_msat_total.to_string(),
        (boost.action as u8).to_string(),
        action_name,
        quoted(boost.sender),
        quoted(boost.app),
        quoted(boost.message),
        quoted(boost.podcast),
        quoted(boost.episode),
        quoted(boost.remote_podcast.unwrap_or_default()),
        quoted(boost.remote_episode.unwrap_or_default()),
        quoted(boost.custom_key.map(|k| k.to_string()).unwrap_or_default()),
        quoted(boost.custom_value.unwrap_or_default()),
        quoted(boost.memo.unwrap_or_default()),
    ].join(","))
}

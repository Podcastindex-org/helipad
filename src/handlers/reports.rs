use axum::{
    extract::{Form, Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
};

use chrono::DateTime;
use crate::AppState;
use crate::btc_price::fetch_btc_prices;
use crate::template::HtmlTemplate;
use dbif::{ActionType, BoostFilters, BoostRecord};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashSet;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ReportGenerateForm {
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

pub async fn report_generate(
    State(state): State<AppState>,
    Form(form): Form<ReportGenerateForm>,
) -> impl IntoResponse {
    println!("** report_generate({:#?})", form.clone());

    let mut lists = HashSet::new();
    let mut filters = BoostFilters::new();

    if form.list_boosts.is_some() {
        lists.insert("boost");
        filters.actions.push(ActionType::Boost);
    }

    if form.list_auto.is_some() {
        lists.insert("boost");
        filters.actions.push(ActionType::Auto);
    }

    if form.list_streams.is_some() {
        lists.insert("stream");
        filters.actions.push(ActionType::Stream);
    }

    if form.list_sent.is_some() {
        lists.insert("sent");
        filters.actions.push(ActionType::Invoice);
    }

    if form.list_invoices.is_some() {
        lists.insert("boost");
        filters.actions.push(ActionType::Invoice);
    }

    if !form.podcast.is_empty() {
        filters.podcast = Some(form.podcast);
    }

    if let Some(val) = form.start_date {
        filters.start_date = Some(val);
    }

    if let Some(val) = form.end_date {
        filters.end_date = Some(val);
    }

    let mut btc_prices = None;

    if form.include_usd.is_some() && form.start_date.is_some() && form.end_date.is_some() {
        let prices = fetch_btc_prices(form.start_date.unwrap(), form.end_date.unwrap()).await;

        if let Err(e) = prices {
            eprintln!("** Error getting btc prices: {}.\n", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, "** Error getting btc prices.").into_response();
        }

        btc_prices = prices.unwrap();
    }

    let index = 0;
    let boostcount = 0;
    let direction = false;

    let mut csv = String::new();

    //CSV column name header
    let mut headers = "index,type,time,timezone,value_sat,value_sat_total,value_msat,value_msat_total,action,action_name,sender,app,message,podcast,episode,remote_podcast,remote_episode,custom_key,custom_value,memo".to_string();

    if btc_prices.is_some() {
        headers.push_str(",btc_close,value_usd,value_usd_total");
    }

    csv.push_str(&headers);
    csv.push('\n');

    for list in lists {
        let results;

        if list == "boost" {
            results = dbif::get_boosts_from_db(&state.helipad_config.database_file_path, index, boostcount, direction, false, filters.clone());
        }
        else if list == "stream" {
            results = dbif::get_streams_from_db(&state.helipad_config.database_file_path, index, boostcount, direction, false, filters.clone());
        }
        else if list == "sent" {
            results = dbif::get_payments_from_db(&state.helipad_config.database_file_path, index, boostcount, direction, false, filters.clone());
        }
        else {
            continue;
        }

        if let Err(e) = results {
            eprintln!("** Error getting boosts: {}.\n", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, "** Error getting boosts.").into_response();
        }

        let boosts = results.unwrap();

        //Iterate the boost set
        for boost in boosts {
            //Parse out a friendly date
            let dt = DateTime::from_timestamp(boost.time, 0).unwrap_or_else(|| panic!("Unable to parse boost time: {}", boost.time));
            let boost_time = dt.format("%Y-%m-%d %H:%M:%S").to_string();
            let boost_timezone = dt.format("%Z").to_string();

            //Translate to sats
            let mut value_sat = 0;
            if boost.value_msat >= 1000 {
                value_sat = boost.value_msat / 1000;
            }

            let mut value_sat_total = 0;
            if boost.value_msat_total >= 1000 {
                value_sat_total = boost.value_msat_total / 1000;
            }

            //The main export data formatting
            csv.push_str(
                format!(
                    "{},{},\"{}\",\"{}\",\"{}\",{},{},{},{},{},\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\"",
                    boost.index,
                    list,
                    boost_time,
                    boost_timezone,
                    value_sat,
                    value_sat_total,
                    boost.value_msat,
                    boost.value_msat_total,
                    boost.action as u8,
                    boost.action_name(),
                    BoostRecord::escape_for_csv(boost.sender),
                    BoostRecord::escape_for_csv(boost.app),
                    BoostRecord::escape_for_csv(boost.message),
                    BoostRecord::escape_for_csv(boost.podcast),
                    BoostRecord::escape_for_csv(boost.episode),
                    BoostRecord::escape_for_csv(boost.remote_podcast.unwrap_or("".to_string())),
                    BoostRecord::escape_for_csv(boost.remote_episode.unwrap_or("".to_string())),
                    BoostRecord::escape_for_csv(boost.custom_key.map(|k| k.to_string()).unwrap_or_default()),
                    BoostRecord::escape_for_csv(boost.custom_value.unwrap_or("".to_string())),
                    BoostRecord::escape_for_csv(boost.memo.unwrap_or("".to_string()))
                ).as_str()
            );

            //Include BTC/USD conversion if set
            if let Some(btc_prices) = &btc_prices {
                let date = dt.format("%Y-%m-%d").to_string();

                if let Some(btc_price) = btc_prices.bpi.get(&date) {
                    let sat_price = btc_price / 100_000_000.0;
                    let value_usd = (value_sat as f64) * sat_price;
                    let value_usd_total = (value_sat_total as f64) * sat_price;

                    csv.push_str(format!(",{},{},{}", btc_price, value_usd, value_usd_total).as_str());
                } else {
                    csv.push_str(",,,");
                }
            }

            csv.push('\n');
        }
    }

    // return csv
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/plain; charset=utf-8".to_string()),
            (header::CONTENT_DISPOSITION, "attachment; filename=\"report.csv\"".to_string())
        ],
        csv
    ).into_response()
}

pub async fn report_podcasts_list(State(state): State<AppState>) -> impl IntoResponse {
    match dbif::get_podcasts_from_db(&state.helipad_config.database_file_path) {
        Ok(podcasts) => {
             HtmlTemplate("webroot/template/report-podcasts-list.hbs", json!({"podcasts": podcasts}))
        },
        Err(err) => {
             HtmlTemplate("webroot/template/report-podcasts-list.hbs", json!({"error": err.to_string()}))
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CsvParams {
    list: Option<String>,
    index: u64,
    count: u64,
    old: Option<bool>,
    end: Option<u64>,
}

impl Default for CsvParams {
    fn default() -> Self {
        Self { list: Some(String::from("boosts")), index: 0, count: 0, old: None, end: None }
    }
}

//CSV export - max is 200 for now so the csv content can be built in memory
pub async fn csv_export_boosts(
    State(state): State<AppState>,
    Query(params): Query<CsvParams>,
) -> Response {
    //Parameter - list (String)
    let list = match params.list {
        Some(name) => name,
        None => "boosts".to_string(),
    };

    //Parameter - index (unsigned int)
    let index = params.index;

    //Parameter - boostcount (unsigned int)
    let boostcount = params.count;

    //Was the "old" flag used?
    let old = params.old.unwrap_or(false);

    //Was a stop index given?
    let endex = params.end.unwrap_or(0);

    println!("** Supplied index from call: [{}]", index);
    println!("** Supplied boostcount from call: [{}]", boostcount);

    if endex > 0 {
        println!("** Supplied endex from call: [{}]", endex);
    }

    //Get the boosts/streams/sent from db for returning
    let results;
    let filters = BoostFilters::new();

    if list == "streams" {
        results = dbif::get_streams_from_db(&state.helipad_config.database_file_path, index, boostcount, old, false, filters);
    }
    else if list == "sent" {
        results = dbif::get_payments_from_db(&state.helipad_config.database_file_path, index, boostcount, old, false, filters);
    }
    else { // boosts
        results = dbif::get_boosts_from_db(&state.helipad_config.database_file_path, index, boostcount, old, false, filters);
    }

    match results {
        Ok(boosts) => {
            let mut csv = String::new();

            //CSV column name header
            csv.push_str("count,index,time,timezone,value_sat,value_sat_total,value_msat,value_msat_total,action,action_name,sender,app,message,podcast,episode,remote_podcast,remote_episode,custom_key,custom_value,memo\n");

            //Iterate the boost set
            let mut count: u64 = 1;
            for boost in boosts {
                //Parse out a friendly date
                let dt = DateTime::from_timestamp(boost.time, 0).unwrap_or_else(|| panic!("Unable to parse boost time: {}", boost.time));
                let boost_time = dt.format("%Y-%m-%d %H:%M:%S").to_string();
                let boost_timezone = dt.format("%Z").to_string();

                //Translate to sats
                let mut value_sat = 0;
                if boost.value_msat >= 1000 {
                    value_sat = boost.value_msat / 1000;
                }
                let mut value_sat_total = 0;
                if boost.value_msat_total >= 1000 {
                    value_sat_total = boost.value_msat_total / 1000;
                }

                //The main export data formatting
                csv.push_str(
                    format!(
                        "{},{},\"{}\",\"{}\",{},{},{},{},{},\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\"\n",
                        count,
                        boost.index,
                        boost_time,
                        boost_timezone,
                        value_sat,
                        value_sat_total,
                        boost.value_msat,
                        boost.value_msat_total,
                        boost.action as u8,
                        boost.action_name(),
                        BoostRecord::escape_for_csv(boost.sender),
                        BoostRecord::escape_for_csv(boost.app),
                        BoostRecord::escape_for_csv(boost.message),
                        BoostRecord::escape_for_csv(boost.podcast),
                        BoostRecord::escape_for_csv(boost.episode),
                        BoostRecord::escape_for_csv(boost.remote_podcast.unwrap_or("".to_string())),
                        BoostRecord::escape_for_csv(boost.remote_episode.unwrap_or("".to_string())),
                        BoostRecord::escape_for_csv(boost.custom_key.map(|k| k.to_string()).unwrap_or_default()),
                        BoostRecord::escape_for_csv(boost.custom_value.unwrap_or("".to_string())),
                        BoostRecord::escape_for_csv(boost.memo.unwrap_or("".to_string()))
                    ).as_str()
                );

                //Keep count
                count += 1;

                //If an exit point was given then bail when it's reached
                if (old && boost.index <= endex) || (!old && boost.index >= endex) {
                    break;
                }
            }

            (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, "text/plain; charset=utf-8".to_string()),
                    (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{}.csv\"", list))
                ],
                csv
            ).into_response()
        }
        Err(e) => {
            eprintln!("** Error getting boosts: {}.\n", e);
            (StatusCode::INTERNAL_SERVER_ERROR, "** Error getting boosts.").into_response()
        }
    }
}

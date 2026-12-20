use axum::{
    extract::{Form, Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
};

use crate::{AppState, report};
use crate::report::{ReportError, ReportOptions};
use crate::template::HtmlTemplate;
use dbif::BoostFilters;
use serde::{Deserialize, Serialize};
use serde_json::json;

pub async fn report_generate(
    State(state): State<AppState>,
    Form(options): Form<ReportOptions>,
) -> impl IntoResponse {
    println!("** report_generate({:#?})", options);

    match report::generate_report(&state.helipad_config.database_file_path, &options).await {
        Ok(csv) => csv_response("report", csv),
        Err(ReportError::BtcPrices(e)) => {
            eprintln!("** Error getting btc prices: {}.\n", e);
            (StatusCode::INTERNAL_SERVER_ERROR, "** Error getting btc prices.").into_response()
        }
        Err(ReportError::Boosts(e)) => {
            eprintln!("** Error getting boosts: {}.\n", e);
            (StatusCode::INTERNAL_SERVER_ERROR, "** Error getting boosts.").into_response()
        }
    }
}

//Send csv as a file download
fn csv_response(name: &str, csv: String) -> Response {
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/plain; charset=utf-8".to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{}.csv\"", name))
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

    match results.and_then(|boosts| report::export_boosts(boosts, old, endex)) {
        Ok(csv) => csv_response(&list, csv),
        Err(e) => {
            eprintln!("** Error getting boosts: {}.\n", e);
            (StatusCode::INTERNAL_SERVER_ERROR, "** Error getting boosts.").into_response()
        }
    }
}

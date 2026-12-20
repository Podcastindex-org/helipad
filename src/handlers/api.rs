use axum::{
    extract::{Form, Path, Query, State},
    http::StatusCode,
    response::{Json, IntoResponse, Response},
};

use crate::{AppState, lightning, podcastindex, boost, metadata, triggers};
use dbif::{BoostRecord, BoostFilters};
use serde::{Deserialize, Serialize};
use serde_json::json;

//Numerology definitions file
pub async fn numerology_json(State(state): State<AppState>) -> Response {
    let results = dbif::get_numerology_from_db(&state.helipad_config.database_file_path).unwrap();
    Json(results).into_response()
}

//API - give back node info
pub async fn api_v1_node_info(State(state): State<AppState>) -> Response {
    match dbif::get_node_info_from_db(&state.helipad_config.database_file_path) {
        Ok(info) => {
            Json(info).into_response()
        }
        Err(e) => {
            eprintln!("** Error getting node info: {}.\n", e);
            (StatusCode::INTERNAL_SERVER_ERROR, "** Error getting node info.").into_response()
        }
    }
}

pub async fn api_v1_settings(State(state): State<AppState>) -> Response {
    match dbif::load_settings_from_db(&state.helipad_config.database_file_path) {
        Ok(settings) => {
            let mut value = match serde_json::to_value(&settings) {
                Ok(value) => value,
                Err(e) => {
                    eprintln!("** Error serializing settings: {}.\n", e);
                    return (StatusCode::INTERNAL_SERVER_ERROR, "** Error getting settings.").into_response();
                }
            };

            if let Some(obj) = value.as_object_mut() {
                obj.insert("node_replies_enabled".into(), serde_json::Value::Bool(state.helipad_config.node_replies_allowed()));
            }

            Json(value).into_response()
        }
        Err(e) => {
            eprintln!("** Error getting settings: {}.\n", e);
            (StatusCode::INTERNAL_SERVER_ERROR, "** Error getting settings.").into_response()
        }
    }
}

//API - give back the node balance
pub async fn api_v1_balance(State(state): State<AppState>) -> Response {

    //Get the boosts from db for returning
    match dbif::get_wallet_balance_from_db(&state.helipad_config.database_file_path) {
        Ok(balance) => {
            Json(balance).into_response()
        }
        Err(e) => {
            eprintln!("** Error getting balance: {}.\n", e);
            (StatusCode::INTERNAL_SERVER_ERROR, "** Error getting balance.").into_response()
        }
    }
}

//API - serve boosts as JSON either in ascending or descending order
#[derive(Debug, Serialize, Deserialize)]
pub struct BoostParams {
    index: u64,
    count: u64,
    #[serde(default)]
    old: bool,
    #[serde(default)]
    triggers: bool,
    #[serde(default)]
    podcast: Option<String>,
}

impl Default for BoostParams {
    fn default() -> Self {
        Self {
            index: 0,
            count: 0,
            old: false,
            triggers: false,
            podcast: None,
        }
    }
}

pub async fn api_v1_boosts(
    Query(params): Query<BoostParams>,
    State(state): State<AppState>,
) -> Response {

    let index = params.index;
    let boostcount = params.count;

    //Was the "old" flag used?
    let old = params.old;

    println!("** Supplied index from call: [{}]", index);
    println!("** Supplied boost count from call: [{}]", boostcount);

    let mut filters = BoostFilters::new();
    filters.podcast = params.podcast;

    //Get the boosts from db for returning
    let boosts = match dbif::get_boosts_from_db(&state.helipad_config.database_file_path, index, boostcount, old, true, filters) {
        Ok(boosts) => boosts,
        Err(e) => {
            eprintln!("** Error getting boosts: {}.\n", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, "** Error getting boosts.").into_response()
        }
    };

    if params.triggers {
        let boosts_with_triggers = match triggers::get_boosts_with_triggers(&state.helipad_config.database_file_path, boosts).await {
            Ok(boosts) => boosts,
            Err(e) => {
                eprintln!("** Error getting boosts with triggers: {}.\n", e);
                return (StatusCode::INTERNAL_SERVER_ERROR, "** Error getting boosts with triggers.").into_response()
            }
        };

        Json(boosts_with_triggers).into_response()
    }
    else {
        Json(boosts).into_response()
    }
}

//API - serve streams as JSON either in ascending or descending order
pub async fn api_v1_streams(
    Query(params): Query<BoostParams>,
    State(state): State<AppState>
) -> Response {

    let index = params.index;
    let boostcount = params.count;

    //Was the "old" flag used?
    let old = params.old;

    println!("** Supplied index from call: [{}]", index);
    println!("** Supplied stream count from call: [{}]", boostcount);

    let mut filters = BoostFilters::new();
    filters.podcast = params.podcast;

    //Get the boosts from db for returning
    let streams = match dbif::get_streams_from_db(&state.helipad_config.database_file_path, index, boostcount, old, true, filters) {
        Ok(streams) => streams,
        Err(e) => {
            eprintln!("** Error getting streams: {}.\n", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, "** Error getting streams.").into_response()
        }
    };

    if params.triggers {
        let streams_with_triggers = match triggers::get_boosts_with_triggers(&state.helipad_config.database_file_path, streams).await {
            Ok(boosts) => boosts,
            Err(e) => {
                eprintln!("** Error getting streams with triggers: {}.\n", e);
                return (StatusCode::INTERNAL_SERVER_ERROR, "** Error getting streams with triggers.").into_response()
            }
        };

        Json(streams_with_triggers).into_response()
    }
    else {
        Json(streams).into_response()
    }
}

//API - get the current invoice index number
pub async fn api_v1_index(State(state): State<AppState>) -> Response {

    //Get the last known invoice index from the database
    match dbif::get_last_boost_index_from_db(&state.helipad_config.database_file_path) {
        Ok(index) => {
            println!("** get_last_boost_index_from_db() -> [{}]", index);
            Json(index).into_response()
        }
        Err(e) => {
            eprintln!("** Error getting current db index: {}.\n", e);
            (StatusCode::INTERNAL_SERVER_ERROR, "** Error getting current db index.").into_response()
        }
    }
}

//API - get the current payment index number
pub async fn api_v1_sent_index(State(state): State<AppState>) -> Response {
    //Get the last known payment index from the database
    match dbif::get_last_payment_index_from_db(&state.helipad_config.database_file_path) {
        Ok(index) => {
            println!("** get_last_payment_index_from_db() -> [{}]", index);
            Json(index).into_response()
        }
        Err(e) => {
            eprintln!("** Error getting current db index: {}.\n", e);
            (StatusCode::INTERNAL_SERVER_ERROR, "** Error getting current sent index.").into_response()
        }
    }
}

//API - serve sent as JSON either in ascending or descending order
pub async fn api_v1_sent(
    Query(params): Query<BoostParams>,
    State(state): State<AppState>
) -> Response {

    let index = params.index;
    let boostcount = params.count;

    //Was the "old" flag used?
    let old = params.old;

    println!("** Supplied index from call: [{}]", index);
    println!("** Supplied sent boost count from call: [{}]", boostcount);

    let mut filters = BoostFilters::new();
    filters.podcast = params.podcast;

    //Get sent boosts from db for returning
    let sent_boosts = match dbif::get_payments_from_db(&state.helipad_config.database_file_path, index, boostcount, old, true, filters) {
        Ok(sent_boosts) => sent_boosts,
        Err(e) => {
            eprintln!("** Error getting sent boosts: {}.\n", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, "** Error getting sent boosts.").into_response()
        }
    };

    if params.triggers {
        let sent_boosts_with_triggers = match triggers::get_boosts_with_triggers(&state.helipad_config.database_file_path, sent_boosts).await {
            Ok(boosts) => boosts,
            Err(e) => {
                eprintln!("** Error getting sent boosts with triggers: {}.\n", e);
                return (StatusCode::INTERNAL_SERVER_ERROR, "** Error getting sent boosts with triggers.").into_response()
            }
        };

        Json(sent_boosts_with_triggers).into_response()
    }
    else {
        Json(sent_boosts).into_response()
    }
}

pub async fn api_v1_podcasts(
    State(state): State<AppState>
) -> Response {

    //Get the podcasts from db for returning
    match dbif::get_podcasts_from_db(&state.helipad_config.database_file_path) {
        Ok(podcasts) => {
            Json(podcasts).into_response()
        }
        Err(e) => {
            eprintln!("** Error getting podcasts: {}.\n", e);
            (StatusCode::INTERNAL_SERVER_ERROR, "** Error getting podcasts.").into_response()
        }
    }
}

pub async fn api_v1_sent_podcasts(
    State(state): State<AppState>
) -> Response {

    //Get the podcasts from db for returning
    match dbif::get_sent_podcasts_from_db(&state.helipad_config.database_file_path) {
        Ok(podcasts) => {
            Json(podcasts).into_response()
        }
        Err(e) => {
            eprintln!("** Error getting sent podcasts: {}.\n", e);
            (StatusCode::INTERNAL_SERVER_ERROR, "** Error getting sent podcasts.").into_response()
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ReplyForm {
    index: u64,
    sats: u64,
    sender: Option<String>,
    message: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ReplyResponse {
    success: bool,
    data: BoostRecord,
}

pub async fn api_v1_reply(
    State(state): State<AppState>,
    Form(params): Form<ReplyForm>,
) -> Response {
    if !state.helipad_config.node_replies_enabled {
        return (StatusCode::FORBIDDEN, "** Replying from the node is disabled by the node_replies_enabled setting").into_response();
    }

    if state.helipad_config.password.is_empty() {
        return (StatusCode::FORBIDDEN, "** Replying from the node requires HELIPAD_PASSWORD to be set").into_response();
    }

    let index = params.index;
    let sats = params.sats;
    let sender = params.sender.unwrap_or("Anonymous".into());
    let message = params.message.unwrap_or("".into());

    let boost = match dbif::get_single_invoice_from_db(&state.helipad_config.database_file_path, index, true) {
        Ok(Some(boost)) => boost,
        Ok(None) => {
            return (StatusCode::INTERNAL_SERVER_ERROR, "** Unknown boost index.").into_response();
        },
        Err(_) => {
            return (StatusCode::INTERNAL_SERVER_ERROR, "** Error finding boost index.").into_response();
        }
    };

    let tlv = boost.parse_tlv().unwrap();

    let pub_key = tlv["reply_address"].as_str().unwrap_or_default().to_string();

    let custom_key = match tlv["reply_custom_key"].as_u64() {
        None => None,
        Some(0) => None,
        Some(rck) => Some(rck),
    };

    let custom_value = match tlv["reply_custom_value"].as_str() {
        None => None,
        Some("") => None,
        Some(rcv) => Some(rcv.to_string()),
    };

    if pub_key.is_empty() {
        return (StatusCode::BAD_REQUEST, "** No reply_address found in boost").into_response();
    }

    if custom_key.is_none() && custom_value.is_some() {
        return (StatusCode::BAD_REQUEST, "** No reply_custom_key found in boost").into_response();
    }

    if custom_key.is_some() && custom_value.is_none() {
        return (StatusCode::BAD_REQUEST, "** No reply_custom_value found in boost").into_response();
    }

    let reply_tlv = json!({
        "app_name": "Helipad",
        "app_version": state.version,
        "podcast": tlv["podcast"].as_str().unwrap_or_default(),
        "episode": tlv["episode"].as_str().unwrap_or_default(),
        "name": tlv["sender_name"].as_str().unwrap_or_default(),
        "sender_name": sender,
        "message": message,
        "action": "boost",
        "value_msat": sats * 1000,
        "value_msat_total": sats * 1000,
    });

    let helipad_config = state.helipad_config.clone();
    let mut lightning = match lightning::connect(&helipad_config.lightning).await {
        Some(lnclient) => lnclient,
        None => {
            return (StatusCode::INTERNAL_SERVER_ERROR, "** Error connecting to lightning node.").into_response();
        }
    };

    let payment = match lightning::send_boost(lightning.as_mut(), pub_key, custom_key, custom_value, sats, reply_tlv.clone()).await {
        Ok(payment) => payment,
        Err(e) => {
            eprintln!("** Error sending boost: {}", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, format!("** Error sending boost: {}", e)).into_response();
        }
    };

    let mut cache = podcastindex::GuidCache::new(1);

    let mut boost = match boost::parse_boost_from_payment(payment, &mut cache).await {
        Some(boost) => boost,
        None => {
            eprintln!("** Error parsing sent boost");
            return (StatusCode::INTERNAL_SERVER_ERROR, "** Error parsing sent boost").into_response();
        }
    };

    if let Some(pay_info) = boost.payment_info {
        boost.payment_info = Some(dbif::PaymentRecord {
            reply_to_idx: Some(index),
            ..pay_info
        });
    }

    //Give some output
    println!("Sent Boost: {:#?}", boost);

    //Store in the database
    match dbif::add_payment_to_db(&state.helipad_config.database_file_path, &boost) {
        Ok(_) => println!("New sent boost added."),
        Err(e) => eprintln!("Error adding sent boost: {:#?}", e)
    }

    Json(ReplyResponse {
        success: true,
        data: boost,
    }).into_response()
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MarkRepliedForm {
    index: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MarkRepliedResponse {
    success: bool,
}

pub async fn api_v1_mark_replied(
    State(state): State<AppState>,
    Form(params): Form<MarkRepliedForm>,
) -> Response {

    //Parameter - index (unsigned int)
    let index = params.index;

    let result = dbif::mark_boost_as_replied(&state.helipad_config.database_file_path, index);

    if let Err(e) = result {
        eprintln!("** Error marking boost as replied: {}", e);
        return (StatusCode::INTERNAL_SERVER_ERROR, format!("** Error marking boost as replied: {}", e)).into_response();
    }

    Json(MarkRepliedResponse {
        success: true,
    }).into_response()
}

#[derive(Debug, Serialize, Deserialize)]
pub struct FetchMetadataResponse {
    success: bool,
    boost: Option<BoostRecord>,
    message: String,
}

pub async fn api_v1_fetch_metadata(
    State(state): State<AppState>,
    Path(idx): Path<String>,
) -> Response {
    let index: u64 = match idx.parse() {
        Ok(i) => i,
        Err(e) => {
            eprintln!("** Invalid boost index: {}", e);
            return (StatusCode::BAD_REQUEST, Json(FetchMetadataResponse {
                success: false,
                boost: None,
                message: "Invalid boost index".to_string(),
            })).into_response();
        }
    };

    // Get the boost from database
    let mut boost = match dbif::get_single_invoice_from_db(&state.helipad_config.database_file_path, index, true) {
        Ok(Some(boost)) => boost,
        Ok(None) => {
            return (StatusCode::NOT_FOUND, Json(FetchMetadataResponse {
                success: false,
                boost: None,
                message: "Boost not found".to_string(),
            })).into_response();
        },
        Err(e) => {
            eprintln!("** Error finding boost: {}", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(FetchMetadataResponse {
                success: false,
                boost: None,
                message: format!("Error finding boost: {}", e),
            })).into_response();
        }
    };

    let settings = match dbif::load_settings_from_db(&state.helipad_config.database_file_path) {
        Ok(settings) => settings,
        Err(e) => {
            eprintln!("** Error getting settings: {}", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(FetchMetadataResponse {
                success: false,
                boost: None,
                message: "Error getting settings".to_string(),
            })).into_response();
        }
    };

    // Fetch payment metadata
    let mut remote_cache = podcastindex::GuidCache::new(1);
    let comment = boost.message.clone();

    let fetched = match metadata::find_payment_url(&comment, &settings.metadata_whitelist) {
        Some(payment_url) => boost::fetch_boost_metadata(&mut boost, &payment_url, &settings.metadata_whitelist, &mut remote_cache).await,
        None => false,
    };

    if !fetched {
        return (StatusCode::BAD_REQUEST, Json(FetchMetadataResponse {
            success: false,
            boost: None,
            message: "No payment metadata found for boost".to_string(),
        })).into_response();
    }

    // Update the boost in the database
    match dbif::update_invoice_in_db(&state.helipad_config.database_file_path, &boost) {
        Ok(_) => {
            println!("** Successfully fetched and updated payment metadata for boost {}", index);
            (StatusCode::OK, Json(FetchMetadataResponse {
                success: true,
                boost: Some(boost.escaped()),
                message: "Payment metadata fetched successfully".to_string(),
            })).into_response()
        }
        Err(e) => {
            eprintln!("** Error updating boost in database: {}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(FetchMetadataResponse {
                success: false,
                boost: None,
                message: format!("Error updating boost: {}", e),
            })).into_response()
        }
    }
}

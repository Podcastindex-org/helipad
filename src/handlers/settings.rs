use axum::{
    extract::{Form, Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};

use axum_typed_multipart::{FieldData, TryFromMultipart, TypedMultipart};

use crate::{AppState, triggers};
use crate::websocket::WebSocketEvent;
use crate::template::HtmlTemplate;
use dbif::{NumerologyRecord, TriggerRecord};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tempfile::NamedTempFile;
use uuid::Uuid;

pub async fn general_settings_load(State(state): State<AppState>) -> impl IntoResponse {
    let settings = dbif::load_settings_from_db(&state.helipad_config.database_file_path).unwrap();
    HtmlTemplate("webroot/template/general-settings.hbs", json!({"settings": settings}))
}

#[derive(Debug, TryFromMultipart)]
pub struct GeneralSettingsMultipart {
    show_received_sats: Option<bool>,
    show_split_percentage: Option<bool>,
    hide_boosts: Option<bool>,
    hide_boosts_below: Option<String>,
    play_pew: Option<bool>,
    resolve_nostr_refs: Option<bool>,
    show_hosted_wallet_ids: Option<bool>,
    show_lightning_invoices: Option<bool>,
    auto_expand_boost_gifs: Option<bool>,
    fetch_metadata: Option<bool>,
    metadata_whitelist: Option<String>,
    custom_pew: Option<bool>,

    // The `unlimited arguments` means that this field will be limited to the
    // total size of the request body. If you want to limit the size of this
    // field to a specific value you can also specify a limit in bytes, like
    // '5MiB' or '1GiB'.
    #[form_data(limit = "5MiB")]
    custom_pew_file: Option<FieldData<NamedTempFile>>,
    custom_pew_existing: Option<bool>,
}

pub async fn general_settings_save(
    State(state): State<AppState>,
    TypedMultipart(parts): TypedMultipart<GeneralSettingsMultipart>,
) -> impl IntoResponse {

    let hide_boosts_below = match parts.hide_boosts_below {
        Some(s) => match s.is_empty() {
            false => Some(s.parse::<u64>().unwrap_or(0)),
            true => None,
        },
        None => None,
    };

    let mut settings = dbif::load_settings_from_db(&state.helipad_config.database_file_path).unwrap();

    settings.show_received_sats = parts.show_received_sats.unwrap_or(false);
    settings.show_split_percentage = parts.show_split_percentage.unwrap_or(false);
    settings.hide_boosts = parts.hide_boosts.unwrap_or(false);
    settings.hide_boosts_below = hide_boosts_below;
    settings.play_pew = parts.play_pew.unwrap_or(false);
    settings.resolve_nostr_refs = parts.resolve_nostr_refs.unwrap_or(true);
    settings.show_hosted_wallet_ids = parts.show_hosted_wallet_ids.unwrap_or(false);
    settings.show_lightning_invoices = parts.show_lightning_invoices.unwrap_or(false);
    settings.auto_expand_boost_gifs = parts.auto_expand_boost_gifs.unwrap_or(false);
    settings.fetch_metadata = parts.fetch_metadata.unwrap_or(false);
    settings.metadata_whitelist = parts.metadata_whitelist.unwrap_or("".to_string());

    if !settings.hide_boosts {
        settings.hide_boosts_below = None;
    }

    //A file input left blank can be submitted as an empty file without a name
    let upload = parts.custom_pew_file.filter(|field| {
        field.metadata.file_name.as_deref().is_some_and(|name| !name.is_empty())
    });

    if !parts.custom_pew.unwrap_or(false) {
        settings.custom_pew_file = None;
    } else if let Some(field) = upload {
        let from_path = field.contents.path();
        let to_path =  format!("{}/custom_pew.mp3", state.helipad_config.sound_path);
        let bytes = std::fs::copy(from_path, &to_path).unwrap_or(0);

        if bytes > 0 {
            println!("** Wrote custom pew to: {}", to_path);
            settings.custom_pew_file = Some("custom_pew.mp3".to_string())
        } else {
            settings.custom_pew_file = None;
        }
    } else if parts.custom_pew_existing.is_none() {
        settings.custom_pew_file = None;
    }

    dbif::save_settings_to_db(&state.helipad_config.database_file_path, &settings).unwrap();

    *state.settings.write().await = settings.clone();

    HtmlTemplate("webroot/template/general-settings.hbs", json!({"settings": settings, "saved": true}))
}

//Parse the index in a settings url, where "add" is 0 if a new item can be added
fn parse_index(idx: &str, allow_add: bool) -> Result<u64, (StatusCode, &'static str)> {
    match idx {
        "add" if allow_add => Ok(0),
        idx => idx.parse().map_err(|_| (StatusCode::BAD_REQUEST, "Invalid index")),
    }
}

pub fn numerology_list(db_filepath: &String) -> impl IntoResponse {
    let results = dbif::get_numerology_from_db(db_filepath).unwrap();
    HtmlTemplate("webroot/template/numerology-list.hbs", json!({"numerology": results}))
}

pub async fn numerology_settings_list(State(state): State<AppState>) -> impl IntoResponse {
    numerology_list(&state.helipad_config.database_file_path)
}

pub async fn numerology_settings_load(
    State(state): State<AppState>,
    Path(idx): Path<String>,
) -> Response {

    let index = match parse_index(&idx, true) {
        Ok(index) => index,
        Err(e) => return e.into_response(),
    };

    let result = if index > 0 {
        dbif::load_numerology_from_db(&state.helipad_config.database_file_path, index).ok()
    } else {
        None
    };

    let equality = match &result {
        Some(eq) => eq.equality.clone(),
        None => "".to_string(),
    };

    let params = json!({
        "numerology": result,
        "equality": json!({
            "eq": equality == "=",
            "in": equality == "=~",
            "lt": equality == "<",
            "gte": equality == ">=",
        }),
    });

    HtmlTemplate("webroot/template/numerology-edit.hbs", params).into_response()
}

#[derive(Debug, TryFromMultipart)]
pub struct NumerologyMultipart {
    position: u64,
    amount: u64,
    equality: String,
    emoji: Option<String>,
    description: Option<String>,
}

pub async fn numerology_settings_save(
    State(state): State<AppState>,
    Path(idx): Path<String>,
    TypedMultipart(parts): TypedMultipart<NumerologyMultipart>,
) -> Response {
    let db_filepath = state.helipad_config.database_file_path;

    let index = match parse_index(&idx, true) {
        Ok(index) => index,
        Err(e) => return e.into_response(),
    };

    let numero = NumerologyRecord {
        index,
        position: parts.position,
        amount: parts.amount,
        equality: parts.equality,
        emoji: parts.emoji,
        description: parts.description,
    };

    let idx = match dbif::save_numerology_to_db(&db_filepath, &numero) {
        Ok(idx) => idx,
        Err(e) => {
            eprintln!("** Error saving numerology: {}.\n", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, "** Error saving numerology.").into_response();
        }
    };

    println!("** numerology_settings_save({})", idx);

    numerology_list(&db_filepath).into_response()
}

pub async fn numerology_settings_delete(
    State(state): State<AppState>,
    Path(idx): Path<String>
) -> impl IntoResponse {

    let index = match parse_index(&idx, false) {
        Ok(index) => index,
        Err(e) => return e,
    };

    if let Err(e) = dbif::delete_numerology_from_db(&state.helipad_config.database_file_path, index) {
        eprintln!("** Error deleting numerology: {}.\n", e);
        return (StatusCode::INTERNAL_SERVER_ERROR, "** Error deleting numerology.");
    }

    println!("** numerology_settings_delete({})", index);

    (StatusCode::OK, "")
}

pub async fn numerology_settings_reset() -> impl IntoResponse {
    HtmlTemplate("webroot/template/numerology-reset.hbs", "")
}

pub async fn numerology_settings_do_reset(State(state): State<AppState>) -> Response {
    let db_filepath = state.helipad_config.database_file_path;

    if let Err(e) = dbif::reset_numerology_in_db(&db_filepath) {
        eprintln!("** Error resetting numerology: {}.\n", e);
        return (StatusCode::INTERNAL_SERVER_ERROR, "** Error resetting numerology.").into_response()
    }

    numerology_list(&db_filepath).into_response()
}

#[derive(Debug, Serialize, Deserialize)]
pub struct NumerologyPatchForm {
    position: u64,
}

pub async fn numerology_settings_patch(
    State(state): State<AppState>,
    Path(idx): Path<String>,
    Form(params): Form<NumerologyPatchForm>,
) -> Result<impl IntoResponse, (StatusCode, &'static str)> {
    let db_filepath = state.helipad_config.database_file_path;

    let index = parse_index(&idx, false)?;

    let mut numero = match dbif::load_numerology_from_db(&db_filepath, index) {
        Ok(num) => num,
        Err(e) => {
            eprintln!("** Error loading numerology item: {}.\n", e);
            return Err((StatusCode::INTERNAL_SERVER_ERROR, "** Error loading numerology item."));
        }
    };

    numero.position = params.position;

    match dbif::save_numerology_to_db(&db_filepath, &numero) {
        Ok(num) => num,
        Err(e) => {
            eprintln!("** Error saving numerology item: {}.\n", e);
            return Err((StatusCode::INTERNAL_SERVER_ERROR, "** Error saving numerology item."));
        }
    };

    println!("** numerology_settings_patch({})", index);

    Ok(numerology_list(&db_filepath))
}


pub fn triggers_list(db_filepath: &String) -> impl IntoResponse {
    let results = dbif::get_triggers_from_db(db_filepath).unwrap();
    HtmlTemplate("webroot/template/trigger-list.hbs", json!({"trigger": results}))
}

pub async fn trigger_settings_list(State(state): State<AppState>) -> impl IntoResponse {
    triggers_list(&state.helipad_config.database_file_path)
}

pub async fn trigger_settings_load(
    State(state): State<AppState>,
    Path(idx): Path<String>,
) -> Response {

    let index = match parse_index(&idx, true) {
        Ok(index) => index,
        Err(e) => return e.into_response(),
    };

    let result = if index > 0 {
        dbif::load_trigger_from_db(&state.helipad_config.database_file_path, index).ok()
    } else {
        None
    };

    let amount_equality = match &result {
        Some(trigger) => trigger.amount_equality.clone().unwrap_or_default(),
        None => "".to_string(),
    };

    let sender_equality = match &result {
        Some(trigger) => trigger.sender_equality.clone().unwrap_or_default(),
        None => "".to_string(),
    };

    let app_equality = match &result {
        Some(trigger) => trigger.app_equality.clone().unwrap_or_default(),
        None => "".to_string(),
    };

    let podcast_equality = match &result {
        Some(trigger) => trigger.podcast_equality.clone().unwrap_or_default(),
        None => "".to_string(),
    };

    //Podcasts from received and sent boosts for the podcast filter suggestions
    let db_filepath = &state.helipad_config.database_file_path;
    let mut podcasts = dbif::get_podcasts_from_db(db_filepath).unwrap_or_default();
    podcasts.extend(dbif::get_sent_podcasts_from_db(db_filepath).unwrap_or_default());
    podcasts.sort();
    podcasts.dedup();

    let params = json!({
        "trigger": result,
        "podcasts": podcasts,
        "equality": json!({
            "eq": amount_equality == "=",
            "not_eq": amount_equality == "!=",
            "in": amount_equality == "=~",
            "lt": amount_equality == "<",
            "gte": amount_equality == ">=",
            "starts_with": amount_equality == "^=",
            "ends_with": amount_equality == "$=",
        }),
        "sender_equality": json!({
            "eq": sender_equality == "=",
            "not_eq": sender_equality == "!=",
            "in": sender_equality == "=~",
            "starts_with": sender_equality == "^=",
            "ends_with": sender_equality == "$=",
        }),
        "app_equality": json!({
            "eq": app_equality == "=",
            "not_eq": app_equality == "!=",
            "in": app_equality == "=~",
            "starts_with": app_equality == "^=",
            "ends_with": app_equality == "$=",
        }),
        "podcast_equality": json!({
            "eq": podcast_equality == "=",
            "not_eq": podcast_equality == "!=",
            "in": podcast_equality == "=~",
            "starts_with": podcast_equality == "^=",
            "ends_with": podcast_equality == "$=",
        }),
    });

    HtmlTemplate("webroot/template/trigger-edit.hbs", params).into_response()
}

#[derive(Debug, TryFromMultipart)]
pub struct TriggerMultipart {
    enabled: Option<bool>,

    on_boost: Option<bool>,
    on_stream: Option<bool>,
    on_auto: Option<bool>,
    on_sent: Option<bool>,
    on_invoice: Option<bool>,

    amount: Option<String>,
    amount_equality: Option<String>,
    sender: Option<String>,
    sender_equality: Option<String>,
    app: Option<String>,
    app_equality: Option<String>,
    podcast: Option<String>,
    podcast_equality: Option<String>,

    webhook_url: Option<String>,
    webhook_token: Option<String>,

    osc_address: Option<String>,
    osc_port: Option<String>,
    osc_path: Option<String>,
    osc_args: Option<String>,

    midi_note: Option<String>,
    midi_velocity: Option<String>,
    midi_channel: Option<String>,
    midi_duration: Option<String>,

    #[form_data(limit = "5MiB")]
    sound_file: Option<FieldData<NamedTempFile>>,
    sound_file_existing: Option<bool>,
}

pub async fn trigger_settings_save(
    State(state): State<AppState>,
    Path(idx): Path<String>,
    TypedMultipart(parts): TypedMultipart<TriggerMultipart>,
) -> Response {
    println!("** trigger_settings_save({:?})", parts);
    let db_filepath = state.helipad_config.database_file_path;

    let index = match parse_index(&idx, true) {
        Ok(index) => index,
        Err(e) => return e.into_response(),
    };

    let mut trigger = TriggerRecord {
        index: index,
        position: index,
        enabled: parts.enabled.unwrap_or(false),
        on_boost: parts.on_boost.unwrap_or(false),
        on_stream: parts.on_stream.unwrap_or(false),
        on_auto: parts.on_auto.unwrap_or(false),
        on_sent: parts.on_sent.unwrap_or(false),
        on_invoice: parts.on_invoice.unwrap_or(false),
        amount: parts.amount.as_ref().and_then(|s| if s.is_empty() { None } else { s.parse::<u64>().ok() }),
        amount_equality: parts.amount_equality.filter(|equality| !equality.is_empty()),
        sender: parts.sender.filter(|sender| !sender.is_empty()),
        sender_equality: parts.sender_equality.filter(|equality| !equality.is_empty()),
        app: parts.app.filter(|app| !app.is_empty()),
        app_equality: parts.app_equality.filter(|equality| !equality.is_empty()),
        podcast: parts.podcast.filter(|podcast| !podcast.is_empty()),
        podcast_equality: parts.podcast_equality.filter(|equality| !equality.is_empty()),
        webhook_url: parts.webhook_url.filter(|url| !url.is_empty()),
        webhook_token: parts.webhook_token.clone().filter(|token| !token.is_empty()),
        webhook_successful: None,
        webhook_timestamp: None,
        osc_address: parts.osc_address.filter(|address| !address.is_empty()),
        osc_port: parts.osc_port.as_ref().and_then(|s| s.parse::<u16>().ok()),
        osc_path: parts.osc_path.filter(|path| !path.is_empty()),
        osc_args: parts.osc_args.filter(|args| !args.is_empty()),
        osc_successful: None,
        osc_timestamp: None,
        midi_note: parts.midi_note.as_ref().and_then(|s| if s.is_empty() { None } else { s.parse::<u8>().ok() }),
        midi_velocity: parts.midi_velocity.as_ref().and_then(|s| if s.is_empty() { None } else { s.parse::<u8>().ok() }),
        midi_channel: parts.midi_channel.as_ref().and_then(|s| if s.is_empty() { None } else { s.parse::<u8>().ok() }),
        midi_duration: parts.midi_duration.as_ref().and_then(|s| if s.is_empty() { None } else { s.parse::<u16>().ok() }),
        sound_file: None,
        sound_name: None,
    };

    if let Some(0) = trigger.amount {
        trigger.amount = None;
    }

    if trigger.amount.is_none() {
        trigger.amount_equality = None;
    }

    if trigger.sender.is_none() {
        trigger.sender_equality = None;
    }

    if trigger.app.is_none() {
        trigger.app_equality = None;
    }

    if trigger.podcast.is_none() {
        trigger.podcast_equality = None;
    }

    if index > 0 {
        let existing = match dbif::load_trigger_from_db(&db_filepath, index) {
            Ok(exist) => exist,
            Err(e) => {
                eprintln!("** Error loading trigger: {}.\n", e);
                return (StatusCode::INTERNAL_SERVER_ERROR, "** Error loading trigger.".to_string()).into_response();
            }
        };

        trigger.position = existing.position;

        trigger.sound_file = existing.sound_file;
        trigger.sound_name = existing.sound_name;

        trigger.webhook_successful = existing.webhook_successful;
        trigger.webhook_timestamp = existing.webhook_timestamp;

        trigger.osc_successful = existing.osc_successful;
        trigger.osc_timestamp = existing.osc_timestamp;
    };

    let sound_path = &state.helipad_config.sound_path;
    let old_sound = trigger.sound_file.clone();

    //A file input left blank can be submitted as an empty file without a name
    let upload = parts.sound_file.filter(|field| {
        field.metadata.file_name.as_deref().is_some_and(|name| !name.is_empty())
    });

    if let Some(field) = upload {
        //Always use a new file, since triggers migrated from numerology can share one
        let new_filename = format!("{}.mp3", Uuid::new_v4());
        let new_path = format!("{}/{}", sound_path, new_filename);

        match std::fs::copy(field.contents.path(), &new_path) {
            Ok(0) => {
                let _ = std::fs::remove_file(&new_path);
                return (StatusCode::BAD_REQUEST, "The sound file is empty.").into_response();
            }
            Ok(_) => println!("** Wrote sound file to: {}", new_path),
            Err(e) => {
                eprintln!("** Error writing sound file {}: {}.\n", new_path, e);
                let _ = std::fs::remove_file(&new_path);
                return (StatusCode::INTERNAL_SERVER_ERROR, "** Error writing sound file.").into_response();
            }
        }

        trigger.sound_file = Some(new_filename);
        trigger.sound_name = field.metadata.file_name;
    } else if parts.sound_file_existing.is_none() {
        trigger.sound_file = None;
        trigger.sound_name = None;
    }

    let idx = match triggers::save_trigger(&db_filepath, sound_path, old_sound.as_deref(), &trigger) {
        Ok(idx) => idx,
        Err(e) => {
            eprintln!("** Error saving trigger: {}.\n", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, "** Error saving trigger.").into_response();
        }
    };

    println!("** trigger_settings_save({})", idx);

    triggers_list(&db_filepath).into_response()
}

pub async fn trigger_settings_delete(
    State(state): State<AppState>,
    Path(idx): Path<String>
) -> impl IntoResponse {

    let index = match parse_index(&idx, false) {
        Ok(index) => index,
        Err(e) => return e,
    };

    if let Err(e) = triggers::delete_trigger(&state.helipad_config.database_file_path, &state.helipad_config.sound_path, index) {
        eprintln!("** Error deleting trigger: {}.\n", e);
        return (StatusCode::INTERNAL_SERVER_ERROR, "** Error deleting trigger.");
    }

    println!("** trigger_settings_delete({})", index);

    (StatusCode::OK, "")
}

pub async fn trigger_settings_test(
    State(state): State<AppState>,
    Path(idx): Path<String>
) -> Response {
    let index = match parse_index(&idx, false) {
        Ok(index) => index,
        Err(e) => return e.into_response(),
    };

    let trigger = match dbif::load_trigger_from_db(&state.helipad_config.database_file_path, index) {
        Ok(trg) => trg,
        Err(e) => {
            eprintln!("** Error loading trigger: {}.\n", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, "Error loading trigger").into_response();
        }
    };

    println!("** Test trigger {}: Executing actions...", index);

    let mut boost_with_effects = match triggers::test_trigger(&state.helipad_config.database_file_path, &trigger).await {
        Ok(boost_with_effects) => boost_with_effects,
        Err(e) => {
            eprintln!("** Error testing trigger: {}.\n", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, "Error testing trigger").into_response();
        }
    };

    boost_with_effects.boost = boost_with_effects.boost.escaped();

    match state.ws_tx.send(WebSocketEvent(
        "boost".to_string(),
        serde_json::to_value(&boost_with_effects).unwrap()
    )) {
        Ok(_) => println!("WebSocket event sent."),
        Err(e) => eprintln!("Error sending WebSocket event: {:#?}", e)
    }

    triggers_list(&state.helipad_config.database_file_path).into_response()
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TriggerPatchForm {
    position: u64,
}

pub async fn trigger_settings_patch(
    State(state): State<AppState>,
    Path(idx): Path<String>,
    Form(params): Form<TriggerPatchForm>,
) -> Result<impl IntoResponse, (StatusCode, &'static str)> {
    let db_filepath = state.helipad_config.database_file_path;

    let index = parse_index(&idx, false)?;

    let mut trigger = match dbif::load_trigger_from_db(&db_filepath, index) {
        Ok(num) => num,
        Err(e) => {
            eprintln!("** Error loading trigger item: {}.\n", e);
            return Err((StatusCode::INTERNAL_SERVER_ERROR, "** Error loading trigger item."));
        }
    };

        trigger.position = params.position;

    match dbif::save_trigger_to_db(&db_filepath, &trigger) {
        Ok(num) => num,
        Err(e) => {
            eprintln!("** Error saving trigger item: {}.\n", e);
            return Err((StatusCode::INTERNAL_SERVER_ERROR, "** Error saving trigger item."));
        }
    };

    println!("** trigger_settings_patch({})", index);

    Ok(triggers_list(&db_filepath))
}

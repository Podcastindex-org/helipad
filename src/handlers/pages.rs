use axum::{
    extract::State,
    response::{IntoResponse, Response},
};

use crate::AppState;
use crate::template::HtmlTemplate;
use serde_json::json;

//Homepage html
pub async fn home(State(state): State<AppState>) -> Response {
    HtmlTemplate("webroot/html/home.html", &json!({"version": state.version})).into_response()
}

//Streams html
pub async fn streams(State(state): State<AppState>) -> Response {
    HtmlTemplate("webroot/html/streams.html", &json!({"version": state.version})).into_response()
}

//Sent html
pub async fn sent(State(state): State<AppState>) -> Response {
    HtmlTemplate("webroot/html/sent.html", &json!({"version": state.version})).into_response()
}

//Streams html
pub async fn settings(State(state): State<AppState>) -> Response {
    HtmlTemplate("webroot/html/settings.html", &json!({"version": state.version})).into_response()
}

use axum::{
    extract::{State, ws::WebSocket, ws::WebSocketUpgrade},
    response::Response,
};

use crate::AppState;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct WebSocketEvent(
    pub String,
    pub serde_json::Value,
);

pub async fn websocket_handler(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
) -> Response {
    ws.on_upgrade(move |socket| handle_websocket(socket, state))
}

async fn handle_websocket(mut socket: WebSocket, state: AppState) {
    let mut rx = state.ws_tx.subscribe();

    while let Ok(msg) = rx.recv().await {
        let json = serde_json::to_string(&msg).unwrap();
        if let Err(e) = socket.send(json.into()).await {
            eprintln!("Error sending message to WebSocket: {}", e);
            break;
        }
    }
}

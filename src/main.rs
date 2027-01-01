//Modules ----------------------------------------------------------------------------------------------------
//------------------------------------------------------------------------------------------------------------
use config::HelipadConfig;
use websocket::WebSocketEvent;

use drop_root::set_user_group;

use std::env;
use std::fs;
use std::path::Path;

use std::sync::Arc;
use tokio::sync::{broadcast, RwLock};

//Globals ----------------------------------------------------------------------------------------------------
//------------------------------------------------------------------------------------------------------------
mod auth;
mod btc_price;
mod config;
mod handlers;
mod http;
mod reply;
mod report;
mod routes;
mod sanitize;
mod template;
mod websocket;
mod lightning;
mod podcastindex;
mod lnaddress;
mod metadata;
mod boost;
mod deserializers;
mod triggers;
mod poller;

const REMOTE_GUID_CACHE_SIZE: usize = 20;

//Structs ----------------------------------------------------------------------------------------------------
//------------------------------------------------------------------------------------------------------------
#[derive(Clone, Debug)]
pub struct AppState {
    pub helipad_config: HelipadConfig,
    pub version: String,
    pub ws_tx: Arc<broadcast::Sender<WebSocketEvent>>,
    pub settings: Arc<RwLock<dbif::SettingsRecord>>,
}

//Main -------------------------------------------------------------------------------------------------------
//------------------------------------------------------------------------------------------------------------
#[tokio::main]
async fn main() {
    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .expect("Failed to install rustls crypto provider");

    //Get what version we are
    let version = env!("CARGO_PKG_VERSION");
    println!("Version: {}", version);
    println!("--------------------");

    //Bring in the configuration info
    let mut helipad_config = HelipadConfig::load();

    let binding = format!("0.0.0.0:{}", &helipad_config.listen_port);
    let listener = tokio::net::TcpListener::bind(&binding).await.unwrap();

    //If a "run as" user is set in the "HELIPAD_RUNAS_USER" environment variable, then switch to that user
    //and drop root privileges after we've bound to the low range socket, but before
    //we create any files so that they belong to that user
    match env::var("HELIPAD_RUNAS_USER") {
        Ok(runas_user) => {
            match set_user_group(runas_user.as_str(), "nogroup") {
                Ok(_) => {
                    println!("RunAs: {}", runas_user.as_str());
                }
                Err(e) => {
                    eprintln!("RunAs Error: {} - Check that your HELIPAD_RUNAS_USER env var is set correctly.", e);
                    std::process::exit(4);
                }
            }
        }
        Err(_) => {
            eprintln!("ALERT: Use the HELIPAD_RUNAS_USER env var to avoid running as root.");
        }
    }

    //Create the database file
    match dbif::create_database(&helipad_config.database_file_path) {
        Ok(_) => {
            println!("Database file is ready...");
        }
        Err(e) => {
            eprintln!("Database error: {:#?}", e);
            std::process::exit(3);
        }
    }

    //Create the directory to store boost sounds in
    if !Path::new(&helipad_config.sound_path).is_dir() {
        if let Err(e) = fs::create_dir_all(&helipad_config.sound_path) {
            eprintln!("Unable to create sound directory: {}", e);
        }
    }

    //Get or generate secret for JWT if password set. Tokens are signed with a key made from it and the password.
    if !helipad_config.password.is_empty() {
        helipad_config.secret = match dbif::get_or_create_jwt_secret(&helipad_config.database_file_path) {
            Ok(secret) => auth::session_key(&secret, &helipad_config.password),
            Err(e) => {
                eprintln!("Warning: Failed to get JWT secret from database: {}", e);
                return;
            }
        };
    }

    //Load initial settings from database
    let initial_settings = match dbif::load_settings_from_db(&helipad_config.database_file_path) {
        Ok(settings) => settings,
        Err(e) => {
            eprintln!("Error loading initial settings: {:#?}", e);
            dbif::SettingsRecord {
                show_received_sats: false,
                show_split_percentage: false,
                hide_boosts: false,
                hide_boosts_below: None,
                play_pew: true,
                custom_pew_file: None,
                resolve_nostr_refs: true,
                show_hosted_wallet_ids: false,
                show_lightning_invoices: true,
                fetch_metadata: true,
                metadata_whitelist: "".to_string(),
                auto_expand_boost_gifs: false,
            }
        }
    };
    let shared_settings = Arc::new(RwLock::new(initial_settings));

    //App State
    let state = AppState {
        helipad_config: helipad_config.clone(),
        version: version.to_string(),
        ws_tx: Arc::new(broadcast::Sender::new(100)),
        settings: shared_settings.clone(),
    };

    //Start the polling thread.  This thread will poll for balance and payments every few seconds
    //and subscribe to new incoming invoices.
    tokio::spawn(poller::poller(helipad_config.clone(), state.ws_tx.clone()));
    tokio::spawn(poller::subscribe_invoices(helipad_config.clone(), state.ws_tx.clone(), shared_settings.clone()));

    let app = routes::router(state);

    println!("\nHelipad is listening on http://{}", binding);
    axum::serve(listener, app).await.unwrap();
}

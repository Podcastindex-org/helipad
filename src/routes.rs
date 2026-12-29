use axum::{
    http::{Method, header, HeaderValue as AxumHeaderValue},
    middleware,
    routing::{get, post, delete, patch, any},
    Router,
};

use tower::ServiceBuilder;
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};
use tower_http::set_header::SetResponseHeaderLayer;

use crate::{auth, websocket, AppState};
use crate::handlers::{api, pages, reports, settings};

const WEBROOT_PATH_IMAGE: &str = "webroot/image";
const WEBROOT_PATH_STYLE: &str = "webroot/style";
const WEBROOT_PATH_SCRIPT: &str = "webroot/script";

//Build the app with all of its routes and middleware
pub fn router(state: AppState) -> Router {
    // authed routes (if password set)
    let authed_routes = Router::new()
        .route("/", get(pages::home))
        .route("/streams", get(pages::streams))
        .route("/sent", get(pages::sent))
        .route("/settings", get(pages::settings))
        .route("/numerology.json", get(api::numerology_json))

        .route("/settings/general", get(settings::general_settings_load))
        .route("/settings/general", post(settings::general_settings_save))

        .route("/settings/numerology", get(settings::numerology_settings_list))
        .route("/settings/numerology/reset", get(settings::numerology_settings_reset))
        .route("/settings/numerology/reset", post(settings::numerology_settings_do_reset))
        .route("/settings/numerology/{idx}", patch(settings::numerology_settings_patch))
        .route("/settings/numerology/{idx}", get(settings::numerology_settings_load))
        .route("/settings/numerology/{idx}", post(settings::numerology_settings_save))
        .route("/settings/numerology/{idx}", delete(settings::numerology_settings_delete))

        .route("/settings/triggers", get(settings::trigger_settings_list))
        .route("/settings/triggers/{idx}", patch(settings::trigger_settings_patch))
        .route("/settings/triggers/{idx}", get(settings::trigger_settings_load))
        .route("/settings/triggers/{idx}", post(settings::trigger_settings_save))
        .route("/settings/triggers/{idx}", delete(settings::trigger_settings_delete))
        .route("/settings/triggers/{idx}/test", post(settings::trigger_settings_test))

        .route("/settings/report/podcasts", get(reports::report_podcasts_list))
        .route("/settings/report/generate", post(reports::report_generate))

        .route("/csv", get(reports::csv_export_boosts))

        // public api (cors all origins)
        .nest("/api/v1", Router::new()
            .route("/node_info", get(api::api_v1_node_info))
            .route("/settings", get(api::api_v1_settings))
            .route("/boosts", get(api::api_v1_boosts))
            .route("/balance", get(api::api_v1_balance))
            .route("/streams", get(api::api_v1_streams))
            .route("/sent", get(api::api_v1_sent))
            .route("/index", get(api::api_v1_index))
            .route("/sent_index", get(api::api_v1_sent_index))
            .route("/podcasts", get(api::api_v1_podcasts))
            .route("/sent_podcasts", get(api::api_v1_sent_podcasts))
            .route("/ws", any(websocket::websocket_handler))

            // allow all origins to GET from public api
            .route_layer(CorsLayer::new().allow_methods([Method::GET]).allow_origin(Any))
        )

        // protected api
        .route("/api/v1/reply", post(api::api_v1_reply))
        .route("/api/v1/mark_replied", post(api::api_v1_mark_replied))
        .route("/api/v1/fetch_metadata/{idx}", post(api::api_v1_fetch_metadata))

        // require auth for above routes
        .route_layer(middleware::from_fn_with_state(state.clone(), auth::auth_middleware));

    Router::new()
        .merge(authed_routes)

        // login page
        .route("/login", get(auth::login).post(auth::handle_login))

        // api login endpoint
        .route("/api/v1/login", post(auth::api_v1_login))

        // static assets
        .nest_service("/image", ServeDir::new(WEBROOT_PATH_IMAGE))
        .nest_service("/script", ServeDir::new(WEBROOT_PATH_SCRIPT))
        .nest_service("/style", ServeDir::new(WEBROOT_PATH_STYLE))
        .nest_service(
            "/sound",
            ServiceBuilder::new()
                .layer(SetResponseHeaderLayer::overriding(
                    header::CACHE_CONTROL,
                    AxumHeaderValue::from_static("no-cache")
                ))
                .service(ServeDir::new(&state.helipad_config.sound_path))
        )

        .nest_service("/pew.mp3", ServeFile::new("webroot/extra/pew.mp3"))
        .nest_service("/favicon.ico", ServeFile::new("webroot/extra/favicon.ico"))
        .nest_service(
            "/apps.json",
            ServiceBuilder::new()
                .layer(SetResponseHeaderLayer::overriding(
                    header::CACHE_CONTROL,
                    AxumHeaderValue::from_static("no-cache")
                ))
                .service(ServeFile::new("webroot/extra/apps.json"))
        )

        // Reject inline scripts and event handlers. style-src keeps 'unsafe-inline'
        // because the templates use style attributes, which cannot execute script.
        .layer(SetResponseHeaderLayer::if_not_present(
            header::CONTENT_SECURITY_POLICY,
            AxumHeaderValue::from_static(concat!(
                "default-src 'self'; ",
                "script-src 'self'; ",
                "object-src 'none'; ",
                "base-uri 'none'; ",
                "frame-ancestors 'none'; ",
                "form-action 'self'; ",
                "style-src 'self' 'unsafe-inline'; ",
                "img-src 'self' data: https:; ",
                "media-src 'self'; ",
                "connect-src 'self' https: wss:"
            )),
        ))

        .layer(middleware::from_fn(auth::reject_cross_origin_changes))

        .with_state(state)
}

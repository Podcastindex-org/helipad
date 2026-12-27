use axum::{
    extract::{Form, Request, State},
    http::{header, StatusCode},
    middleware::Next,
    response::{Json, Redirect, IntoResponse, Response},
};

use axum_extra::extract::cookie::{CookieJar, Cookie};

use chrono::{TimeDelta, Utc};
use crate::AppState;
use crate::template::HtmlTemplate;
use jsonwebtoken::{Algorithm, Header, DecodingKey, EncodingKey, Validation};
use serde::{Deserialize, Serialize};
use serde_json::json;

// JWT session times
const JWT_SESSION_HOURS: i64 = 1;             // 1 hour for normal login
const JWT_LONG_SESSION_HOURS: i64 = 30 * 24;  // 30 days for "stay logged in"

//Compare two byte strings in time independent of where they differ, so login
//timing doesn't leak how much of the password matched
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false; // length is not secret
    }

    let mut diff: u8 = 0;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }

    diff == 0
}

//Structs and Enums ------------------------------------------------------------------------------------------
#[derive(Debug, Serialize, Deserialize)]
struct JwtClaims {
   // sub: String,
   iat: usize,
   exp: usize,
   long_lived: Option<bool>, // true if "stay logged in" was selected
}

fn verify_jwt_cookie(jar: &CookieJar, secret: &String) -> Option<JwtClaims> {
    if secret.is_empty() {
        return None; // no secret
    }

    let jwt = match jar.get("HELIPAD_JWT") {
        Some(jwt) => jwt.value_trimmed(),
        None => {
            eprintln!("No HELIPAD_JWT cookie found");
            return None; // no cookie
        }
    };

    let token = match jsonwebtoken::decode::<JwtClaims>(jwt, &DecodingKey::from_secret(secret.as_ref()), &Validation::new(Algorithm::HS256)) {
        Ok(token) => token,
        Err(_) => {
            eprintln!("Unable to decode HELIPAD_JWT cookie");
            return None;
        }
    };

    let timestamp = Utc::now().timestamp() as usize;

    if token.claims.exp <= timestamp {
        eprintln!("Expired HELIPAD_JWT cookie");
        return None; // expired
    }

    Some(token.claims)
}

fn verify_jwt_header(req: &Request, secret: &String) -> Option<JwtClaims> {
    if secret.is_empty() {
        return None; // no secret
    }

    let authorization = match req.headers().get(header::AUTHORIZATION) {
        Some(val) => val.to_str().unwrap_or(""),
        None => {
            eprintln!("No authorization header found");
            return None; // no authorization header
        }
    };

    if !authorization.starts_with("Bearer ") {
        eprintln!("Invalid authorization header: not a bearer token");
        return None; // not a bearer token
    }

    let jwt = match authorization.split("Bearer ").nth(1) {
        Some(jwt) => jwt,
        None => {
            eprintln!("No JWT found in authorization header");
            return None; // no JWT
        }
    };

    let token = match jsonwebtoken::decode::<JwtClaims>(jwt, &DecodingKey::from_secret(secret.as_ref()), &Validation::new(Algorithm::HS256)) {
        Ok(token) => token,
        Err(_) => {
            eprintln!("Unable to decode authorization JWT");
            return None;
        }
    };

    let timestamp = Utc::now().timestamp() as usize;

    if token.claims.exp <= timestamp {
        eprintln!("Expired authorization JWT");
        return None; // expired
    }

    Some(token.claims)
}

fn new_jwt_token(secret: String, long_lived: bool, duration_hours: i64) -> String {
    let iat = Utc::now().timestamp();
    let exp = Utc::now()
        .checked_add_signed(TimeDelta::try_hours(duration_hours).unwrap())
        .expect("invalid timestamp")
        .timestamp();

    let my_claims = JwtClaims {
        iat: iat as usize,
        exp: exp as usize,
        long_lived: Some(long_lived),
    };

    return jsonwebtoken::encode(&Header::default(), &my_claims, &EncodingKey::from_secret(secret.as_ref())).unwrap();
}

fn new_jwt_cookie(secret: String, long_lived: bool) -> Cookie<'static> {
    let duration_hours = if long_lived {
        JWT_LONG_SESSION_HOURS
    } else {
        JWT_SESSION_HOURS
    };

    let jwt = new_jwt_token(secret, long_lived, duration_hours);

    return Cookie::build(("HELIPAD_JWT", jwt))
        .path("/")
        .max_age(cookie::time::Duration::seconds(duration_hours * 3600))
        .secure(false) // Do not require HTTPS.
        .http_only(true)
        .same_site(cookie::SameSite::Lax)
        .build();
}

pub async fn auth_middleware(
    State(state): State<AppState>,
    jar: CookieJar,
    req: Request,
    next: Next,
) -> Response {

    if state.helipad_config.password.is_empty() {
        return next.run(req).await; // no password required
    }

    let path = req.uri().path();

    if path == "/login" || path == "/api/v1/login" || path.starts_with("/script") || path.starts_with("/style") {
        return next.run(req).await; // no password required for certain paths
    }

    if let Some(claims) = verify_jwt_cookie(&jar, &state.helipad_config.secret) {
        // valid jwt: refresh and add to response
        let resp = next.run(req).await;
        let long_lived = claims.long_lived.unwrap_or(false);
        let cookie = new_jwt_cookie(state.helipad_config.secret, long_lived);
        let jar = jar.add(cookie);
        return (jar, resp).into_response();
    }

    if let Some(_) = verify_jwt_header(&req, &state.helipad_config.secret) {
        // valid jwt
        return next.run(req).await.into_response();
    }

    let ctype = match req.headers().get(header::CONTENT_TYPE) {
        Some(val) => val.to_str().unwrap_or(""),
        None => "",
    };

    // login required
    if path.starts_with("/api/v1") || ctype.starts_with("application/json") {
        return (StatusCode::FORBIDDEN, "Not logged in").into_response(); // json response
    }

    Redirect::to("/login").into_response() // redirect to login
}

//Login html
#[derive(Debug, Serialize, Deserialize)]
pub struct LoginForm {
    password: String,
    stay_logged_in: Option<String>,
}

pub async fn login(State(state): State<AppState>) -> Response {
    if state.helipad_config.password.is_empty() {
        return Redirect::to("/").into_response(); // no password required
    }

    HtmlTemplate("webroot/html/login.html", json!({"message": ""})).into_response()
}

pub async fn handle_login(
    State(state): State<AppState>,
    jar: CookieJar,
    Form(post_vars): Form<LoginForm>,
) -> Response {
    if constant_time_eq(state.helipad_config.password.as_bytes(), post_vars.password.as_bytes()) {
        let stay_logged_in = post_vars.stay_logged_in.is_some();
        let cookie = new_jwt_cookie(state.helipad_config.secret, stay_logged_in);
        let jar = jar.add(cookie);
        let resp = Redirect::to("/");
        return (jar, resp).into_response();
    }

    HtmlTemplate("webroot/html/login.html", json!({
        "version": state.version,
        "message": "Bad password",
    })).into_response()
}

//API - authenticate and return JWT token for API clients
pub async fn api_v1_login(
    State(state): State<AppState>,
    Json(post_vars): Json<LoginForm>,
) -> Response {

    if state.helipad_config.password.is_empty() {
        let resp = json!({
            "success": true,
            "message": "No password required",
        });
        return (StatusCode::OK, Json(resp)).into_response();
    }

    if constant_time_eq(state.helipad_config.password.as_bytes(), post_vars.password.as_bytes()) {
        let stay_logged_in = post_vars.stay_logged_in.is_some();
        let cookie = new_jwt_cookie(state.helipad_config.secret, stay_logged_in);
        let resp = json!({
            "success": true,
            "message": "Login successful",
            "token": cookie.clone().value().to_string(),
        });
        return (StatusCode::OK, Json(resp)).into_response();
    }

    let resp = json!({
        "success": false,
        "message": "Invalid password",
    });
    return (StatusCode::UNAUTHORIZED, Json(resp)).into_response();
}
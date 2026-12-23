use std::error::Error;
use std::time::Duration;

pub const MAX_RESPONSE_BYTES: usize = 1024 * 1024;

//Limit for requests that boost processing or a page load waits on
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// Read a response body as text, up to MAX_RESPONSE_BYTES.
pub async fn read_body(mut response: reqwest::Response) -> Result<String, Box<dyn Error>> {
    let mut body = Vec::new();

    while let Some(chunk) = response.chunk().await? {
        if body.len() + chunk.len() > MAX_RESPONSE_BYTES {
            return Err("Response body too large".into());
        }
        body.extend_from_slice(&chunk);
    }

    // serde_json doesn't accept a byte order mark
    let body = body.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&body);
    Ok(String::from_utf8_lossy(body).into_owned())
}

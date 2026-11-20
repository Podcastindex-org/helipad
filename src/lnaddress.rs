use serde::{Serialize, Deserialize, Deserializer, de::{self, DeserializeOwned}};
use std::error::Error;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;
use reqwest;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::redirect::Policy;
use url::{Host, Url};
use urlencoding::encode as url_encode;
use serde_json::{json, Value};

const MAX_REDIRECTS: usize = 5;
const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_PRINTED_CHARS: usize = 500;

pub enum LnAddress {
    Keysend(KeysendAddress),
    Lnurlp(LnurlpAddress),
    None, // no LnAddress
}

impl LnAddress {
    pub async fn resolve(address: String, custom_key: Option<u64>, custom_value: Option<String>) -> Result<LnAddress, Box<dyn Error>> {
        if !address.contains('@') {
            return Ok(LnAddress::Keysend(KeysendAddress::new(&address, custom_key, custom_value)?));
        }

        // A broken keysend endpoint shouldn't stop us from trying lnurlp
        let keysend_error = match KeysendAddress::resolve(&address).await {
            Ok(Some(data)) => return Ok(LnAddress::Keysend(data)),
            Ok(None) => None,
            Err(e) => {
                eprintln!("Keysend lookup failed for {}: {}", printable(&address), e);
                Some(e.to_string())
            }
        };

        if let Some(data) = LnurlpAddress::resolve(&address).await? {
            return Ok(LnAddress::Lnurlp(data));
        }

        match keysend_error {
            Some(e) => Err(e.into()),
            None => Ok(LnAddress::None),
        }
    }
}

pub struct KeysendAddress {
    pub pubkey: String,
    pub custom_key: Option<u64>,
    pub custom_value: Option<String>,
}

impl KeysendAddress {
    pub fn new(pubkey: &str, custom_key: Option<u64>, custom_value: Option<String>) -> Result<Self, Box<dyn Error>> {
        if !is_valid_pubkey(pubkey) {
            return Err(format!("Invalid keysend pubkey: {}", printable(pubkey)).into());
        }

        // the node clients only decode lowercase hex
        Ok(Self { pubkey: pubkey.to_ascii_lowercase(), custom_key, custom_value })
    }

    pub async fn resolve(address: &str) -> Result<Option<KeysendAddress>, Box<dyn Error>> {
        let url = well_known_url(address, "keysend")?;
        let Some(text) = fetch_endpoint(url).await? else {
            return Ok(None); // 404 - doesn't exist
        };

        let data: KeysendAddressResponse = parse_response(&text)?;

        let custom_data = data.custom_data.unwrap_or_default();

        println!("Keysend {}: pubkey={}", printable(address), printable(&data.pubkey));
        if let Some(item) = custom_data.first() {
            println!("  {}={}", printable(&item.custom_key), printable(&item.custom_value));
        }

        // assume the first custom key/value pair is the wallet
        let (custom_key, custom_value) = match custom_data.first() {
            Some(item) => {
                (Some(item.custom_key.parse::<u64>()?), Some(item.custom_value.clone()))
            }
            None => {
                (None, None)
            }
        };

        Ok(Some(KeysendAddress::new(&data.pubkey, custom_key, custom_value)?))
    }
}

pub struct LnurlpAddress {
    pub comment_allowed: u32,
    pub callback: String,
    pub min_sendable: u64,
    pub max_sendable: u64,
    pub payer_data: Option<LnurlpPayerData>,
}

impl LnurlpAddress {
    pub async fn resolve(address: &str) -> Result<Option<LnurlpAddress>, Box<dyn Error>> {
        let url = well_known_url(address, "lnurlp")?;
        let Some(text) = fetch_endpoint(url).await? else {
            return Ok(None); // 404 - doesn't exist
        };

        let data: LnurlpResponse = parse_response(&text)?;

        let comment_allowed = data.comment_allowed.unwrap_or(0);

        println!(
            "Lnurlp {}: callback={} min_sendable={} max_sendable={} comment_allowed={}",
            printable(address), printable(&data.callback), data.min_sendable, data.max_sendable, comment_allowed
        );

        Ok(Some(LnurlpAddress {
            comment_allowed,
            callback: data.callback,
            min_sendable: data.min_sendable,
            max_sendable: data.max_sendable,
            payer_data: data.payer_data,
        }))
    }

    pub async fn request_invoice(self, sats: u64, comment: String, sender_name: String) -> Result<Option<String>, Box<dyn Error>> {
        let msats = sats.checked_mul(1000).ok_or("Amount is too large")?;

        if msats > self.max_sendable {
            return Err(format!("Amount is greater than max sendable: {}", self.max_sendable / 1000).into());
        }

        if msats < self.min_sendable {
            return Err(format!("Amount is less than min sendable: {}", self.min_sendable.div_ceil(1000)).into());
        }

        let comment = truncate_chars(&comment, self.comment_allowed as usize);
        let wants_name = self.payer_data.as_ref().is_some_and(|pd| pd.name.is_some());
        let url = callback_url(&self.callback, msats, &comment, wants_name.then_some(sender_name.as_str()))?;

        println!("Lnurlp Callback URL: {}", printable(url.as_str()));

        let text = fetch_endpoint(url).await?.ok_or("HTTP error: 404 Not Found")?;
        let data: LnurlpCallbackResponse = parse_response(&text)?;

        println!("Lnurlp Callback: pr={}", printable(data.pr.as_deref().unwrap_or("none")));

        Ok(data.pr)
    }

}


// Response types
#[derive(Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct KeysendAddressResponse {
    pubkey: String,
    custom_data: Option<Vec<KeysendAddressCustomData>>, // missing when the node has no custom records
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct KeysendAddressCustomData {
    #[serde(deserialize_with = "de_string_or_number")]
    custom_key: String,
    #[serde(deserialize_with = "de_string_or_number")]
    custom_value: String,
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct LnurlpResponse {
    comment_allowed: Option<u32>,
    callback: String,
    min_sendable: u64,
    max_sendable: u64,
    payer_data: Option<LnurlpPayerData>,
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LnurlpPayerData {
    name: Option<Value>, // only set when the server accepts a name
}

#[derive(Serialize, Deserialize, Debug)]
struct LnurlpCallbackResponse {
    pr: Option<String>,
}

// Errors are {"status": "ERROR", "reason": "..."}. Successful lnurl responses can omit the status.
#[derive(Deserialize)]
struct ResponseStatus {
    status: Option<String>,
    reason: Option<String>,
}

// Helper functions

/// Accept a JSON string or number. Anything else is an error, because paying a
/// shared node without the right custom record would lose the payment.
fn de_string_or_number<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    match Value::deserialize(deserializer)? {
        Value::String(s) => Ok(s),
        Value::Number(n) => Ok(n.to_string()),
        _ => Err(de::Error::custom("expected a string or number")),
    }
}

fn well_known_url(address: &str, kind: &str) -> Result<Url, Box<dyn Error>> {
    let (username, hostname) = address.split_once('@')
        .ok_or("Invalid lightning address format")?;

    // Url::parse would resolve "." and ".." as path segments
    if matches!(username, "" | "." | "..") {
        return Err("Invalid lightning address format".into());
    }

    // Host::parse rejects URL delimiters and converts international domains to punycode
    let Ok(Host::Domain(domain)) = Host::parse(hostname) else {
        return Err("Invalid lightning address format".into());
    };

    Ok(Url::parse(&format!("https://{}/.well-known/{}/{}", domain, kind, url_encode(username)))?)
}

/// Add the payment parameters to a callback URL, keeping any query string it already has.
/// Spaces are sent as %20 because not every server decodes `+` as a space.
fn callback_url(callback: &str, msats: u64, comment: &str, payer_name: Option<&str>) -> Result<Url, Box<dyn Error>> {
    let mut url = Url::parse(callback)?;
    let mut query = match url.query() {
        Some(existing) if !existing.is_empty() => format!("{}&amount={}", existing, msats),
        _ => format!("amount={}", msats),
    };

    if !comment.is_empty() {
        query.push_str(&format!("&comment={}", url_encode(comment)));
    }

    if let Some(name) = payer_name {
        query.push_str(&format!("&payerdata={}", url_encode(&json!({"name": name}).to_string())));
    }

    url.set_query(Some(&query));
    Ok(url)
}

/// Parse a JSON response, returning the server's reason if it reports an error.
fn parse_response<T: DeserializeOwned>(text: &str) -> Result<T, Box<dyn Error>> {
    let status: ResponseStatus = serde_json::from_str(text)?;

    if status.status.is_some_and(|s| s.eq_ignore_ascii_case("ERROR")) {
        let reason = status.reason.unwrap_or_else(|| "Unknown error".into());
        return Err(format!("Lightning address error: {}", printable(&reason)).into());
    }

    Ok(serde_json::from_str(text)?)
}

fn is_valid_pubkey(pubkey: &str) -> bool {
    pubkey.len() == 66
        && (pubkey.starts_with("02") || pubkey.starts_with("03"))
        && pubkey.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Shorten untrusted text and replace its control characters so it's safe to print.
fn printable(text: &str) -> String {
    let mut printed: String = text.chars()
        .take(MAX_PRINTED_CHARS)
        .map(|c| if c.is_control() { char::REPLACEMENT_CHARACTER } else { c })
        .collect();

    if text.chars().nth(MAX_PRINTED_CHARS).is_some() {
        printed.push_str("...");
    }

    printed
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

/// Only allow https URLs on the default port with a domain name, not an IP address.
/// The addresses a domain resolves to are checked at connect time by `PublicOnlyResolver`.
fn check_url(url: &Url) -> Result<(), String> {
    let is_domain = matches!(url.host(), Some(Host::Domain(_)));

    // port() is None for the scheme's default port, even when given explicitly
    let is_default_port = url.port().is_none();

    if url.scheme() == "https" && url.username().is_empty() && url.password().is_none() && is_domain && is_default_port {
        Ok(())
    } else {
        Err(format!("URL is not allowed: {}", printable(url.as_str())))
    }
}

fn is_public_ip(ip: IpAddr) -> bool {
    let v6 = match ip {
        IpAddr::V4(v4) => return !matches!(v4.octets(),
            [0 | 10 | 127 | 224..=255, ..]                            // this network, private, loopback, multicast, reserved
            | [172, 16..=31, ..] | [192, 168, ..]                     // private
            | [100, 64..=127, ..] | [169, 254, ..]                    // CGNAT, link local
            | [192, 0, 0 | 2, _] | [198, 18..=19, ..]                 // IETF, documentation, benchmarking
            | [198, 51, 100, _] | [203, 0, 113, _]                    // documentation
            | [192, 88, 99, _]                                        // deprecated 6to4 relay
        ),
        IpAddr::V6(v6) => v6,
    };

    // IPv6 addresses that embed an IPv4 address are only as public as that address
    let embedded_v4 = match v6.segments() {
        [0x64, 0xff9b, 0, 0, 0, 0, hi, lo] | [0x2002, hi, lo, ..] => Some(Ipv4Addr::from((hi as u32) << 16 | lo as u32)), // NAT64, 6to4
        _ => v6.to_ipv4_mapped(),
    };

    match embedded_v4 {
        Some(v4) => is_public_ip(v4.into()),
        // Global unicast (2000::/3), except special-purpose ranges
        None => matches!(v6.segments(), [0x2000..=0x3fff, ..]) && !matches!(v6.segments(),
            [0x2001, 0..=0x1ff, ..]                                   // IETF, including Teredo and benchmarking
            | [0x2001, 0xdb8, ..] | [0x3fff, 0..=0xfff, ..]           // documentation
        ),
    }
}

struct PublicOnlyResolver;

impl Resolve for PublicOnlyResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_string();

        Box::pin(async move {
            let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), 0))
                .await?
                .filter(|addr| is_public_ip(addr.ip()))
                .collect();

            if addrs.is_empty() {
                return Err(format!("{} does not resolve to a public address", host).into());
            }

            Ok(Box::new(addrs.into_iter()) as Addrs)
        })
    }
}

fn redirect_policy() -> Policy {
    Policy::custom(|attempt| match check_url(attempt.url()) {
        Ok(()) => Policy::limited(MAX_REDIRECTS).redirect(attempt),
        Err(e) => attempt.error(e),
    })
}

fn http_client() -> reqwest::Result<reqwest::Client> {
    // Proxies are disabled because the proxy would resolve hostnames itself,
    // bypassing PublicOnlyResolver.
    reqwest::Client::builder()
        .user_agent(concat!("Helipad/", env!("CARGO_PKG_VERSION")))
        .timeout(REQUEST_TIMEOUT)
        .no_proxy()
        .dns_resolver(Arc::new(PublicOnlyResolver))
        .redirect(redirect_policy())
        .build()
}

async fn fetch_endpoint(url: Url) -> Result<Option<String>, Box<dyn Error>> {
    check_url(&url)?;

    let response = http_client()?.get(url).send().await?;

    // Return None for 404 (endpoint doesn't exist)
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }

    // Return error for other non-success statuses
    if !response.status().is_success() {
        return Err(format!("HTTP error: {}", response.status()).into());
    }

    Ok(Some(read_body(response).await?))
}

async fn read_body(mut response: reqwest::Response) -> Result<String, Box<dyn Error>> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncates_multibyte_comment_without_panicking() {
        assert_eq!(truncate_chars("héllo⚡world", 6), "héllo⚡");
        assert_eq!(truncate_chars("⚡⚡⚡", 1), "⚡");
        assert_eq!(truncate_chars("abc", 0), "");
        assert_eq!(truncate_chars("abc", 10), "abc");
    }

    #[test]
    fn rejects_non_public_ips() {
        for ip in [
            "127.0.0.1", "10.1.2.3", "172.16.0.1", "192.168.1.1", "169.254.169.254",
            "100.64.0.1", "0.0.0.0", "255.255.255.255", "::1", "::", "fd00::1", "fe80::1",
            "::ffff:127.0.0.1", "::ffff:10.0.0.1", "64:ff9b::7f00:1", "2002:7f00:1::",
            "64:ff9b:1:a00:0:100:808:808", "2001:0:1::1", "::8.8.8.8", "2001:2::1", "2001:db8::1", "3fff::1", "192.88.99.1",
        ] {
            assert!(!is_public_ip(ip.parse().unwrap()), "{} should not be public", ip);
        }

        for ip in ["8.8.8.8", "1.1.1.1", "2606:4700:4700::1111", "2001:4860:4860::8888", "64:ff9b::808:808"] {
            assert!(is_public_ip(ip.parse().unwrap()), "{} should be public", ip);
        }
    }

    #[test]
    fn check_url_rejects_unsafe_urls() {
        for url in [
            "http://example.com/cb",
            "https://127.0.0.1/cb",
            "https://8.8.8.8/cb",
            "https://[2606:4700:4700::1111]/cb",
            "https://2130706433/cb",
            "https://0x7f000001/cb",
            "https://[::1]/cb",
            "https://169.254.169.254/latest/meta-data",
            "https://user:pass@example.com/cb",
            "https://example.com:8443/cb",
            "https://example.com:22/cb",
            "file:///etc/passwd",
        ] {
            assert!(check_url(&Url::parse(url).unwrap()).is_err(), "{} should be rejected", url);
        }

        for url in ["https://example.com/lnurlp/cb?id=1", "https://example.com:443/cb"] {
            assert!(check_url(&Url::parse(url).unwrap()).is_ok(), "{} should be allowed", url);
        }
    }

    #[test]
    fn well_known_url_rejects_malformed_hostnames() {
        for address in [
            "alice@127.0.0.1",
            "alice@8.8.8.8",
            "alice@example.com:8080",
            "alice@example.com/evil",
            "alice@evil.com#@example.com",
            "alice@[::1]",
            "@example.com",
            "alice@",
            ".@example.com",
            "..@example.com",
        ] {
            let rejected = well_known_url(address, "lnurlp").map_or(true, |url| check_url(&url).is_err());
            assert!(rejected, "{} should be rejected", address);
        }

        let url = well_known_url("alice@example.com", "lnurlp").unwrap();
        assert_eq!(url.as_str(), "https://example.com/.well-known/lnurlp/alice");

        let url = well_known_url("alice@bücher.example", "lnurlp").unwrap();
        assert_eq!(url.as_str(), "https://xn--bcher-kva.example/.well-known/lnurlp/alice");
    }

    #[tokio::test]
    async fn resolver_rejects_localhost() {
        let name: Name = "localhost".parse().unwrap();
        assert!(PublicOnlyResolver.resolve(name).await.is_err());
    }

    #[test]
    fn callback_url_keeps_query_and_encodes_spaces() {
        let url = callback_url("https://example.com/cb?id=a+b", 21000, "great show & more", Some("John Doe")).unwrap();
        assert_eq!(
            url.as_str(),
            "https://example.com/cb?id=a+b&amount=21000&comment=great%20show%20%26%20more&payerdata=%7B%22name%22%3A%22John%20Doe%22%7D"
        );

        let url = callback_url("https://example.com/cb", 1000, "", None).unwrap();
        assert_eq!(url.as_str(), "https://example.com/cb?amount=1000");
    }

    #[test]
    fn parses_responses_with_and_without_status() {
        for status in ["", r#""status": "OK","#] {
            let text = format!(r#"{{{} "callback": "https://example.com/cb", "minSendable": 1000, "maxSendable": 2000}}"#, status);
            assert!(parse_response::<LnurlpResponse>(&text).is_ok(), "{}", text);
        }

        let text = r#"{"status": "ERROR", "reason": "No such\nuser"}"#;
        let error = parse_response::<LnurlpResponse>(text).unwrap_err().to_string();
        assert_eq!(error, "Lightning address error: No such\u{fffd}user");
        assert!(parse_response::<LnurlpCallbackResponse>(text).is_err());
    }

    #[test]
    fn validates_pubkeys() {
        assert!(is_valid_pubkey(&format!("02{}", "aB".repeat(32))));

        for pubkey in ["", "02ab", &format!("04{}", "ab".repeat(32)), &format!("02{}", "zz".repeat(32))] {
            assert!(!is_valid_pubkey(pubkey), "{} should be invalid", pubkey);
        }
    }

    #[tokio::test]
    async fn resolves_raw_pubkeys() {
        let address = format!("02{}", "AB".repeat(32));
        match LnAddress::resolve(address.clone(), Some(696969), Some("abc".into())).await.unwrap() {
            LnAddress::Keysend(keysend) => {
                assert_eq!(keysend.pubkey, address.to_lowercase());
                assert_eq!(keysend.custom_key, Some(696969));
                assert_eq!(keysend.custom_value.as_deref(), Some("abc"));
            }
            _ => panic!("expected a keysend address"),
        }

        assert!(LnAddress::resolve("ab".repeat(32), None, None).await.is_err());
    }

    #[test]
    fn parses_keysend_responses_without_optional_fields() {
        for text in [
            r#"{"pubkey": "02ab"}"#,
            r#"{"pubkey": "02ab", "customData": null}"#,
            r#"{"status": "OK", "tag": "keysend", "pubkey": "02ab", "customData": []}"#,
        ] {
            let data = parse_response::<KeysendAddressResponse>(text).unwrap();
            assert!(data.custom_data.unwrap_or_default().is_empty(), "{}", text);
        }

    }

    #[test]
    fn parses_custom_records_as_strings_or_numbers() {
        let parse = |key: &str, value: &str| {
            let text = format!(r#"{{"pubkey": "02ab", "customData": [{{"customKey": {}, "customValue": {}}}]}}"#, key, value);
            parse_response::<KeysendAddressResponse>(&text)
        };

        for (key, value) in [(r#""696969""#, r#""123""#), ("696969", "123")] {
            let custom_data = parse(key, value).unwrap().custom_data.unwrap();
            assert_eq!(custom_data[0].custom_key, "696969");
            assert_eq!(custom_data[0].custom_value, "123");
        }

        assert!(parse("null", r#""123""#).is_err());
        assert!(parse("696969", "null").is_err());
    }

    #[test]
    fn parses_lnurlp_responses_with_null_fields() {
        let text = r#"{
            "callback": "https://example.com/cb", "minSendable": 1000, "maxSendable": 2000,
            "tag": null, "metadata": null, "commentAllowed": null, "nostrPubkey": null, "allowsNostr": null,
            "payerData": {"name": {"mandatory": null}, "email": null}
        }"#;
        let data = parse_response::<LnurlpResponse>(text).unwrap();
        assert_eq!(data.comment_allowed, None);
        assert!(data.payer_data.unwrap().name.is_some());

        let text = text.replace(r#"{"mandatory": null}"#, "null");
        assert!(parse_response::<LnurlpResponse>(&text).unwrap().payer_data.unwrap().name.is_none());
    }

    #[test]
    fn printable_shortens_and_strips_control_characters() {
        assert_eq!(printable("a\x1b[31m\nb"), "a\u{fffd}[31m\u{fffd}b");
        assert_eq!(printable(&"x".repeat(MAX_PRINTED_CHARS + 1)), format!("{}...", "x".repeat(MAX_PRINTED_CHARS)));
    }

    #[tokio::test]
    async fn request_invoice_checks_limits_in_msats() {
        for (sats, expected) in [
            (1, "Amount is less than min sendable: 2"),
            (4, "Amount is greater than max sendable: 3"),
            (u64::MAX, "Amount is too large"),
        ] {
            let addr = LnurlpAddress {
                comment_allowed: 0,
                callback: "https://example.com/cb".into(),
                min_sendable: 1500,
                max_sendable: 3000,
                payer_data: None,
            };
            let error = addr.request_invoice(sats, "".into(), "".into()).await.unwrap_err();
            assert_eq!(error.to_string(), expected);
        }
    }

    // Serve one raw HTTP response and fetch it without the public address checks
    async fn get_raw_response(raw: Vec<u8>) -> reqwest::Result<reqwest::Response> {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());

        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let _ = socket.read(&mut [0; 4096]).await;
            let _ = socket.write_all(&raw).await;
        });

        reqwest::Client::builder().no_proxy().redirect(redirect_policy()).build()?.get(url).send().await
    }

    fn raw_response(body: &[u8]) -> Vec<u8> {
        let mut raw = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len()).into_bytes();
        raw.extend_from_slice(body);
        raw
    }

    #[tokio::test]
    async fn read_body_tolerates_bom_and_invalid_utf8() {
        let response = get_raw_response(raw_response(b"\xEF\xBB\xBF{\"a\": \"\xE9\"}")).await.unwrap();
        assert_eq!(read_body(response).await.unwrap(), "{\"a\": \"\u{fffd}\"}");
    }

    #[tokio::test]
    async fn read_body_rejects_large_responses() {
        let response = get_raw_response(raw_response(&vec![b'x'; MAX_RESPONSE_BYTES])).await.unwrap();
        assert_eq!(read_body(response).await.unwrap().len(), MAX_RESPONSE_BYTES);

        let response = get_raw_response(raw_response(&vec![b'x'; MAX_RESPONSE_BYTES + 1])).await.unwrap();
        assert_eq!(read_body(response).await.unwrap_err().to_string(), "Response body too large");
    }

    #[tokio::test]
    async fn redirects_to_blocked_urls_are_rejected() {
        for location in ["https://127.0.0.1/", "http://example.com/", "https://example.com:8443/"] {
            let raw = format!("HTTP/1.1 302 Found\r\nLocation: {}\r\nContent-Length: 0\r\n\r\n", location);
            let error = get_raw_response(raw.into_bytes()).await.unwrap_err();
            assert!(error.is_redirect(), "{} should be rejected: {:?}", location, error);
        }
    }
}

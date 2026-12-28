use crate::{boost, lightning, podcastindex};
use crate::config::HelipadConfig;
use dbif::BoostRecord;
use serde::Deserialize;
use serde_json::{json, Value};

//A reply to send to the sender of a received boost
#[derive(Debug, Deserialize)]
pub struct ReplyRequest {
    pub index: u64,
    pub sats: u64,
    pub sender: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, PartialEq)]
pub enum ReplyError {
    //The amount can't be sent
    InvalidAmount(String),
    //The boost can't be replied to
    InvalidBoost(String),
    //The reply couldn't be sent
    Failed(String),
}

//Where the sender of a boost wants replies to go
#[derive(Debug, PartialEq)]
struct ReplyDestination {
    address: String,
    custom_key: Option<u64>,
    custom_value: Option<String>,
}

impl ReplyDestination {
    fn from_tlv(tlv: &Value) -> Result<Self, ReplyError> {
        let address = tlv["reply_address"].as_str().unwrap_or_default().to_string();
        let custom_key = tlv["reply_custom_key"].as_u64().filter(|key| *key != 0);
        let custom_value = tlv["reply_custom_value"].as_str().filter(|value| !value.is_empty()).map(String::from);

        if address.is_empty() {
            return Err(ReplyError::InvalidBoost("No reply_address found in boost".into()));
        }

        if custom_key.is_none() && custom_value.is_some() {
            return Err(ReplyError::InvalidBoost("No reply_custom_key found in boost".into()));
        }

        if custom_key.is_some() && custom_value.is_none() {
            return Err(ReplyError::InvalidBoost("No reply_custom_value found in boost".into()));
        }

        Ok(Self { address, custom_key, custom_value })
    }
}

//Convert the reply amount to msats. Amounts are stored and sent to LND as i64, so it has to fit in one
fn reply_amount_msat(sats: u64) -> Result<i64, ReplyError> {
    if sats == 0 {
        return Err(ReplyError::InvalidAmount("Amount must be at least 1 sat".into()));
    }

    i64::try_from(sats)
        .ok()
        .and_then(|sats| sats.checked_mul(1000))
        .ok_or_else(|| ReplyError::InvalidAmount("Amount is too large".into()))
}

fn build_reply_tlv(tlv: &Value, version: &str, value_msat: i64, sender: &str, message: &str) -> Value {
    json!({
        "app_name": "Helipad",
        "app_version": version,
        "podcast": tlv["podcast"].as_str().unwrap_or_default(),
        "episode": tlv["episode"].as_str().unwrap_or_default(),
        "name": tlv["sender_name"].as_str().unwrap_or_default(),
        "sender_name": sender,
        "message": message,
        "action": "boost",
        "value_msat": value_msat,
        "value_msat_total": value_msat,
    })
}

//Pay a reply boost from the node and store it with the sent boosts
pub async fn send_reply(config: &HelipadConfig, version: &str, request: ReplyRequest) -> Result<BoostRecord, ReplyError> {
    let index = request.index;
    let sats = request.sats;
    let value_msat = reply_amount_msat(sats)?;
    let sender = request.sender.unwrap_or("Anonymous".into());
    let message = request.message.unwrap_or_default();

    let boost = match dbif::get_single_invoice_from_db(&config.database_file_path, index, true) {
        Ok(Some(boost)) => boost,
        Ok(None) => return Err(ReplyError::Failed("Unknown boost index.".into())),
        Err(_) => return Err(ReplyError::Failed("Error finding boost index.".into())),
    };

    let tlv = boost.parse_tlv().map_err(|e| {
        eprintln!("** Error parsing boost TLV: {}", e);
        ReplyError::InvalidBoost("No valid TLV found in boost".into())
    })?;

    let destination = ReplyDestination::from_tlv(&tlv)?;
    let reply_tlv = build_reply_tlv(&tlv, version, value_msat, &sender, &message);

    let mut lightning = match lightning::connect(&config.lightning).await {
        Some(lnclient) => lnclient,
        None => return Err(ReplyError::Failed("Error connecting to lightning node.".into())),
    };

    let payment = match lightning::send_boost(
        lightning.as_mut(),
        destination.address,
        destination.custom_key,
        destination.custom_value,
        sats,
        reply_tlv,
    ).await {
        Ok(payment) => payment,
        Err(e) => {
            eprintln!("** Error sending boost: {}", e);
            return Err(ReplyError::Failed(format!("Error sending boost: {}", e)));
        }
    };

    let mut cache = podcastindex::GuidCache::new(1);

    let mut boost = match boost::parse_boost_from_payment(payment, &mut cache).await {
        Some(boost) => boost,
        None => {
            eprintln!("** Error parsing sent boost");
            return Err(ReplyError::Failed("Error parsing sent boost".into()));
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

    //Store in the database. The sats are already spent, so an error here doesn't fail the reply
    match dbif::add_payment_to_db(&config.database_file_path, &boost) {
        Ok(_) => println!("New sent boost added."),
        Err(e) => eprintln!("Error adding sent boost: {:#?}", e)
    }

    Ok(boost)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reply_amount_must_be_positive_and_fit_in_i64_msats() {
        let max_sats = i64::MAX as u64 / 1000;

        assert_eq!(reply_amount_msat(100), Ok(100_000));
        assert_eq!(reply_amount_msat(max_sats), Ok(max_sats as i64 * 1000));

        for sats in [0, max_sats + 1, u64::MAX] {
            assert!(matches!(reply_amount_msat(sats), Err(ReplyError::InvalidAmount(_))), "{} sats", sats);
        }
    }
}

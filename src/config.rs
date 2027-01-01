use std::env;

const HELIPAD_CONFIG_FILE: &str = "./helipad.conf";
const HELIPAD_DATABASE_DIR: &str = "database.db";
const HELIPAD_SOUND_DIR: &str = "./sounds";
const HELIPAD_STANDARD_PORT: &str = "2112";

const LND_STANDARD_GRPC_URL: &str = "https://127.0.0.1:10009";
const LND_STANDARD_MACAROON_LOCATION: &str = "/lnd/data/chain/bitcoin/mainnet/admin.macaroon";
const LND_STANDARD_TLSCERT_LOCATION: &str = "/lnd/tls.cert";

#[derive(Clone, Debug)]
pub struct LndConfig {
    pub node_address: String,
    pub macaroon_path: String,
    pub cert_path: String,
}

#[derive(Clone, Debug)]
pub struct ClnConfig {
    pub node_address: String,
    pub cert_path: String,
    pub key_path: String,
    pub cacert_path: String,
}

#[derive(Clone, Debug)]
pub enum LightningConfig {
    Lnd(LndConfig),
    Cln(ClnConfig),
}

#[derive(Clone, Debug)]
pub struct HelipadConfig {
    pub database_file_path: String,
    pub sound_path: String,
    pub listen_port: String,
    pub password: String,
    pub secret: String,
    pub node_replies_enabled: bool,
    pub lightning: LightningConfig,
}

impl HelipadConfig {
    //Reply boosts paid from the node need the setting on and a password, since otherwise
    //anything on the local network could spend sats from the node
    pub fn node_replies_allowed(&self) -> bool {
        self.node_replies_enabled && !self.password.is_empty()
    }

    //Discover the configuration from the environment, config file, command line and defaults.
    //This only reads values. The secret is left empty since it comes from the database.
    pub fn load() -> Self {
        //Bring in the configuration info
        let (server_config, _remaining_args) = Config::including_optional_config_files(&[HELIPAD_CONFIG_FILE]).unwrap_or_exit();

        //Debugging
        println!("Config file(database_dir): {:#?}", server_config.database_dir);
        println!("Config file(sound_dir): {:#?}", server_config.sound_dir);
        println!("Config file(listen_port): {:#?}", server_config.listen_port);

        //Configuration
        let mut helipad_config = HelipadConfig {
            database_file_path: "".to_string(),
            sound_path: "".to_string(),
            listen_port: "".to_string(),
            password: "".to_string(),
            secret: "".to_string(),
            node_replies_enabled: false,
            lightning: get_lightning_config(&server_config),
        };

        //LISTEN PORT -----
        println!("\nDiscovering listen port...");
        let args: Vec<String> = env::args().collect();
        let config_listen_port = server_config.listen_port.map(|port| port.to_string());
        //The command line arg is only used when the environment and config file don't set a port
        if let Some(value) = discover_setting("HELIPAD_LISTEN_PORT", config_listen_port.as_deref()) {
            helipad_config.listen_port = value;
        } else if let Some(arg_port) = args.get(1) {
            helipad_config.listen_port.clone_from(arg_port);
            println!(" - Using arg from command line: [{}]", helipad_config.listen_port);
        } else {
            helipad_config.listen_port = String::from(HELIPAD_STANDARD_PORT);
            println!(" - Nothing else found. Using default: [{}]", helipad_config.listen_port);
        }

        //DATABASE FILE -----
        //The database file always has a default, so this always resolves
        println!("\nDiscovering database location...");
        helipad_config.database_file_path = discover_setting_with_default(
            "HELIPAD_DATABASE_DIR",
            server_config.database_dir.as_deref(),
            HELIPAD_DATABASE_DIR,
        );

        //SOUND DIR
        //Get the directory to store boost sounds in
        println!("\nDiscovering sound directory...");
        helipad_config.sound_path = discover_setting_with_default(
            "HELIPAD_SOUND_DIR",
            server_config.sound_dir.as_deref(),
            HELIPAD_SOUND_DIR,
        );

        //PASSWORD -----
        //Get the configured password for Helipad
        helipad_config.password = discover_private_setting("HELIPAD_PASSWORD", server_config.password.as_deref()).unwrap_or_default();

        if helipad_config.password.is_empty() {
            println!("No password set: replying to boosts from the node is disabled");
        }

        //Determine whether reply boosts can be sent from the node
        println!("\nDiscovering node replies setting...");
        helipad_config.node_replies_enabled = discover_bool_setting(
            "HELIPAD_NODE_REPLIES_ENABLED",
            server_config.node_replies_enabled,
            helipad_config.node_replies_enabled,
        );

        if helipad_config.node_replies_allowed() {
            println!("Node reply boosts enabled");
        } else if helipad_config.node_replies_enabled {
            println!("Node reply boosts DISABLED without a password");
        } else {
            println!("Node reply boosts disabled.");
        }

        helipad_config
    }
}

//Configure_me
//This is what include_config!() expands to. The macro itself only works from the crate root,
//and it names its module "config", which would clash with this one.
mod server_config {
    #![allow(unused)]

    include!(concat!(env!("OUT_DIR"), "/configure_me_config.rs"));
}

use server_config::prelude::*;

fn get_lnd_config(server_config: &Config) -> LightningConfig {
    let mut lnd_config = LndConfig {
        node_address: "".to_string(),
        macaroon_path: "".to_string(),
        cert_path: "".to_string(),
    };

    //Get the macaroon and cert files from the environment or the config file,
    //falling back to their normal LND directory locations
    println!("\nDiscovering LND macaroon file path...");
    let config_macaroon = server_config.lnd_macaroon.as_deref().or(server_config.macaroon.as_deref());
    //The old environment var name is still accepted when the new one isn't set
    lnd_config.macaroon_path = discover_setting("LND_MACAROON", None)
        .or_else(|| discover_setting("LND_ADMINMACAROON", config_macaroon))
        .unwrap_or_else(|| {
            println!(" - Nothing else found. Using default: [{}]", LND_STANDARD_MACAROON_LOCATION);
            LND_STANDARD_MACAROON_LOCATION.to_string()
        });

    println!("\nDiscovering LND certificate file path...");
    lnd_config.cert_path = discover_setting_with_default(
        "LND_TLSCERT",
        server_config.lnd_cert.as_deref().or(server_config.cert.as_deref()),
        LND_STANDARD_TLSCERT_LOCATION,
    );

    //Get the url connection string of the lnd node
    //LND_URL is usually written without a scheme, e.g. "127.0.0.1:10009"
    println!("\nDiscovering LND node address...");
    let lnd_url = discover_setting_with_default("LND_URL", server_config.lnd_url.as_deref(), LND_STANDARD_GRPC_URL);
    lnd_config.node_address = with_default_scheme(&lnd_url);

    LightningConfig::Lnd(lnd_config)
}

fn get_cln_config(server_config: &Config) -> LightningConfig {
    let mut cln_config = ClnConfig {
        node_address: "".to_string(),
        cert_path: "".to_string(),
        key_path: "".to_string(),
        cacert_path: "".to_string(),
    };

    //Get the url connection string of the cln node
    println!("\nDiscovering CLN node address...");
    cln_config.node_address = discover_setting_with_default("CLN_URL", server_config.cln_url.as_deref(), "");

    println!("\nDiscovering CLN certificate file path...");
    cln_config.cert_path = discover_setting_with_default("CLN_CERT", server_config.cln_cert.as_deref(), "");

    println!("\nDiscovering CLN key file path...");
    cln_config.key_path = discover_setting_with_default("CLN_KEY", server_config.cln_key.as_deref(), "");

    //Get the cacert file path of the cln node
    println!("\nDiscovering CLN cacert file path...");
    cln_config.cacert_path = discover_setting_with_default("CLN_CACERT", server_config.cln_cacert.as_deref(), "");

    LightningConfig::Cln(cln_config)
}

fn get_lightning_config(server_config: &Config) -> LightningConfig {
    println!("\nDiscovering lightning type...");

    let lightning_type = discover_setting_with_default(
        "HELIPAD_LIGHTNING_TYPE",
        server_config.lightning_type.as_deref(),
        "LND",
    );

    match lightning_type.to_uppercase().as_str() {
        "CLN" => get_cln_config(server_config),
        "LND" | _ => get_lnd_config(server_config), // default to LND
    }
}

//Try to discover a setting from the environment, then the config file.
//Blank environment values count as not set, so they fall through to the config file.
fn discover_setting(env_name: &str, config_value: Option<&str>) -> Option<String> {
    if let Ok(value) = env::var(env_name) {
        let value = value.trim().to_string();
        if !value.is_empty() {
            println!(" - Using environment var({}): [{}]", env_name, value);
            return Some(value);
        }
    }

    if let Some(value) = config_value {
        let value = value.trim();
        if !value.is_empty() {
            println!(" - Using config file({}): [{}]", HELIPAD_CONFIG_FILE, value);
            return Some(value.to_string());
        }
    }

    None
}

//Same as discover_setting, but with a default value.
fn discover_setting_with_default(env_name: &str, config_value: Option<&str>, default: &str) -> String {
    discover_setting(env_name, config_value).unwrap_or_else(|| {
        println!(" - Nothing else found. Using default: [{}]", default);
        default.to_string()
    })
}

//Try to discover a secret setting from the environment, then the config file.
//The value is never logged. Blank values count as not set, so they fall through.
fn discover_private_setting(env_name: &str, config_value: Option<&str>) -> Option<String> {
    if let Ok(value) = env::var(env_name) {
        if !value.trim().is_empty() {
            println!(" - Using environment var({})", env_name);
            return Some(value);
        }
    }

    if let Some(value) = config_value {
        if !value.trim().is_empty() {
            println!(" - Using config file({})", HELIPAD_CONFIG_FILE);
            return Some(value.to_string());
        }
    }

    None
}

//LND_URL and similar settings are usually given as "host:port" without a scheme.
//gRPC needs the scheme to be present, so assume https when it is missing.
fn with_default_scheme(value: &str) -> String {
    if value.contains("://") {
        value.to_string()
    } else {
        format!("https://{}", value)
    }
}

//Read an on/off setting from the environment, then the config file, then the default.
//The parsed value is logged so a typo like "ture" shows up as [false].
fn discover_bool_setting(env_name: &str, config_value: Option<bool>, default: bool) -> bool {
    if let Ok(value) = env::var(env_name) {
        let value = value.trim();
        if !value.is_empty() {
            let enabled = is_enabled(value);
            println!(" - Using environment var({}): [{}]", env_name, enabled);
            return enabled;
        }
    }

    if let Some(value) = config_value {
        println!(" - Using config file({}): [{}]", HELIPAD_CONFIG_FILE, value);
        return value;
    }

    println!(" - Nothing else found. Using default: [{}]", default);
    default
}

//Values accepted as "on" for on/off settings
fn is_enabled(value: &str) -> bool {
    matches!(value.trim().to_lowercase().as_str(), "1" | "true" | "yes" | "on")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discover_setting_prefers_env_then_config_then_default() {
        let env_name = "HELIPAD_TEST_DISCOVER_SETTING_UNSET";
        env::remove_var(env_name);

        assert_eq!(discover_setting_with_default(env_name, Some("config"), "default"), "config");
        assert_eq!(discover_setting_with_default(env_name, None, "default"), "default");
    }

    #[test]
    fn discover_setting_uses_env_over_config_and_default() {
        let env_name = "HELIPAD_TEST_DISCOVER_SETTING_SET";
        env::set_var(env_name, "env");

        let result = discover_setting_with_default(env_name, Some("config"), "default");

        env::remove_var(env_name);

        assert_eq!(result, "env");
    }

    #[test]
    fn discover_setting_ignores_blank_environment_value() {
        let env_name = "HELIPAD_TEST_DISCOVER_SETTING_BLANK";
        env::set_var(env_name, "   ");

        let result = discover_setting_with_default(env_name, Some("config"), "default");

        env::remove_var(env_name);

        assert_eq!(result, "config");
    }

    #[test]
    fn discover_setting_ignores_blank_config_value() {
        let env_name = "HELIPAD_TEST_DISCOVER_SETTING_BLANK_CONFIG";
        env::remove_var(env_name);

        assert_eq!(discover_setting_with_default(env_name, Some("   "), "default"), "default");
        assert_eq!(discover_setting_with_default(env_name, Some(""), "default"), "default");
    }

    #[test]
    fn discover_private_setting_skips_blank_values_and_keeps_spaces() {
        let env_name = "HELIPAD_TEST_DISCOVER_PRIVATE_SETTING";
        env::remove_var(env_name);

        assert_eq!(discover_private_setting(env_name, None), None);
        assert_eq!(discover_private_setting(env_name, Some("  ")), None);
        assert_eq!(discover_private_setting(env_name, Some("config")), Some("config".to_string()));

        env::set_var(env_name, "  env  ");
        let from_env = discover_private_setting(env_name, Some("config"));

        env::set_var(env_name, "   ");
        let from_blank_env = discover_private_setting(env_name, Some("config"));

        env::remove_var(env_name);

        assert_eq!(from_env, Some("  env  ".to_string())); // password spaces are part of the password
        assert_eq!(from_blank_env, Some("config".to_string())); // blank env falls through
    }

    #[test]
    fn with_default_scheme_adds_https_only_when_missing() {
        assert_eq!(with_default_scheme("127.0.0.1:10009"), "https://127.0.0.1:10009");
        assert_eq!(with_default_scheme("mynode.example.com:10009"), "https://mynode.example.com:10009");
        assert_eq!(with_default_scheme("https://127.0.0.1:10009"), "https://127.0.0.1:10009");
        assert_eq!(with_default_scheme("http://127.0.0.1:8080"), "http://127.0.0.1:8080");
        assert_eq!(
            with_default_scheme(LND_STANDARD_GRPC_URL),
            LND_STANDARD_GRPC_URL.to_string()
        );
    }

    #[test]
    fn discover_bool_setting_parses_env_and_falls_through() {
        let env_name = "HELIPAD_TEST_DISCOVER_BOOL_SETTING";
        env::remove_var(env_name);

        assert!(!discover_bool_setting(env_name, None, false));
        assert!(discover_bool_setting(env_name, Some(true), false));

        env::set_var(env_name, "  YES ");
        let from_env = discover_bool_setting(env_name, Some(false), false);

        env::set_var(env_name, "ture");
        let from_typo = discover_bool_setting(env_name, Some(true), true);

        env::set_var(env_name, "");
        let from_blank = discover_bool_setting(env_name, Some(true), false);

        env::remove_var(env_name);

        assert!(from_env);
        assert!(!from_typo);
        assert!(from_blank);
    }
}

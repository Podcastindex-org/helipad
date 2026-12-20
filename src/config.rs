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
        let mut listen_port = String::from(HELIPAD_STANDARD_PORT);
        let args: Vec<String> = env::args().collect();
        let env_listen_port = std::env::var("HELIPAD_LISTEN_PORT");
        //First try from the environment
        if env_listen_port.is_ok() {
            listen_port = env_listen_port.unwrap();
            println!(" - Using environment var(HELIPAD_LISTEN_PORT): [{}]", listen_port);
        } else if server_config.listen_port.is_some() {
            //If that fails, try from the config file
            listen_port = server_config.listen_port.unwrap().to_string();
            println!(" - Using config file({}): [{}]", HELIPAD_CONFIG_FILE, listen_port);
        } else if let Some(arg_port) = args.get(1) {
            //If that fails, try from the command line
            arg_port.clone_into(&mut listen_port);
            println!(" - Using arg from command line: [{}]", listen_port);
        } else {
            //If everything fails, then just use the default port
            println!(" - Nothing else found. Using default: [{}]...", listen_port);
        }
        helipad_config.listen_port.clone_from(&listen_port);

        //DATABASE FILE -----
        //First try to get the database file location from the environment
        println!("\nDiscovering database location...");
        let env_database_file_path = std::env::var("HELIPAD_DATABASE_DIR");
        if env_database_file_path.is_ok() {
            helipad_config.database_file_path = env_database_file_path.unwrap();
            println!(" - Using environment var(HELIPAD_DATABASE_DIR): [{}]", helipad_config.database_file_path);
        } else {
            //If that fails, try to get it from the config file
            if server_config.database_dir.is_some() {
                helipad_config.database_file_path = server_config.database_dir.clone().unwrap().to_string();
                println!(" - Using config file({}): [{}]", HELIPAD_CONFIG_FILE, helipad_config.database_file_path);
            } else {
                //If that fails just fall back to the local directory
                helipad_config.database_file_path = HELIPAD_DATABASE_DIR.to_string();
                println!(" - Nothing else found. Using default: [{}]", helipad_config.database_file_path);
            }
        }

        //SOUND DIR
        //Get the directory to store boost sounds in
        println!("\nDiscovering sound directory...");
        if let Ok(sound_dir) = std::env::var("HELIPAD_SOUND_DIR") {
            helipad_config.sound_path.clone_from(&sound_dir);
            println!(" - Using environment var(HELIPAD_SOUND_DIR): [{}]", helipad_config.sound_path);
        }
        else if let Some(sound_dir) = server_config.sound_dir {
            helipad_config.sound_path.clone_from(&sound_dir);
            println!(" - Using config var(sound_dir): [{}]", helipad_config.sound_path);
        }
        else {
            helipad_config.sound_path = HELIPAD_SOUND_DIR.to_string();
            println!(" - Using default: [{}]", helipad_config.sound_path);
        }

        //PASSWORD -----
        //Get the configured password for Helipad
        let env_password = std::env::var("HELIPAD_PASSWORD");
        if env_password.is_ok() {
            helipad_config.password = env_password.unwrap();
            println!("Found password in environment var(HELIPAD_PASSWORD)");
        } else if server_config.password.is_some() {
            helipad_config.password = server_config.password.unwrap();
            println!("Found password in config file({})", HELIPAD_CONFIG_FILE);
        }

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

    //Get the macaroon and cert files.  Look in the local directory first as an override.
    //If the files are not found in the currect working directory, look for them at their
    //normal LND directory locations
    println!("\nDiscovering LND macaroon file path...");
    let env_macaroon_path = std::env::var("LND_MACAROON");
    let legacy_env_macaroon_path = std::env::var("LND_ADMINMACAROON");
    //First try from the environment.
    if env_macaroon_path.is_ok() {
        lnd_config.macaroon_path = env_macaroon_path.unwrap();
        println!(" - Trying environment var(LND_MACAROON): [{}]", lnd_config.macaroon_path);
    } else if legacy_env_macaroon_path.is_ok() {
        lnd_config.macaroon_path = legacy_env_macaroon_path.unwrap();
        println!(" - Trying environment var(LND_ADMINMACAROON): [{}]", lnd_config.macaroon_path);
    } else if server_config.lnd_macaroon.is_some() || server_config.macaroon.is_some() {
        lnd_config.macaroon_path = server_config.lnd_macaroon.clone().or(server_config.macaroon.clone()).unwrap();
        println!(" - Trying config file({}): [{}]", HELIPAD_CONFIG_FILE, lnd_config.macaroon_path);
    } else {
        lnd_config.macaroon_path = String::from(LND_STANDARD_MACAROON_LOCATION);
        println!(" - Trying LND default: [{}]", lnd_config.macaroon_path);
    }

    println!("\nDiscovering LND certificate file path...");
    let env_cert_path = std::env::var("LND_TLSCERT");
    if env_cert_path.is_ok() {
        lnd_config.cert_path = env_cert_path.unwrap();
        println!(" - Trying environment var(LND_TLSCERT): [{}]", lnd_config.cert_path);
    } else if server_config.lnd_cert.is_some() || server_config.cert.is_some() {
        lnd_config.cert_path = server_config.lnd_cert.clone().or(server_config.cert.clone()).unwrap();
        println!(" - Trying config file({}): [{}]", HELIPAD_CONFIG_FILE, lnd_config.cert_path);
    } else {
        lnd_config.cert_path = String::from(LND_STANDARD_TLSCERT_LOCATION);
        println!(" - Trying LND default: [{}]", lnd_config.cert_path);
    }

    //Get the url connection string of the lnd node
    println!("\nDiscovering LND node address...");
    let env_lnd_url = std::env::var("LND_URL");
    if env_lnd_url.is_ok() {
        lnd_config.node_address = "https://".to_owned() + env_lnd_url.unwrap().as_str();
        println!(" - Trying environment var(LND_URL): [{}]", lnd_config.node_address);
    } else if server_config.lnd_url.is_some() {
        lnd_config.node_address = server_config.lnd_url.clone().unwrap();
        println!(" - Trying config file({}): [{}]", HELIPAD_CONFIG_FILE, lnd_config.node_address);
    } else {
        lnd_config.node_address = String::from(LND_STANDARD_GRPC_URL);
        println!(" - Trying localhost default: [{}].", lnd_config.node_address);
    }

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
    let env_cln_url = std::env::var("CLN_URL");
    if env_cln_url.is_ok() {
        cln_config.node_address = env_cln_url.unwrap();
        println!(" - Trying environment var(CLN_URL): [{}]", cln_config.node_address);
    } else if server_config.cln_url.is_some() {
        cln_config.node_address = server_config.cln_url.clone().unwrap();
        println!(" - Trying config file({}): [{}]", HELIPAD_CONFIG_FILE, cln_config.node_address);
    }

    println!("\nDiscovering CLN certificate file path...");
    let env_cert_path = std::env::var("CLN_CERT");
    //First try from the environment
    if env_cert_path.is_ok() {
        cln_config.cert_path = env_cert_path.unwrap();
        println!(" - Trying environment var(CLN_CERT): [{}]", cln_config.cert_path);
    } else if server_config.cln_cert.is_some() {
        cln_config.cert_path = server_config.cln_cert.clone().unwrap();
        println!(" - Trying config file({}): [{}]", HELIPAD_CONFIG_FILE, cln_config.cert_path);
    }

    println!("\nDiscovering CLN key file path...");
    let env_key_path = std::env::var("CLN_KEY");
    if env_key_path.is_ok() {
        cln_config.key_path = env_key_path.unwrap();
        println!(" - Trying environment var(CLN_KEY): [{}]", cln_config.key_path);
    } else if server_config.cln_key.is_some() {
        cln_config.key_path = server_config.cln_key.clone().unwrap();
        println!(" - Trying config file({}): [{}]", HELIPAD_CONFIG_FILE, cln_config.key_path);
    }

    //Get the url connection string of the lnd node
    println!("\nDiscovering CLN cacert file path...");
    let env_cacert_path = std::env::var("CLN_CACERT");
    if env_cacert_path.is_ok() {
        cln_config.cacert_path = env_cacert_path.unwrap();
        println!(" - Trying environment var(CLN_CACERT): [{}]", cln_config.cacert_path);
    } else if server_config.cln_cacert.is_some() {
        cln_config.cacert_path = server_config.cln_cacert.clone().unwrap();
        println!(" - Trying config file({}): [{}]", HELIPAD_CONFIG_FILE, cln_config.cacert_path);
    }

    LightningConfig::Cln(cln_config)
}


fn get_lightning_config(server_config: &Config) -> LightningConfig {
    let lightning_type = server_config.lightning_type.clone().unwrap_or_else(|| "LND".to_string());
    let lightning_type = lightning_type.to_uppercase();

    match lightning_type.as_str() {
        "CLN" => get_cln_config(server_config),
        "LND" | _ => get_lnd_config(server_config), // default to LND
    }
}

//Read an on/off setting from the environment, then the config file, then the default
fn discover_bool_setting(env_name: &str, config_value: Option<bool>, default: bool) -> bool {
    if let Ok(value) = std::env::var(env_name) {
        let enabled = matches!(value.to_lowercase().as_str(), "1" | "true" | "yes" | "on");
        println!(" - Using environment var({}): [{}]", env_name, enabled);
        return enabled;
    }

    if let Some(value) = config_value {
        println!(" - Using config file({}): [{}]", HELIPAD_CONFIG_FILE, value);
        return value;
    }

    println!(" - Nothing else found. Using default: [{}]", default);
    default
}

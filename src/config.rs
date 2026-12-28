use std::{io, net::IpAddr, path::Path};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Deserialize;

// RustDesk upstream hbb_common/src/config.rs, commit 69cea8d.
const OFFICIAL_RENDEZVOUS_SERVER: &str = "rs-ny.rustdesk.com:21116";
const OFFICIAL_SERVER_KEY: &str = "OeVuKk5nlHiXp+APNn0Y3pC1Iwpwn44JGqrQCsWqmBw=";

fn enabled() -> bool {
    false
}

fn listen_address() -> String {
    "0.0.0.0".to_owned()
}

fn port() -> u16 {
    21118
}

fn media_socket() -> String {
    "/run/onekvm/extension-media.sock".to_owned()
}

fn admin_socket() -> String {
    "/run/onekvm/extension-control.sock".to_owned()
}

fn maximum_clients() -> usize {
    1
}

fn frame_rate() -> u32 {
    60
}

fn codec() -> String {
    "h264".to_owned()
}

fn quality_factor() -> f64 {
    1.0
}

fn rustdesk_id() -> String {
    "Direct IP only (not registered)".to_owned()
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    #[serde(default = "enabled")]
    pub service_enabled: bool,
    #[serde(default = "listen_address")]
    pub listen_address: String,
    #[serde(default = "port")]
    pub port: u16,
    pub access_control_enabled: bool,
    pub password: String,
    #[serde(default = "maximum_clients")]
    pub max_clients: usize,
    #[serde(default = "frame_rate")]
    pub fps: u32,
    #[serde(default = "codec")]
    pub codec: String,
    #[serde(default = "quality_factor")]
    pub quality_factor: f64,
    pub bitrate_kbps: u32,
    pub initial_qp: u32,
    pub min_qp: u32,
    pub max_qp: u32,
    pub gop: u32,
    #[serde(default = "rustdesk_id")]
    pub rustdesk_id: String,
    pub use_official_id_server: bool,
    pub rendezvous_server: String,
    pub relay_server: String,
    pub api_server: String,
    pub server_key: String,
    #[serde(default = "media_socket")]
    pub media_socket: String,
    #[serde(default = "admin_socket")]
    pub admin_socket: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            service_enabled: enabled(),
            listen_address: listen_address(),
            port: port(),
            access_control_enabled: true,
            password: String::new(),
            max_clients: maximum_clients(),
            fps: frame_rate(),
            codec: codec(),
            quality_factor: quality_factor(),
            bitrate_kbps: 0,
            initial_qp: 0,
            min_qp: 0,
            max_qp: 0,
            gop: 0,
            rustdesk_id: rustdesk_id(),
            use_official_id_server: false,
            rendezvous_server: String::new(),
            relay_server: String::new(),
            api_server: String::new(),
            server_key: String::new(),
            media_socket: media_socket(),
            admin_socket: admin_socket(),
        }
    }
}

impl Config {
    pub fn load(path: &Path) -> io::Result<Self> {
        let data = std::fs::read(path)?;
        let mut config: Self = serde_json::from_slice(&data).map_err(|error| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("decode {}: {error}", path.display()),
            )
        })?;
        config.apply_server_mode();
        config
            .validate()
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        Ok(config)
    }

    // Binding locally does not restrict ID or relay connections.
    pub fn local_only(&self) -> bool {
        self.listen_address
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
            && !self.use_official_id_server
            && self.rendezvous_server.trim().is_empty()
            && self.relay_server.trim().is_empty()
    }

    fn validate(&self) -> Result<(), String> {
        self.listen_address
            .parse::<IpAddr>()
            .map_err(|_| "listen_address must be an IPv4 or IPv6 address".to_owned())?;
        if self.port == 0 {
            return Err("port must be between 1 and 65535".to_owned());
        }
        if self.max_clients == 0 || self.max_clients > 8 {
            return Err("max_clients must be between 1 and 8".to_owned());
        }
        if self.fps == 0 || self.fps > 60 {
            return Err("fps must be between 1 and 60".to_owned());
        }
        if self.codec != "h264" && self.codec != "h265" {
            return Err("codec must be h264 or h265".to_owned());
        }
        if !(0.0..=1.0).contains(&self.quality_factor) {
            return Err("quality_factor must be between 0 and 1".to_owned());
        }
        if self.bitrate_kbps > 100_000
            || self.initial_qp > 51
            || self.min_qp > 51
            || self.max_qp > 51
            || self.gop > 600
        {
            return Err("video encoder setting is out of range".to_owned());
        }
        if self.min_qp != 0 && self.max_qp != 0 && self.min_qp > self.max_qp {
            return Err("min_qp must not exceed max_qp".to_owned());
        }
        if self.bitrate_kbps != 0 && (self.initial_qp != 0 || self.min_qp != 0 || self.max_qp != 0)
        {
            return Err("bitrate and QP overrides are mutually exclusive".to_owned());
        }
        if self.rustdesk_id.trim().is_empty() {
            return Err("rustdesk_id must not be empty".to_owned());
        }
        for (name, value) in [
            ("rendezvous_server", &self.rendezvous_server),
            ("relay_server", &self.relay_server),
            ("api_server", &self.api_server),
            ("server_key", &self.server_key),
        ] {
            if value.len() > 255 || value.chars().any(char::is_control) {
                return Err(format!(
                    "{name} must contain at most 255 printable characters"
                ));
            }
        }
        if !self.server_key.is_empty()
            && STANDARD
                .decode(&self.server_key)
                .map(|key| key.len() != 32)
                .unwrap_or(true)
        {
            return Err("server_key must be a base64-encoded 32-byte public key".to_owned());
        }
        if self.service_enabled {
            if !self.access_control_enabled && !self.local_only() {
                return Err("remote RustDesk access requires password authentication".to_owned());
            }
            if self.access_control_enabled
                && (!(6..=64).contains(&self.password.len()) || self.password.trim().is_empty())
            {
                return Err("set a non-blank RustDesk password of 6 to 64 bytes".to_owned());
            }
        }
        if !Path::new(&self.media_socket).is_absolute() {
            return Err("media_socket must be absolute".to_owned());
        }
        if !Path::new(&self.admin_socket).is_absolute() {
            return Err("admin_socket must be absolute".to_owned());
        }
        Ok(())
    }

    fn apply_server_mode(&mut self) {
        if self.use_official_id_server {
            self.rendezvous_server = OFFICIAL_RENDEZVOUS_SERVER.to_owned();
            self.relay_server.clear();
            self.api_server.clear();
            self.server_key = OFFICIAL_SERVER_KEY.to_owned();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Config, OFFICIAL_RENDEZVOUS_SERVER, OFFICIAL_SERVER_KEY};

    #[test]
    fn packaged_defaults_are_idle_and_require_a_password_to_start() {
        let manifest: serde_json::Value =
            serde_json::from_str(include_str!("../manifest.json.in")).unwrap();
        let mut defaults = serde_json::Map::new();
        for (name, field) in manifest["settings_schema"]["properties"]
            .as_object()
            .unwrap()
        {
            defaults.insert(name.clone(), field["default"].clone());
        }
        let packaged: Config = serde_json::from_value(defaults.into()).unwrap();
        for mut config in [Config::default(), packaged] {
            assert!(!config.service_enabled);
            assert!(config.access_control_enabled);
            config.validate().unwrap();
            config.service_enabled = true;
            for password in ["", "short", "      ", &"a".repeat(65)] {
                config.password = password.into();
                assert!(config.validate().unwrap_err().contains("password"));
            }
            for password in ["test-6", &"a".repeat(64)] {
                config.password = password.into();
                config.validate().unwrap();
            }
        }
    }

    #[test]
    fn web_access_policy_matches_runtime_settings() {
        use serde_json::{json, Value};
        let manifest: Value = serde_json::from_str(include_str!("../manifest.json.in")).unwrap();
        let policy: Value = serde_json::from_str(include_str!("../web/access.json")).unwrap();
        let properties = &manifest["settings_schema"]["properties"];
        assert!(manifest["contributions"]
            .as_array()
            .unwrap()
            .contains(&json!({"point":"web.service-access", "version":1, "id":"access"})));
        assert_eq!(policy["address"], "listen_address");
        assert_eq!(policy["authentication"], "access_control_enabled");
        assert_eq!(policy["password"], "password");
        assert_eq!(policy["minimumBytes"], 6);
        assert_eq!(properties["password"]["maxLength"], 64);
        assert_eq!(manifest["secret_fields"], json!(["/password"]));
        assert_eq!(
            policy["remote"],
            json!([
                "use_official_id_server",
                "rendezvous_server",
                "relay_server"
            ])
        );
        for field in ["addressNotice", "requireAuthentication", "requirePassword"] {
            for language in ["default", "zh", "zh-TW"] {
                assert!(!policy[field][language].as_str().unwrap().trim().is_empty());
            }
        }
    }

    #[test]
    fn passwordless_mode_is_limited_to_local_direct_access() {
        let mut config = Config {
            service_enabled: true,
            access_control_enabled: false,
            ..Config::default()
        };
        for address in [
            "0.0.0.0",
            "::",
            "192.0.2.1",
            "2001:db8::1",
            "::ffff:192.0.2.1",
        ] {
            config.listen_address = address.into();
            assert!(config.validate().unwrap_err().contains("password"));
        }
        for address in ["127.0.0.1", "127.0.1.2", "::1"] {
            config.listen_address = address.into();
            config.validate().unwrap();
        }
        config.rendezvous_server = "id.example".into();
        assert!(config.validate().is_err());
        config.rendezvous_server.clear();
        config.relay_server = "relay.example".into();
        assert!(config.validate().is_err());
        config.relay_server.clear();
        config.use_official_id_server = true;
        assert!(config.validate().is_err());
        config.apply_server_mode();
        assert!(config.validate().is_err());
        config.service_enabled = false;
        config.validate().unwrap();
    }

    #[test]
    fn valid_direct_access_config() {
        let config = Config {
            service_enabled: true,
            password: "onekvm-test".to_owned(),
            ..Config::default()
        };
        config.validate().unwrap();
    }

    #[test]
    fn official_server_mode_uses_upstream_defaults() {
        let mut config = Config {
            service_enabled: true,
            use_official_id_server: true,
            rendezvous_server: "custom.example:21116".to_owned(),
            relay_server: "custom.example:21117".to_owned(),
            api_server: "https://custom.example".to_owned(),
            server_key: STANDARD_KEY.to_owned(),
            password: "onekvm-test".to_owned(),
            ..Config::default()
        };
        config.apply_server_mode();
        assert_eq!(config.rendezvous_server, OFFICIAL_RENDEZVOUS_SERVER);
        assert!(config.relay_server.is_empty());
        assert!(config.api_server.is_empty());
        assert_eq!(config.server_key, OFFICIAL_SERVER_KEY);
        config.validate().unwrap();
    }

    const STANDARD_KEY: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
}

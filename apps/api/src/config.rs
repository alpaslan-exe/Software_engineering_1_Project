//! Author: Alpaslan Arslan (P4 Accounts, platform & time off)
//!
//! Runtime configuration, read once from the environment at start-up.

use std::env;

use chrono_tz::Tz;

/// Deployment environment. `Production` turns on the `Secure` cookie flag and
/// hard-disables the demo simulator (C3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppEnv {
    Development,
    Test,
    Production,
}

/// Every setting the API reads from the environment.
#[derive(Clone, Debug)]
pub struct Config {
    pub app_env: AppEnv,
    pub database_url: String,
    pub bind_addr: String,
    /// Organization time zone; shift, slot and availability times are local to it.
    pub org_tz: Tz,
    /// Idle minutes before a session expires (NFR-4.3).
    pub session_idle_minutes: i64,
    /// SMTP host. `None` makes the EmailNotifier log instead of sending.
    pub smtp_host: Option<String>,
    pub smtp_port: u16,
    pub mail_from: String,
    /// Demo simulator switch; ignored in production (C3).
    pub sim_enabled: bool,
}

impl Config {
    /// Reads the configuration from environment variables, with development defaults.
    pub fn from_env() -> Result<Self, String> {
        let app_env = match env::var("APP_ENV").unwrap_or_default().as_str() {
            "production" => AppEnv::Production,
            "test" => AppEnv::Test,
            _ => AppEnv::Development,
        };
        let database_url =
            env::var("DATABASE_URL").map_err(|_| "DATABASE_URL must be set".to_string())?;
        let org_tz: Tz = env::var("ORG_TZ")
            .unwrap_or_else(|_| "America/Detroit".into())
            .parse()
            .map_err(|_| "ORG_TZ is not a valid IANA time zone".to_string())?;
        let smtp_port = env::var("SMTP_PORT")
            .ok()
            .map(|p| {
                p.parse()
                    .map_err(|_| "SMTP_PORT must be a number".to_string())
            })
            .transpose()?
            .unwrap_or(1025);
        Ok(Self {
            app_env,
            database_url,
            bind_addr: env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:3000".into()),
            org_tz,
            session_idle_minutes: 30,
            smtp_host: env::var("SMTP_HOST").ok().filter(|h| !h.is_empty()),
            smtp_port,
            mail_from: env::var("MAIL_FROM")
                .unwrap_or_else(|_| "ShiftDeck <no-reply@shiftdeck.local>".into()),
            sim_enabled: env::var("SIM_ENABLED")
                .map(|v| v == "true")
                .unwrap_or(false),
        })
    }

    /// A configuration for tests: no SMTP, development defaults.
    pub fn for_tests() -> Self {
        Self {
            app_env: AppEnv::Test,
            database_url: String::new(),
            bind_addr: "127.0.0.1:0".into(),
            org_tz: chrono_tz::America::Detroit,
            session_idle_minutes: 30,
            smtp_host: None,
            smtp_port: 1025,
            mail_from: "ShiftDeck <no-reply@shiftdeck.local>".into(),
            sim_enabled: false,
        }
    }

    pub fn is_production(&self) -> bool {
        self.app_env == AppEnv::Production
    }

    /// The simulator runs only when enabled and never in production (C3).
    pub fn simulator_allowed(&self) -> bool {
        self.sim_enabled && !self.is_production()
    }
}

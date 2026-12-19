use crate::analytics::{self, WarpEventRecord};
use anyhow::{anyhow, bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use std::{
    process::Stdio,
    time::{Duration, Instant},
};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

pub use crate::mullvad;

const IP_CHECK_URL: &str = "https://api.ipify.org";
static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    #[default]
    Warp,
    Mullvad,
}

impl Provider {
    pub fn label(self) -> &'static str {
        match self {
            Self::Warp => "Cloudflare WARP",
            Self::Mullvad => "Mullvad VPN",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Warp => "WARP",
            Self::Mullvad => "Mullvad",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub enabled: bool,
    pub auto_rotate: bool,
    pub route_free_model: bool,
    #[serde(default)]
    pub provider: Provider,
    pub proxy_port: u16,
    #[serde(default = "default_mullvad_port")]
    pub mullvad_port: u16,
    #[serde(default)]
    pub mullvad_country: String,
    #[serde(default)]
    pub mullvad_city: String,
    #[serde(default)]
    pub mullvad_server: String,
    pub max_rotations: u32,
    pub reset_registration: bool,
    pub verify_ip: bool,
    pub timeout_secs: u64,
}

fn default_mullvad_port() -> u16 {
    40010
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            auto_rotate: true,
            route_free_model: true,
            provider: Provider::Warp,
            proxy_port: 40000,
            mullvad_port: default_mullvad_port(),
            mullvad_country: String::new(),
            mullvad_city: String::new(),
            mullvad_server: String::new(),
            max_rotations: 3,
            reset_registration: true,
            verify_ip: true,
            timeout_secs: 45,
        }
    }
}

impl Config {
    pub fn sanitized(mut self) -> Result<Self> {
        ensure!(
            self.proxy_port > 0,
            "WARP proxy port must be between 1 and 65535"
        );
        ensure!(
            self.mullvad_port > 0,
            "Mullvad proxy port must be between 1 and 65535"
        );
        ensure!(
            self.max_rotations <= 10,
            "Maximum rotations per free limit must be between 0 and 10"
        );
        ensure!(
            (5..=300).contains(&self.timeout_secs),
            "Egress timeout must be between 5 and 300 seconds"
        );
        self.mullvad_country = self.mullvad_country.trim().to_ascii_lowercase();
        self.mullvad_city = self.mullvad_city.trim().to_ascii_lowercase();
        self.mullvad_server = self.mullvad_server.trim().to_ascii_lowercase();
        ensure!(
            self.mullvad_country.len() <= 32
                && self
                    .mullvad_country
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-'),
            "Invalid Mullvad country code"
        );
        ensure!(
            self.mullvad_city.len() <= 32
                && self
                    .mullvad_city
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-'),
            "Invalid Mullvad city code"
        );
        ensure!(
            self.mullvad_server.len() <= 128
                && self
                    .mullvad_server
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.')),
            "Invalid Mullvad relay name"
        );
        Ok(self)
    }

    pub fn proxy_url(&self) -> String {
        let port = match self.provider {
            Provider::Warp => self.proxy_port,
            Provider::Mullvad => self.mullvad_port,
        };
        format!("http://127.0.0.1:{port}")
    }
}

pub async fn load_config(pool: &SqlitePool) -> Result<Config> {
    let row: Option<(
        i64,
        i64,
        i64,
        String,
        i64,
        i64,
        String,
        String,
        String,
        i64,
        i64,
        i64,
        i64,
    )> = sqlx::query_as(
        "SELECT enabled, auto_rotate, route_free_model, provider, proxy_port,
                mullvad_port, mullvad_country, mullvad_city, mullvad_server,
                max_rotations, reset_registration, verify_ip, timeout_secs
         FROM warp_config WHERE id = 1",
    )
    .fetch_optional(pool)
    .await?;
    Ok(row
        .map(
            |(
                enabled,
                auto_rotate,
                route_free_model,
                provider,
                proxy_port,
                mullvad_port,
                mullvad_country,
                mullvad_city,
                mullvad_server,
                max_rotations,
                reset_registration,
                verify_ip,
                timeout_secs,
            )| Config {
                enabled: enabled != 0,
                auto_rotate: auto_rotate != 0,
                route_free_model: route_free_model != 0,
                provider: match provider.as_str() {
                    "mullvad" => Provider::Mullvad,
                    _ => Provider::Warp,
                },
                proxy_port: proxy_port.clamp(1, 65535) as u16,
                mullvad_port: mullvad_port.clamp(1, 65535) as u16,
                mullvad_country,
                mullvad_city,
                mullvad_server,
                max_rotations: max_rotations.clamp(0, 10) as u32,
                reset_registration: reset_registration != 0,
                verify_ip: verify_ip != 0,
                timeout_secs: timeout_secs.clamp(5, 300) as u64,
            },
        )
        .unwrap_or_default())
}

pub async fn save_config(pool: &SqlitePool, config: &Config) -> Result<Config> {
    let config = config.clone().sanitized()?;
    sqlx::query(
        "INSERT INTO warp_config
         (id, enabled, auto_rotate, route_free_model, provider, proxy_port,
          mullvad_port, mullvad_country, mullvad_city, mullvad_server,
          max_rotations, reset_registration, verify_ip, timeout_secs)
         VALUES (1, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(id) DO UPDATE SET
           enabled = excluded.enabled,
           auto_rotate = excluded.auto_rotate,
           route_free_model = excluded.route_free_model,
           provider = excluded.provider,
           proxy_port = excluded.proxy_port,
           mullvad_port = excluded.mullvad_port,
           mullvad_country = excluded.mullvad_country,
           mullvad_city = excluded.mullvad_city,
           mullvad_server = excluded.mullvad_server,
           max_rotations = excluded.max_rotations,
           reset_registration = excluded.reset_registration,
           verify_ip = excluded.verify_ip,
           timeout_secs = excluded.timeout_secs",
    )
    .bind(config.enabled as i64)
    .bind(config.auto_rotate as i64)
    .bind(config.route_free_model as i64)
    .bind(match config.provider {
        Provider::Warp => "warp",
        Provider::Mullvad => "mullvad",
    })
    .bind(i64::from(config.proxy_port))
    .bind(i64::from(config.mullvad_port))
    .bind(&config.mullvad_country)
    .bind(&config.mullvad_city)
    .bind(&config.mullvad_server)
    .bind(i64::from(config.max_rotations))
    .bind(config.reset_registration as i64)
    .bind(config.verify_ip as i64)
    .bind(i64::try_from(config.timeout_secs).unwrap_or(i64::MAX))
    .execute(pool)
    .await?;
    Ok(config)
}

fn clip(text: &str) -> String {
    text.chars()
        .take(400)
        .collect::<String>()
        .replace(['\n', '\r'], " ")
}

async fn cli(args: &[&str], timeout_secs: u64) -> Result<String> {
    let mut command = Command::new("warp-cli");
    command
        .arg("--accept-tos")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let output = tokio::time::timeout(
        Duration::from_secs(timeout_secs.clamp(5, 120)),
        command.output(),
    )
    .await
    .map_err(|_| anyhow!("warp-cli {} timed out", args.join(" ")))?
    .context("Install Cloudflare WARP (warp-cli) to route and rotate the free model")?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    if !output.status.success() {
        let detail = if !stderr.is_empty() { stderr } else { stdout };
        let detail = if detail.is_empty() {
            format!("exit status {}", output.status)
        } else {
            clip(&detail)
        };
        bail!("warp-cli {} failed: {detail}", args.join(" "));
    }
    Ok(stdout)
}

async fn mode_and_port(timeout_secs: u64) -> Result<(String, Option<u16>)> {
    let raw = cli(&["--json", "settings", "list"], timeout_secs).await?;
    let value: serde_json::Value =
        serde_json::from_str(&raw).context("Invalid warp-cli settings output")?;
    let settings = &value["settings"];
    let mode = settings["operation_mode"]
        .as_str()
        .unwrap_or("")
        .to_owned();
    let port = settings["proxy_port"]
        .as_u64()
        .and_then(|port| u16::try_from(port).ok());
    Ok((mode, port))
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub available: bool,
    pub connected: bool,
    pub state: String,
    pub reason: Option<String>,
    pub mode: Option<String>,
    pub proxy_port: Option<u16>,
    pub message: Option<String>,
    pub provider: Provider,
    pub relay: Option<String>,
    pub location: Option<String>,
    pub system_relay: Option<String>,
    pub system_connected: Option<bool>,
}

pub async fn status(config: &Config) -> Status {
    match config.provider {
        Provider::Warp => warp_status(config.timeout_secs).await,
        Provider::Mullvad => crate::mullvad::status(config).await,
    }
}

async fn warp_status(timeout_secs: u64) -> Status {
    match cli(&["--json", "status"], timeout_secs).await {
        Ok(raw) => {
            let value: serde_json::Value = match serde_json::from_str(&raw) {
                Ok(value) => value,
                Err(error) => {
                    return Status {
                        available: false,
                        connected: false,
                        state: "Unavailable".into(),
                        reason: None,
                        mode: None,
                        proxy_port: None,
                        message: Some(format!("Invalid warp-cli status output: {error}")),
                        provider: Provider::Warp,
                        relay: None,
                        location: None,
                        system_relay: None,
                        system_connected: None,
                    }
                }
            };
            let state_value = value["status"].as_str().unwrap_or("Unknown").to_owned();
            let connected = state_value == "Connected";
            let reason = value["reason"].as_str().map(str::to_owned);
            let (mode, proxy_port, message) = match mode_and_port(timeout_secs).await {
                Ok((mode, port)) => (Some(mode), port, None),
                Err(error) => (None, None, Some(clip(&format!("{error:#}")))),
            };
            Status {
                available: true,
                connected,
                state: state_value,
                reason,
                mode,
                proxy_port,
                message,
                provider: Provider::Warp,
                relay: None,
                location: None,
                system_relay: None,
                system_connected: None,
            }
        }
        Err(error) => Status {
            available: false,
            connected: false,
            state: "Unavailable".into(),
            reason: None,
            mode: None,
            proxy_port: None,
            message: Some(clip(&format!("{error:#}"))),
            provider: Provider::Warp,
            relay: None,
            location: None,
            system_relay: None,
            system_connected: None,
        },
    }
}

async fn lock(cancel: &CancellationToken) -> Result<tokio::sync::MutexGuard<'static, ()>> {
    let waiter = LOCK.lock();
    tokio::pin!(waiter);
    tokio::select! {
        guard = &mut waiter => Ok(guard),
        _ = cancel.cancelled() => bail!("Cancelled"),
    }
}

async fn apply_proxy_port(config: &Config) -> Result<()> {
    let port = config.proxy_port.to_string();
    cli(&["proxy", "port", port.as_str()], 15).await?;
    Ok(())
}

async fn wait_for(
    config: &Config,
    cancel: &CancellationToken,
    connected: bool,
) -> Result<Status> {
    let deadline = Instant::now() + Duration::from_secs(config.timeout_secs.clamp(5, 300));
    loop {
        let current = warp_status(config.timeout_secs).await;
        if current.available && current.connected == connected {
            return Ok(current);
        }
        if Instant::now() >= deadline {
            let detail = current
                .message
                .or(current.reason)
                .unwrap_or(current.state);
            bail!(
                "Cloudflare WARP did not {} within {}s ({detail})",
                if connected { "connect" } else { "disconnect" },
                config.timeout_secs
            );
        }
        tokio::select! {
            _ = cancel.cancelled() => bail!("Cancelled"),
            _ = tokio::time::sleep(Duration::from_millis(400)) => {}
        }
    }
}

pub(crate) async fn record_cli_event(
    pool: &SqlitePool,
    kind: &str,
    reason: Option<&str>,
    success: bool,
    duration_ms: u64,
    message: Option<&str>,
) {
    if let Err(error) = record_event(
        pool,
        kind,
        reason,
        None,
        None,
        success,
        1,
        duration_ms,
        message,
    )
    .await
    {
        eprintln!("snowman: could not record WARP event: {error:#}");
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn record_event(
    pool: &SqlitePool,
    kind: &str,
    reason: Option<&str>,
    old_ip: Option<&str>,
    new_ip: Option<&str>,
    success: bool,
    attempts: u32,
    duration_ms: u64,
    message: Option<&str>,
) -> Result<()> {
    analytics::record_warp_event(
        pool,
        WarpEventRecord {
            kind,
            reason,
            old_ip,
            new_ip,
            success,
            attempts: i64::from(attempts),
            duration_ms: i64::try_from(duration_ms).unwrap_or(i64::MAX),
            message,
        },
    )
    .await
}

pub async fn verify_ip(config: &Config) -> Result<String> {
    let proxy_url = config.proxy_url();
    let proxy = reqwest::Proxy::all(&proxy_url)
        .context("Invalid local egress proxy address")?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .user_agent(format!("snowman/{}", env!("CARGO_PKG_VERSION")))
        // Egress checks must only leave through the local WARP proxy. Disable
        // inherited system proxies first so a failed proxy never falls back to
        // a direct connection that would expose the machine's real IP.
        .no_proxy()
        .proxy(proxy)
        .build()
        .context("Could not create IP check client")?;
    let response = client
        .get(IP_CHECK_URL)
        .send()
        .await
        .context("Could not reach the egress IP check")?;
    let response = response
        .error_for_status()
        .context("Egress IP check failed")?;
    let body = response.text().await.context("Egress IP check returned no body")?;
    let ip = body.trim();
    ensure!(
        !ip.is_empty()
            && ip.len() <= 64
            && ip
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() || byte == b'.' || byte == b':'),
        "Egress IP check returned an unexpected address"
    );
    Ok(ip.to_owned())
}

async fn sleep_cancel(cancel: &CancellationToken, millis: u64) -> Result<()> {
    tokio::select! {
        _ = cancel.cancelled() => bail!("Cancelled"),
        _ = tokio::time::sleep(Duration::from_millis(millis)) => Ok(()),
    }
}

pub(crate) async fn verify_changed(
    config: &Config,
    old_ip: Option<&str>,
    cancel: &CancellationToken,
    timeout: Duration,
) -> Result<String> {
    let deadline = Instant::now() + timeout;
    let mut last_ip: Option<String> = None;
    let mut last_error: Option<anyhow::Error> = None;
    loop {
        if cancel.is_cancelled() {
            bail!("Cancelled");
        }
        match verify_ip(config).await {
            Ok(ip) => {
                if old_ip.is_none() || old_ip != Some(ip.as_str()) {
                    return Ok(ip);
                }
                last_ip = Some(ip);
            }
            Err(error) => last_error = Some(error),
        }
        if Instant::now() >= deadline {
            if let Some(ip) = last_ip {
                bail!("Egress IP stayed {ip}");
            }
            return Err(last_error.unwrap_or_else(|| anyhow!("Could not read the WARP egress IP")));
        }
        sleep_cancel(cancel, 500).await?;
    }
}

/// Makes sure the local proxy is listening before free-model traffic is sent.
/// Returns the loopback HTTP proxy URL for the configured egress provider.
pub async fn ensure_ready(
    pool: &SqlitePool,
    config: &Config,
    cancel: &CancellationToken,
) -> Result<Option<String>> {
    if !config.enabled || !config.route_free_model {
        return Ok(None);
    }
    let _guard = lock(cancel).await?;
    match config.provider {
        Provider::Warp => ensure_ready_warp(pool, config, cancel).await,
        Provider::Mullvad => crate::mullvad::ensure_ready(pool, config, cancel).await,
    }
}

async fn ensure_ready_warp(
    pool: &SqlitePool,
    config: &Config,
    cancel: &CancellationToken,
) -> Result<Option<String>> {
    let mut current = warp_status(config.timeout_secs).await;
    if !current.available {
        bail!(
            "{}",
            current
                .message
                .unwrap_or_else(|| "Cloudflare WARP is unavailable".into())
        );
    }
    let mode = current
        .mode
        .clone()
        .context("Could not read the Cloudflare WARP mode")?;
    // Fail closed: route free-model traffic only through the explicit local WARP
    // proxy so a tunnel drop can never silently fall back to the real connection.
    ensure!(
        mode == "proxy",
        "Cloudflare WARP is in {mode} mode; switch WARP to Proxy mode to route the free model"
    );
    if current.proxy_port != Some(config.proxy_port) {
        apply_proxy_port(config)
            .await
            .context("Could not configure the WARP proxy port")?;
        sleep_cancel(cancel, 250).await?;
        current = warp_status(config.timeout_secs).await;
        if !current.available {
            bail!(
                "{}",
                current
                    .message
                    .unwrap_or_else(|| "Cloudflare WARP became unavailable".into())
            );
        }
    }
    if !current.connected {
        let started = Instant::now();
        let result = async {
            cli(&["connect"], config.timeout_secs)
                .await
                .context("Could not connect Cloudflare WARP")?;
            wait_for(config, cancel, true).await
        }
        .await;
        let ok = result.is_ok();
        let message = result.as_ref().err().map(|error| clip(&format!("{error:#}")));
        record_cli_event(
            pool,
            "connect",
            Some("auto"),
            ok,
            started.elapsed().as_millis() as u64,
            message.as_deref(),
        )
        .await;
        if let Err(error) = result {
            return Err(error);
        }
    }
    Ok(Some(config.proxy_url()))
}

pub async fn connect(
    pool: &SqlitePool,
    config: &Config,
    cancel: &CancellationToken,
) -> Result<Status> {
    let _guard = lock(cancel).await?;
    let started = Instant::now();
    let result = match config.provider {
        Provider::Warp => connect_warp(config, cancel).await,
        Provider::Mullvad => crate::mullvad::connect(config, cancel).await,
    };
    let ok = result.is_ok();
    let message = match &result {
        Ok(status) if config.provider == Provider::Mullvad => status
            .relay
            .as_ref()
            .map(|relay| format!("Snowman Mullvad exit via {relay}")),
        Ok(_) => None,
        Err(error) => Some(clip(&format!("{error:#}"))),
    };
    record_cli_event(
        pool,
        "connect",
        Some("manual"),
        ok,
        started.elapsed().as_millis() as u64,
        message.as_deref(),
    )
    .await;
    result
}

async fn connect_warp(config: &Config, cancel: &CancellationToken) -> Result<Status> {
    let current = warp_status(config.timeout_secs).await;
    if !current.available {
        bail!(
            "{}",
            current
                .message
                .unwrap_or_else(|| "Cloudflare WARP is unavailable".into())
        );
    }
    if current.mode.as_deref() == Some("proxy") {
        apply_proxy_port(config)
            .await
            .context("Could not configure the WARP proxy port")?;
    }
    cli(&["connect"], config.timeout_secs)
        .await
        .context("Could not connect Cloudflare WARP")?;
    wait_for(config, cancel, true).await
}

pub async fn disconnect(
    pool: &SqlitePool,
    config: &Config,
    cancel: &CancellationToken,
) -> Result<Status> {
    let _guard = lock(cancel).await?;
    let started = Instant::now();
    let result = match config.provider {
        Provider::Warp => disconnect_warp(config, cancel).await,
        Provider::Mullvad => crate::mullvad::disconnect(config).await,
    };
    let ok = result.is_ok();
    let message = match &result {
        Ok(_) if config.provider == Provider::Mullvad => {
            Some("Snowman Mullvad route stopped; Mullvad VPN left connected".to_owned())
        }
        Ok(_) => None,
        Err(error) => Some(clip(&format!("{error:#}"))),
    };
    record_cli_event(
        pool,
        "disconnect",
        Some("manual"),
        ok,
        started.elapsed().as_millis() as u64,
        message.as_deref(),
    )
    .await;
    result
}

async fn disconnect_warp(config: &Config, cancel: &CancellationToken) -> Result<Status> {
    cli(&["disconnect"], config.timeout_secs)
        .await
        .context("Could not disconnect Cloudflare WARP")?;
    wait_for(config, cancel, false).await
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RotationOutcome {
    pub success: bool,
    pub attempts: u32,
    pub old_ip: Option<String>,
    pub new_ip: Option<String>,
    pub duration_ms: u64,
    pub message: String,
    pub relay: Option<String>,
}

async fn rotate_attempt(
    config: &Config,
    cancel: &CancellationToken,
) -> RotationOutcome {
    match config.provider {
        Provider::Warp => rotate_attempt_warp(config, cancel).await,
        Provider::Mullvad => crate::mullvad::rotate_attempt(config, cancel).await,
    }
}

/// One WARP rotation attempt. In proxy mode it first re-binds the local WARP proxy
/// port (fast, keeps the tunnel up) and verifies the egress IP changed. If that
/// did not move the IP, it falls back to a full reconnect (optionally resetting
/// the WARP registration) and verifies again.
async fn rotate_attempt_warp(
    config: &Config,
    cancel: &CancellationToken,
) -> RotationOutcome {
    let started = Instant::now();
    let result: Result<(Option<String>, Option<String>)> = async {
        let current = warp_status(config.timeout_secs).await;
        if !current.available {
            bail!(
                "{}",
                current
                    .message
                    .unwrap_or_else(|| "Cloudflare WARP is unavailable".into())
            );
        }
        let mode = current
            .mode
            .clone()
            .context("Could not read the Cloudflare WARP mode")?;
        ensure!(
            matches!(mode.as_str(), "proxy" | "warp"),
            "Cloudflare WARP is in {mode} mode; use Warp or Proxy mode to change egress IP"
        );
        let via_proxy = mode == "proxy";
        if via_proxy && current.proxy_port != Some(config.proxy_port) {
            apply_proxy_port(config)
                .await
                .context("Could not configure the WARP proxy port")?;
        }
        let mut old_ip = None;
        if via_proxy && config.verify_ip {
            old_ip = verify_ip(config).await.ok();
        }
        if via_proxy {
            let alt_port = if config.proxy_port == 40001 { 40002 } else { 40001 };
            let alt = alt_port.to_string();
            let configured = config.proxy_port.to_string();
            let nudge = async {
                cli(&["proxy", "port", alt.as_str()], config.timeout_secs)
                    .await
                    .context("Could not re-bind the WARP proxy port")?;
                tokio::time::sleep(Duration::from_millis(180)).await;
                cli(&["proxy", "port", configured.as_str()], config.timeout_secs)
                    .await
                    .context("Could not restore the WARP proxy port")?;
                sleep_cancel(cancel, 450).await?;
                if config.verify_ip {
                    let ip = verify_ip(config).await?;
                    ensure!(
                        old_ip.as_deref() != Some(ip.as_str()),
                        "Egress IP stayed {ip}"
                    );
                    Ok(Some(ip))
                } else {
                    Ok(None)
                }
            }
            .await;
            match nudge {
                Ok(new_ip) => return Ok((old_ip, new_ip)),
                Err(error) => {
                    if cancel.is_cancelled() {
                        return Err(error);
                    }
                }
            }
        }
        // Full reconnect fallback. Restore the configured proxy port in case the
        // fast port nudge failed partway through.
        if via_proxy {
            let _ = apply_proxy_port(config).await;
        }
        let _ = cli(&["disconnect"], config.timeout_secs).await;
        if config.reset_registration {
            cli(&["registration", "delete"], config.timeout_secs)
                .await
                .context("Could not clear the WARP registration")?;
            cli(&["registration", "new"], config.timeout_secs)
                .await
                .context("Could not create a new WARP registration")?;
        }
        if via_proxy {
            apply_proxy_port(config)
                .await
                .context("Could not configure the WARP proxy port")?;
        }
        cli(&["connect"], config.timeout_secs)
            .await
            .context("Could not connect Cloudflare WARP")?;
        wait_for(config, cancel, true).await?;
        let new_ip = if via_proxy && config.verify_ip {
            sleep_cancel(cancel, 550).await?;
            Some(verify_changed(config, old_ip.as_deref(), cancel, Duration::from_secs(4)).await?)
        } else {
            sleep_cancel(cancel, 350).await?;
            None
        };
        Ok((old_ip, new_ip))
    }
    .await;
    let (old_ip, new_ip) = match &result {
        Ok((old_ip, new_ip)) => (old_ip.clone(), new_ip.clone()),
        Err(_) => (None, None),
    };
    let success = result.is_ok();
    let message = match &result {
        Ok((_, Some(ip))) => format!("New WARP egress IP {ip}"),
        Ok((_, None)) => "Cloudflare WARP rotated".to_owned(),
        Err(error) => clip(&format!("{error:#}")),
    };
    RotationOutcome {
        success,
        attempts: 1,
        old_ip,
        new_ip,
        duration_ms: started.elapsed().as_millis() as u64,
        message,
        relay: None,
    }
}

/// Rotate the egress IP, retrying up to the configured limit until the IP
/// actually changes. Records one aggregate event for the dashboard.
pub async fn rotate(
    pool: &SqlitePool,
    config: &Config,
    reason: Option<&str>,
    cancel: &CancellationToken,
) -> RotationOutcome {
    let started = Instant::now();
    let max_cycles = config.max_rotations.clamp(1, 10);
    let mut attempts = 0u32;
    let mut first_old_ip: Option<String> = None;
    let mut last: Option<RotationOutcome> = None;
    let _guard = match lock(cancel).await {
        Ok(guard) => guard,
        Err(error) => {
            return RotationOutcome {
                success: false,
                attempts: 0,
                old_ip: None,
                new_ip: None,
                duration_ms: started.elapsed().as_millis() as u64,
                message: clip(&format!("{error:#}")),
                relay: None,
            }
        }
    };
    if config.provider == Provider::Mullvad {
        crate::mullvad::begin_rotation().await;
    }
    for _ in 0..max_cycles {
        let outcome = rotate_attempt(config, cancel).await;
        attempts += 1;
        if first_old_ip.is_none() {
            first_old_ip = outcome.old_ip.clone();
        }
        let done = outcome.success || cancel.is_cancelled();
        last = Some(outcome);
        if done {
            break;
        }
    }
    drop(_guard);
    let last = last.unwrap_or(RotationOutcome {
        success: false,
        attempts: 0,
        old_ip: None,
        new_ip: None,
        duration_ms: 0,
        message: "Egress rotation did not run".into(),
        relay: None,
    });
    let outcome = RotationOutcome {
        success: last.success,
        attempts,
        old_ip: first_old_ip.or(last.old_ip),
        new_ip: last.new_ip,
        duration_ms: started.elapsed().as_millis() as u64,
        message: last.message,
        relay: last.relay,
    };
    if let Err(error) = record_event(
        pool,
        "rotate",
        reason,
        outcome.old_ip.as_deref(),
        outcome.new_ip.as_deref(),
        outcome.success,
        outcome.attempts,
        outcome.duration_ms,
        Some(&outcome.message),
    )
    .await
    {
        eprintln!("snowman: could not record WARP event: {error:#}");
    }
    outcome
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Probe {
    pub ip: Option<String>,
    pub via_proxy: bool,
    pub error: Option<String>,
    pub relay: Option<String>,
}

pub async fn probe(config: &Config) -> Probe {
    match config.provider {
        Provider::Warp => probe_warp(config).await,
        Provider::Mullvad => crate::mullvad::probe(config).await,
    }
}

async fn probe_warp(config: &Config) -> Probe {
    let hidden = |error: &str| Probe {
        ip: None,
        via_proxy: true,
        error: Some(clip(error)),
        relay: None,
    };
    let current = warp_status(config.timeout_secs).await;
    if !current.available {
        return hidden(
            current
                .message
                .as_deref()
                .unwrap_or("Cloudflare WARP is unavailable; egress IP hidden"),
        );
    }
    if !current.connected {
        return hidden("Cloudflare WARP is disconnected; egress IP hidden");
    }
    if current.mode.as_deref() != Some("proxy") {
        return hidden(
            "Egress IP checks run only through WARP Proxy mode; switch WARP to Proxy mode to check it",
        );
    }
    if current.proxy_port != Some(config.proxy_port) {
        return hidden(&format!(
            "WARP proxy is on port {} but Snowman expects {}; egress IP hidden",
            current
                .proxy_port
                .map(|port| port.to_string())
                .unwrap_or_else(|| "unknown".into()),
            config.proxy_port
        ));
    }
    match verify_ip(config).await {
        Ok(ip) => Probe {
            ip: Some(ip),
            via_proxy: true,
            error: None,
            relay: None,
        },
        Err(error) => Probe {
            ip: None,
            via_proxy: true,
            error: Some(clip(&format!("{error:#}"))),
            relay: None,
        },
    }
}

/// Applies saved provider changes to Snowman's own egress helpers. Saving a
/// WARP config tears down any Mullvad loopback bridge; saving a Mullvad config
/// rebinds the bridge port and switches Snowman's relay if the location changed.
pub async fn apply_config(config: &Config) -> Result<()> {
    let token = CancellationToken::new();
    let _guard = lock(&token).await?;
    crate::mullvad::apply_config(config, &token).await
}

pub async fn mullvad_catalog(timeout_secs: u64) -> Result<crate::mullvad::RelayCatalog> {
    crate::mullvad::catalog(timeout_secs).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_config_ranges() {
        assert!(Config {
            proxy_port: 0,
            ..Config::default()
        }
        .sanitized()
        .is_err());
        assert!(Config {
            max_rotations: 11,
            ..Config::default()
        }
        .sanitized()
        .is_err());
        assert!(Config {
            timeout_secs: 4,
            ..Config::default()
        }
        .sanitized()
        .is_err());
        let config = Config::default().sanitized().unwrap();
        assert_eq!(config.proxy_url(), "http://127.0.0.1:40000");
        let mullvad = Config {
            provider: Provider::Mullvad,
            mullvad_port: 40010,
            ..Config::default()
        }
        .sanitized()
        .unwrap();
        assert_eq!(mullvad.proxy_url(), "http://127.0.0.1:40010");
        assert!(Config {
            mullvad_port: 0,
            ..Config::default()
        }
        .sanitized()
        .is_err());
        assert!(Config {
            mullvad_country: "bad code!".into(),
            ..Config::default()
        }
        .sanitized()
        .is_err());
    }

    #[tokio::test]
    async fn config_round_trips_through_sqlite() {
        let dir = tempfile::tempdir().unwrap();
        let pool = crate::store::open(&dir.path().join("workspace.sqlite3"))
            .await
            .unwrap();
        let defaults = load_config(&pool).await.unwrap();
        assert!(defaults.enabled && defaults.auto_rotate && defaults.reset_registration);
        let saved = save_config(
            &pool,
            &Config {
                enabled: false,
                provider: Provider::Mullvad,
                proxy_port: 40001,
                mullvad_port: 40011,
                mullvad_country: "SE".into(),
                mullvad_city: "GOT".into(),
                mullvad_server: "se-got-wg-001".into(),
                max_rotations: 2,
                ..Config::default()
            },
        )
        .await
        .unwrap();
        assert!(!saved.enabled);
        assert_eq!(saved.mullvad_country, "se");
        assert_eq!(saved.mullvad_server, "se-got-wg-001");
        let loaded = load_config(&pool).await.unwrap();
        assert_eq!(loaded.proxy_port, 40001);
        assert_eq!(loaded.mullvad_port, 40011);
        assert_eq!(loaded.provider, Provider::Mullvad);
        assert_eq!(loaded.mullvad_city, "got");
        assert_eq!(loaded.max_rotations, 2);
        assert!(!loaded.enabled);
    }

    #[tokio::test]
    async fn proxy_failure_never_falls_back_to_direct_ip() {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let config = Config {
            proxy_port: port,
            ..Config::default()
        };
        assert!(verify_ip(&config).await.is_err());
    }

    #[tokio::test]
    #[ignore = "touches the local Cloudflare WARP daemon"]
    async fn live_rotation_changes_egress_ip() {
        let dir = tempfile::tempdir().unwrap();
        let pool = crate::store::open(&dir.path().join("workspace.sqlite3"))
            .await
            .unwrap();
        let config = load_config(&pool).await.unwrap();
        let token = CancellationToken::new();
        let outcome = rotate(&pool, &config, Some("test"), &token).await;
        assert!(outcome.success, "{}", outcome.message);
        let new_ip = outcome.new_ip.as_deref().expect("verified new IP");
        if let Some(old_ip) = outcome.old_ip.as_deref() {
            assert_ne!(old_ip, new_ip);
        }
        let events = analytics::warp_events(&pool, 10).await.unwrap();
        assert!(!events.is_empty());
    }
}

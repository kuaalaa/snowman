use crate::warp::{Config, Probe, Provider, RotationOutcome, Status};
use anyhow::{anyhow, bail, ensure, Context, Result};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    net::{Ipv4Addr, Ipv6Addr},
    process::Stdio,
    sync::{Arc, OnceLock, RwLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    process::Command,
    sync::Mutex,
};
use tokio_util::sync::CancellationToken;

const SOCKS_PORT: u16 = 1080;
const MAX_PROXY_HEADER: usize = 16 * 1024;
const UPSTREAM_TIMEOUT: Duration = Duration::from_secs(10);
const RECENT_LIMIT: usize = 24;

fn clip(text: &str) -> String {
    text.chars()
        .take(400)
        .collect::<String>()
        .replace(['\n', '\r'], " ")
}

async fn cli(args: &[&str], timeout_secs: u64) -> Result<String> {
    let mut command = Command::new("mullvad");
    command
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
    .map_err(|_| anyhow!("mullvad {} timed out", args.join(" ")))?
    .context("Install Mullvad VPN (mullvad CLI) to route Snowman through Mullvad")?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    if !output.status.success() {
        let detail = if !stderr.is_empty() { stderr } else { stdout };
        let detail = if detail.is_empty() {
            format!("exit status {}", output.status)
        } else {
            clip(&detail)
        };
        bail!("mullvad {} failed: {detail}", args.join(" "));
    }
    Ok(stdout)
}

#[derive(Clone, Debug)]
pub struct CliStatus {
    pub connected: bool,
    pub state: String,
    pub relay: Option<String>,
    pub city: Option<String>,
    pub country: Option<String>,
    pub ipv4: Option<String>,
}

pub async fn cli_status(timeout_secs: u64) -> Result<CliStatus> {
    let raw = cli(&["status", "-j"], timeout_secs).await?;
    let value: serde_json::Value =
        serde_json::from_str(&raw).context("Invalid mullvad status output")?;
    let state = value["state"]
        .as_str()
        .unwrap_or("unknown")
        .to_ascii_lowercase();
    let location = &value["details"]["location"];
    Ok(CliStatus {
        connected: state == "connected",
        state,
        relay: location["hostname"]
            .as_str()
            .filter(|text| !text.is_empty())
            .map(str::to_owned),
        city: location["city"].as_str().map(str::to_owned),
        country: location["country"].as_str().map(str::to_owned),
        ipv4: location["ipv4"].as_str().map(str::to_owned),
    })
}

async fn ensure_tunnel_connected(timeout_secs: u64, cancel: &CancellationToken) -> Result<CliStatus> {
    let current = cli_status(timeout_secs).await?;
    if current.connected {
        return Ok(current);
    }
    if current.state != "connecting" && current.state != "disconnecting" {
        cli(&["connect"], timeout_secs)
            .await
            .context("Could not connect Mullvad VPN")?;
    }
    let deadline = Instant::now() + Duration::from_secs(timeout_secs.clamp(5, 300));
    loop {
        if cancel.is_cancelled() {
            bail!("Cancelled");
        }
        let current = cli_status(timeout_secs).await?;
        if current.connected {
            return Ok(current);
        }
        if current.state == "error" {
            bail!("Mullvad VPN reported a connection error");
        }
        if Instant::now() >= deadline {
            bail!(
                "Mullvad VPN did not connect within {}s ({})",
                timeout_secs,
                current.state
            );
        }
        tokio::select! {
            _ = cancel.cancelled() => bail!("Cancelled"),
            _ = tokio::time::sleep(Duration::from_millis(400)) => {}
        }
    }
}

#[derive(Clone, Debug)]
pub struct Relay {
    pub hostname: String,
    pub country_code: String,
    pub country_name: String,
    pub city_code: String,
    pub city_name: String,
    pub socks_host: String,
    pub ipv4: Option<String>,
}

impl Relay {
    pub fn location(&self) -> String {
        if self.city_name.eq_ignore_ascii_case(&self.country_name) {
            self.city_name.clone()
        } else {
            format!("{}, {}", self.city_name, self.country_name)
        }
    }
}

fn parse_name_code(text: &str) -> Option<(String, String)> {
    let open = text.rfind('(')?;
    let close = text[open..].find(')')? + open;
    let name = text[..open].trim();
    let code = text[open + 1..close].trim().to_ascii_lowercase();
    if name.is_empty() || code.is_empty() {
        return None;
    }
    Some((name.to_owned(), code))
}

pub fn socks_host_for(hostname: &str) -> Result<String> {
    let host = hostname
        .trim()
        .trim_end_matches(".relays.mullvad.net")
        .trim_end_matches('.');
    let socks = host.replacen("-wg-", "-wg-socks5-", 1);
    ensure!(
        socks != host && !host.is_empty(),
        "Mullvad relay {hostname} has no SOCKS5 proxy name"
    );
    Ok(format!("{socks}.relays.mullvad.net"))
}

pub fn parse_relay_list(text: &str) -> Vec<Relay> {
    let mut relays = Vec::new();
    let mut country_code = String::new();
    let mut country_name = String::new();
    let mut city_code = String::new();
    let mut city_name = String::new();
    for raw in text.lines() {
        if raw.trim().is_empty() {
            continue;
        }
        let tabs = raw.bytes().take_while(|byte| *byte == b'\t').count();
        let line = raw.trim();
        match tabs {
            0 => {
                if let Some((name, code)) = parse_name_code(line) {
                    country_name = name;
                    country_code = code;
                    city_code.clear();
                    city_name.clear();
                }
            }
            1 => {
                let head = line.split(" @ ").next().unwrap_or(line);
                if let Some((name, code)) = parse_name_code(head) {
                    city_name = name;
                    city_code = code;
                }
            }
            _ => {
                let Some(hostname) = line.split_whitespace().next() else {
                    continue;
                };
                if country_code.is_empty() || city_code.is_empty() {
                    continue;
                }
                let Ok(socks_host) = socks_host_for(hostname) else {
                    continue;
                };
                let ipv4 = line
                    .find('(')
                    .and_then(|start| {
                        let rest = &line[start + 1..];
                        let end = rest.find(|c| c == ',' || c == ')')?;
                        Some(rest[..end].trim().to_owned())
                    })
                    .filter(|ip| ip.parse::<Ipv4Addr>().is_ok());
                relays.push(Relay {
                    hostname: hostname.to_owned(),
                    country_code: country_code.clone(),
                    country_name: country_name.clone(),
                    city_code: city_code.clone(),
                    city_name: city_name.clone(),
                    socks_host,
                    ipv4,
                });
            }
        }
    }
    relays
}

async fn list_relays(timeout_secs: u64) -> Result<Vec<Relay>> {
    let raw = cli(&["relay", "list"], timeout_secs).await?;
    let relays = parse_relay_list(&raw);
    ensure!(!relays.is_empty(), "mullvad relay list returned no relays");
    Ok(relays)
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayInfo {
    pub hostname: String,
    pub socks_host: String,
    pub ipv4: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CityInfo {
    pub city_code: String,
    pub city_name: String,
    pub relays: Vec<RelayInfo>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CountryInfo {
    pub country_code: String,
    pub country_name: String,
    pub cities: Vec<CityInfo>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayCatalog {
    pub countries: Vec<CountryInfo>,
    pub system_relay: Option<String>,
    pub system_connected: bool,
}

pub fn build_catalog(relays: Vec<Relay>) -> Vec<CountryInfo> {
    let mut countries: BTreeMap<String, CountryInfo> = BTreeMap::new();
    for relay in relays {
        let country = countries
            .entry(relay.country_code.clone())
            .or_insert_with(|| CountryInfo {
                country_code: relay.country_code.clone(),
                country_name: relay.country_name.clone(),
                cities: Vec::new(),
            });
        let city = match country
            .cities
            .iter_mut()
            .find(|city| city.city_code == relay.city_code)
        {
            Some(city) => city,
            None => {
                country.cities.push(CityInfo {
                    city_code: relay.city_code.clone(),
                    city_name: relay.city_name.clone(),
                    relays: Vec::new(),
                });
                country.cities.last_mut().expect("city just inserted")
            }
        };
        city.relays.push(RelayInfo {
            hostname: relay.hostname,
            socks_host: relay.socks_host,
            ipv4: relay.ipv4,
        });
    }
    let mut list: Vec<CountryInfo> = countries.into_values().collect();
    list.sort_by(|a, b| {
        a.country_name
            .to_lowercase()
            .cmp(&b.country_name.to_lowercase())
    });
    for country in &mut list {
        country
            .cities
            .sort_by(|a, b| a.city_name.to_lowercase().cmp(&b.city_name.to_lowercase()));
        for city in &mut country.cities {
            city.relays.sort_by(|a, b| a.hostname.cmp(&b.hostname));
        }
    }
    list
}

pub async fn catalog(timeout_secs: u64) -> Result<RelayCatalog> {
    let relays = list_relays(timeout_secs).await?;
    let system = cli_status(timeout_secs).await.ok();
    Ok(RelayCatalog {
        countries: build_catalog(relays),
        system_relay: system.as_ref().and_then(|status| status.relay.clone()),
        system_connected: system.as_ref().map(|status| status.connected).unwrap_or(false),
    })
}

fn random_index(len: usize) -> usize {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0);
    let mixed = nanos
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    ((mixed >> 33) as usize) % len.max(1)
}

fn pick_relay(
    relays: &[Relay],
    config: &Config,
    exclude: &[String],
    prefer_server: bool,
) -> Result<Relay> {
    let country = config.mullvad_country.trim().to_ascii_lowercase();
    ensure!(
        !country.is_empty(),
        "Choose a Mullvad country in Settings → WARP before connecting."
    );
    let city = config.mullvad_city.trim().to_ascii_lowercase();
    let server = config.mullvad_server.trim().to_ascii_lowercase();
    let excluded = |relay: &&Relay| {
        exclude
            .iter()
            .any(|name| name.eq_ignore_ascii_case(&relay.hostname))
    };
    let matching_country: Vec<&Relay> = relays
        .iter()
        .filter(|relay| relay.country_code.eq_ignore_ascii_case(&country))
        .collect();
    ensure!(
        !matching_country.is_empty(),
        "No Mullvad relays found for country {country}"
    );
    if prefer_server && !server.is_empty() {
        if let Some(exact) = matching_country.iter().find(|relay| {
            relay.hostname.eq_ignore_ascii_case(&server)
                && (city.is_empty() || relay.city_code.eq_ignore_ascii_case(&city))
                && !excluded(relay)
        }) {
            return Ok((*exact).clone());
        }
    }
    let in_city = |relay: &&Relay| city.is_empty() || relay.city_code.eq_ignore_ascii_case(&city);
    let candidates: Vec<&Relay> = matching_country
        .iter()
        .filter(|relay| in_city(relay) && !excluded(relay))
        .copied()
        .collect();
    let scope = if city.is_empty() {
        config.mullvad_country.trim().to_owned()
    } else {
        format!("{} / {}", config.mullvad_country.trim(), config.mullvad_city.trim())
    };
    ensure!(
        !candidates.is_empty(),
        "No unused Mullvad relay left in {scope}; choose Any city or another country to rotate."
    );
    let index = random_index(candidates.len());
    Ok(candidates[index].clone())
}

#[derive(Clone, Debug)]
struct ActiveRoute {
    relay: String,
    socks_host: String,
    socks_port: u16,
    country_code: String,
    country_name: String,
    city_code: String,
    city_name: String,
}

impl ActiveRoute {
    fn from_relay(relay: &Relay) -> Self {
        Self {
            relay: relay.hostname.clone(),
            socks_host: relay.socks_host.clone(),
            socks_port: SOCKS_PORT,
            country_code: relay.country_code.clone(),
            country_name: relay.country_name.clone(),
            city_code: relay.city_code.clone(),
            city_name: relay.city_name.clone(),
        }
    }

    fn location(&self) -> String {
        if self.city_name.eq_ignore_ascii_case(&self.country_name) {
            self.city_name.clone()
        } else {
            format!("{}, {}", self.city_name, self.country_name)
        }
    }
}

struct BridgeState {
    port: Option<u16>,
    task: Option<tokio::task::JoinHandle<()>>,
    route: Arc<RwLock<Option<ActiveRoute>>>,
    recent: Vec<String>,
}

static BRIDGE: OnceLock<Mutex<BridgeState>> = OnceLock::new();

fn bridge() -> &'static Mutex<BridgeState> {
    BRIDGE.get_or_init(|| {
        Mutex::new(BridgeState {
            port: None,
            task: None,
            route: Arc::new(RwLock::new(None)),
            recent: Vec::new(),
        })
    })
}

async fn bridge_snapshot() -> (Option<u16>, Option<ActiveRoute>, Vec<String>) {
    let state = bridge().lock().await;
    let route = state
        .route
        .read()
        .ok()
        .and_then(|guard| guard.clone());
    (state.port, route, state.recent.clone())
}

async fn ensure_listener(port: u16) -> Result<()> {
    let mut state = bridge().lock().await;
    if state.port == Some(port)
        && state
            .task
            .as_ref()
            .map(|task| !task.is_finished())
            .unwrap_or(false)
    {
        return Ok(());
    }
    if let Some(task) = state.task.take() {
        task.abort();
        let _ = task.await;
    }
    let listener = TcpListener::bind(("127.0.0.1", port)).await.with_context(|| {
        format!(
            "Could not bind Snowman's Mullvad proxy on 127.0.0.1:{port}. Close the app using that port or change the Mullvad proxy port in WARP settings."
        )
    })?;
    let route = state.route.clone();
    let task = tokio::spawn(async move {
        accept_loop(listener, route).await;
    });
    state.port = Some(port);
    state.task = Some(task);
    Ok(())
}

async fn restore_route(route: &ActiveRoute) {
    let state = bridge().lock().await;
    if let Ok(mut guard) = state.route.write() {
        *guard = Some(route.clone());
    };
}

async fn activate_route(relay: &Relay) {
    let mut state = bridge().lock().await;
    if let Ok(mut guard) = state.route.write() {
        *guard = Some(ActiveRoute::from_relay(relay));
    }
    state.recent.push(relay.hostname.clone());
    if state.recent.len() > RECENT_LIMIT {
        let excess = state.recent.len() - RECENT_LIMIT;
        state.recent.drain(..excess);
    }
}

pub async fn stop_bridge() {
    let mut state = bridge().lock().await;
    if let Some(task) = state.task.take() {
        task.abort();
        let _ = task.await;
    }
    state.port = None;
    if let Ok(mut guard) = state.route.write() {
        *guard = None;
    }
    state.recent.clear();
}

/// Clears per-cycle relay history so a later rotation can reuse exits that
/// were only avoided during an earlier rotation's immediate retries.
pub async fn begin_rotation() {
    bridge().lock().await.recent.clear();
}

fn route_matches(route: &ActiveRoute, config: &Config) -> bool {
    let country = config.mullvad_country.trim();
    if country.is_empty() || !route.country_code.eq_ignore_ascii_case(country) {
        return false;
    }
    let city = config.mullvad_city.trim();
    if !city.is_empty() && !route.city_code.eq_ignore_ascii_case(city) {
        return false;
    }
    let server = config.mullvad_server.trim();
    if !server.is_empty() && !route.relay.eq_ignore_ascii_case(server) {
        return false;
    }
    true
}

async fn activate_preferred(config: &Config, cancel: &CancellationToken) -> Result<ActiveRoute> {
    let relays = list_relays(config.timeout_secs).await?;
    ensure_listener(config.mullvad_port).await?;
    let (_, current, _) = bridge_snapshot().await;
    if let Some(route) = &current {
        if route_matches(route, config) {
            return Ok(route.clone());
        }
    }
    let mut exclude: Vec<String> = current
        .as_ref()
        .map(|route| vec![route.relay.clone()])
        .unwrap_or_default();
    let mut last_error: Option<anyhow::Error> = None;
    for attempt in 0..4 {
        if cancel.is_cancelled() {
            bail!("Cancelled");
        }
        let relay = pick_relay(&relays, config, &exclude, attempt == 0)?;
        activate_route(&relay).await;
        if !config.verify_ip {
            return Ok(ActiveRoute::from_relay(&relay));
        }
        match crate::warp::verify_ip(config).await {
            Ok(_) => return Ok(ActiveRoute::from_relay(&relay)),
            Err(error) => {
                last_error = Some(error);
                exclude.push(relay.hostname.clone());
            }
        }
    }
    stop_bridge().await;
    Err(last_error.unwrap_or_else(|| anyhow!("No working Mullvad exit relay found for this location")))
}

pub async fn status(config: &Config) -> Status {
    let cli_status = match cli_status(config.timeout_secs).await {
        Ok(status) => status,
        Err(error) => {
            return Status {
                available: false,
                connected: false,
                state: "Unavailable".into(),
                reason: None,
                mode: Some("socks5".into()),
                proxy_port: None,
                message: Some(clip(&format!("{error:#}"))),
                provider: Provider::Mullvad,
                relay: None,
                location: None,
                system_relay: None,
                system_connected: None,
            };
        }
    };
    let (bridge_port, route, _) = bridge_snapshot().await;
    let system_connected = cli_status.connected;
    let route_active = route.is_some();
    let port_ok = bridge_port == Some(config.mullvad_port);
    let connected = system_connected && route_active && port_ok;
    let (state, message) = if !system_connected {
        let label = match cli_status.state.as_str() {
            "connecting" => "Connecting",
            "disconnecting" => "Disconnecting",
            "error" => "Error",
            _ => "Disconnected",
        };
        (
            label.to_owned(),
            Some("Mullvad VPN is not connected. Connect Mullvad VPN or click Connect to bring it up.".into()),
        )
    } else if !route_active {
        (
            "Route stopped".to_owned(),
            Some("Mullvad VPN is connected, but Snowman is not routing through a Mullvad exit. Click Connect.".into()),
        )
    } else if !port_ok {
        (
            "Port changed".to_owned(),
            Some(format!(
                "Snowman's Mullvad proxy is on port {} but settings expect {}. Save settings or click Connect to rebind.",
                bridge_port
                    .map(|port| port.to_string())
                    .unwrap_or_else(|| "none".into()),
                config.mullvad_port
            )),
        )
    } else {
        ("Connected".to_owned(), None)
    };
    Status {
        available: true,
        connected,
        state,
        reason: None,
        mode: Some("socks5".into()),
        proxy_port: bridge_port,
        message,
        provider: Provider::Mullvad,
        relay: route.as_ref().map(|route| route.relay.clone()),
        location: route.as_ref().map(ActiveRoute::location),
        system_relay: cli_status.relay.clone(),
        system_connected: Some(system_connected),
    }
}

pub async fn connect(config: &Config, cancel: &CancellationToken) -> Result<Status> {
    ensure_tunnel_connected(config.timeout_secs, cancel).await?;
    activate_preferred(config, cancel).await?;
    let current = status(config).await;
    ensure!(
        current.connected,
        "{}",
        current
            .message
            .unwrap_or_else(|| "Snowman's Mullvad route did not stay connected".into())
    );
    Ok(current)
}

pub async fn disconnect(config: &Config) -> Result<Status> {
    stop_bridge().await;
    Ok(status(config).await)
}

pub async fn probe(config: &Config) -> Probe {
    let hidden = |error: &str| Probe {
        ip: None,
        via_proxy: true,
        error: Some(clip(error)),
        relay: None,
    };
    let current = status(config).await;
    if !current.available {
        return hidden(
            current
                .message
                .as_deref()
                .unwrap_or("Mullvad VPN is unavailable; egress IP hidden"),
        );
    }
    if current.system_connected == Some(false) {
        return hidden("Mullvad VPN is not connected; egress IP hidden");
    }
    if !current.connected {
        return hidden(
            current
                .message
                .as_deref()
                .unwrap_or("Snowman's Mullvad route is stopped; egress IP hidden"),
        );
    }
    if current.mode.as_deref() != Some("socks5") || current.proxy_port != Some(config.mullvad_port) {
        return hidden("Mullvad proxy port does not match settings; egress IP hidden");
    }
    match crate::warp::verify_ip(config).await {
        Ok(ip) => Probe {
            ip: Some(ip),
            via_proxy: true,
            error: None,
            relay: current.relay,
        },
        Err(error) => Probe {
            ip: None,
            via_proxy: true,
            error: Some(clip(&format!("{error:#}"))),
            relay: current.relay,
        },
    }
}

pub async fn ensure_ready(
    pool: &sqlx::SqlitePool,
    config: &Config,
    cancel: &CancellationToken,
) -> Result<Option<String>> {
    let current = cli_status(config.timeout_secs).await?;
    if !current.connected {
        let started = Instant::now();
        let result = ensure_tunnel_connected(config.timeout_secs, cancel).await;
        let ok = result.is_ok();
        let message = result
            .as_ref()
            .err()
            .map(|error| clip(&format!("{error:#}")));
        crate::warp::record_cli_event(
            pool,
            "connect",
            Some("auto"),
            ok,
            started.elapsed().as_millis() as u64,
            message.as_deref(),
        )
        .await;
        result?;
    }
    activate_preferred(config, cancel).await?;
    Ok(Some(config.proxy_url()))
}

pub async fn apply_config(config: &Config, cancel: &CancellationToken) -> Result<()> {
    if config.provider == Provider::Warp || !config.enabled {
        stop_bridge().await;
        return Ok(());
    }
    let (port, route, _) = bridge_snapshot().await;
    if route.is_none() && port.is_none() {
        return Ok(());
    }
    if route.is_none() {
        stop_bridge().await;
        return Ok(());
    }
    ensure_listener(config.mullvad_port).await?;
    if config.timeout_secs == 0 {
        bail!("Invalid Mullvad timeout");
    }
    let tunnel_connected = cli_status(config.timeout_secs)
        .await
        .map(|status| status.connected)
        .unwrap_or(false);
    if !tunnel_connected {
        return Ok(());
    }
    let (_, current, _) = bridge_snapshot().await;
    if let Some(route) = &current {
        if route_matches(route, config) {
            return Ok(());
        }
    }
    activate_preferred(config, cancel).await?;
    Ok(())
}

pub async fn rotate_attempt(config: &Config, cancel: &CancellationToken) -> RotationOutcome {
    let started = Instant::now();
    let previous = bridge_snapshot().await.1;
    let result: Result<(Option<String>, Option<String>, String, String)> = async {
        let current = cli_status(config.timeout_secs).await?;
        ensure!(
            current.connected,
            "Mullvad VPN is disconnected; connect Mullvad VPN before rotating Snowman's exit relay"
        );
        ensure!(
            config.mullvad_server.trim().is_empty(),
            "Snowman's Mullvad exit is pinned to {}. Set Server to Any relay in selection to allow rotation.",
            config.mullvad_server.trim()
        );
        ensure_listener(config.mullvad_port).await?;
        let old_ip = if config.verify_ip {
            crate::warp::verify_ip(config).await.ok()
        } else {
            None
        };
        let relays = list_relays(config.timeout_secs).await?;
        let (_, active, recent) = bridge_snapshot().await;
        let mut exclude = recent;
        if let Some(route) = &active {
            exclude.push(route.relay.clone());
        }
        let relay = pick_relay(&relays, config, &exclude, false)?;
        activate_route(&relay).await;
        let new_ip = if config.verify_ip {
            Some(
                crate::warp::verify_changed(config, old_ip.as_deref(), cancel, Duration::from_secs(4))
                    .await?,
            )
        } else {
            None
        };
        Ok((
            old_ip,
            new_ip,
            relay.hostname.clone(),
            relay.location(),
        ))
    }
    .await;
    if result.is_err() {
        // A failed relay switch must not leave Snowman pointed at a dead or
        // unverified exit. Restore the previous route when one existed.
        match &previous {
            Some(route) => restore_route(route).await,
            None => stop_bridge().await,
        }
    }
    let (old_ip, new_ip) = match &result {
        Ok((old_ip, new_ip, _, _)) => (old_ip.clone(), new_ip.clone()),
        Err(_) => (None, None),
    };
    let (relay, message) = match &result {
        Ok((_, Some(ip), relay, location)) => (
            Some(relay.clone()),
            format!("New Mullvad egress via {relay} ({location}) {ip}"),
        ),
        Ok((_, None, relay, location)) => (
            Some(relay.clone()),
            format!("Switched Mullvad egress to {relay} ({location})"),
        ),
        Err(error) => (None, clip(&format!("{error:#}"))),
    };
    RotationOutcome {
        success: result.is_ok(),
        attempts: 1,
        old_ip,
        new_ip,
        duration_ms: started.elapsed().as_millis() as u64,
        message,
        relay,
    }
}

async fn accept_loop(listener: TcpListener, route: Arc<RwLock<Option<ActiveRoute>>>) {
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                let route = route.clone();
                tokio::spawn(async move {
                    let _ = handle_client(stream, route).await;
                });
            }
            Err(error) => {
                eprintln!("snowman: Mullvad proxy accept failed: {error}");
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    }
}

fn find_header_end(buffer: &[u8]) -> Option<usize> {
    buffer.windows(4).position(|window| window == b"\r\n\r\n")
}

async fn write_proxy_error(stream: &mut TcpStream, code: u16, reason: &str) -> Result<()> {
    let body = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(body.as_bytes()).await?;
    Ok(())
}

fn split_host_port(authority: &str, default_port: u16) -> Result<(String, u16)> {
    let authority = authority.trim();
    ensure!(!authority.is_empty(), "Missing proxy target host");
    let (host, port_text) = if let Some(rest) = authority.strip_prefix('[') {
        let end = rest.find(']').context("Invalid IPv6 proxy target")?;
        let host = &rest[..end];
        let after = &rest[end + 1..];
        (host, after.strip_prefix(':'))
    } else if let Some((host, port)) = authority.rsplit_once(':') {
        ensure!(!host.contains(':'), "IPv6 proxy targets must be bracketed");
        (host, Some(port))
    } else {
        (authority, None)
    };
    let port = match port_text {
        Some(text) if !text.is_empty() => text.parse::<u16>().context("Invalid proxy target port")?,
        _ => default_port,
    };
    ensure!(port > 0, "Invalid proxy target port");
    ensure!(
        !host.is_empty()
            && host.len() <= 255
            && host
                .bytes()
                .all(|byte| !byte.is_ascii_whitespace() && !byte.is_ascii_control()),
        "Invalid proxy target host"
    );
    Ok((host.to_owned(), port))
}

async fn connect_via_socks(route: &ActiveRoute, host: &str, port: u16) -> Result<TcpStream> {
    let mut stream = tokio::time::timeout(
        UPSTREAM_TIMEOUT,
        TcpStream::connect((route.socks_host.as_str(), route.socks_port)),
    )
    .await
    .context("Mullvad SOCKS5 connection timed out")?
    .with_context(|| format!("Could not reach Mullvad SOCKS5 proxy {}", route.socks_host))?;
    stream.set_nodelay(true).ok();
    tokio::time::timeout(UPSTREAM_TIMEOUT, async {
        stream.write_all(&[5, 1, 0]).await?;
        let mut greeting = [0u8; 2];
        stream.read_exact(&mut greeting).await?;
        ensure!(
            greeting == [5, 0],
            "Mullvad SOCKS5 proxy rejected the no-auth method"
        );
        let mut request = vec![5u8, 1, 0];
        if let Ok(ip) = host.parse::<Ipv4Addr>() {
            request.push(1);
            request.extend_from_slice(&ip.octets());
        } else if let Ok(ip) = host.parse::<Ipv6Addr>() {
            request.push(4);
            request.extend_from_slice(&ip.octets());
        } else {
            let bytes = host.as_bytes();
            ensure!(!bytes.is_empty() && bytes.len() <= 255, "Invalid SOCKS5 target host");
            request.push(3);
            request.push(bytes.len() as u8);
            request.extend_from_slice(bytes);
        }
        request.extend_from_slice(&port.to_be_bytes());
        stream.write_all(&request).await?;
        let mut head = [0u8; 4];
        stream.read_exact(&mut head).await?;
        ensure!(head[0] == 5, "Mullvad SOCKS5 proxy sent an invalid reply");
        if head[1] != 0 {
            bail!("Mullvad SOCKS5 proxy refused the connection (code {})", head[1]);
        }
        let skip = match head[3] {
            1 => 4usize,
            4 => 16,
            3 => {
                let mut len = [0u8; 1];
                stream.read_exact(&mut len).await?;
                len[0] as usize
            }
            other => bail!("Mullvad SOCKS5 proxy sent an unknown address type {other}"),
        };
        let mut tail = vec![0u8; skip + 2];
        stream.read_exact(&mut tail).await?;
        Ok::<(), anyhow::Error>(())
    })
    .await
    .context("Mullvad SOCKS5 connect timed out")??;
    Ok(stream)
}

async fn handle_client(mut client: TcpStream, route: Arc<RwLock<Option<ActiveRoute>>>) -> Result<()> {
    client.set_nodelay(true).ok();
    let mut buffer = Vec::with_capacity(4096);
    let header_end = loop {
        if let Some(position) = find_header_end(&buffer) {
            break position;
        }
        if buffer.len() >= MAX_PROXY_HEADER {
            bail!("Proxy request headers too large");
        }
        let mut chunk = [0u8; 4096];
        let count = tokio::time::timeout(Duration::from_secs(15), client.read(&mut chunk))
            .await
            .context("Proxy request header timed out")??;
        if count == 0 {
            return Ok(());
        }
        buffer.extend_from_slice(&chunk[..count]);
    };
    let head_text =
        std::str::from_utf8(&buffer[..header_end]).context("Proxy request headers are not UTF-8")?;
    let mut lines = head_text.split("\r\n");
    let request_line = lines.next().context("Missing proxy request line")?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next().context("Missing proxy method")?;
    let target = parts.next().context("Missing proxy target")?;
    let version = parts.next().unwrap_or("HTTP/1.1");
    let current_route = route.read().ok().and_then(|guard| guard.clone());
    let Some(current_route) = current_route else {
        write_proxy_error(&mut client, 503, "Service Unavailable").await?;
        return Ok(());
    };
    let leftover = &buffer[header_end + 4..];
    if method.eq_ignore_ascii_case("CONNECT") {
        let (host, port) = match split_host_port(target, 443) {
            Ok(value) => value,
            Err(error) => {
                write_proxy_error(&mut client, 400, "Bad Request").await?;
                return Err(error);
            }
        };
        let mut upstream = match connect_via_socks(&current_route, &host, port).await {
            Ok(stream) => stream,
            Err(error) => {
                write_proxy_error(&mut client, 502, "Bad Gateway").await?;
                return Err(error);
            }
        };
        client
            .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            .await?;
        if !leftover.is_empty() {
            upstream.write_all(leftover).await?;
        }
        tokio::io::copy_bidirectional(&mut client, &mut upstream).await?;
        return Ok(());
    }
    let lower = target.to_ascii_lowercase();
    if !lower.starts_with("http://") {
        write_proxy_error(&mut client, 400, "Bad Request").await?;
        return Ok(());
    }
    let rest = &target[7..];
    let (authority, path) = match rest.find('/') {
        Some(position) => (&rest[..position], &rest[position..]),
        None => (rest, "/"),
    };
    let (host, port) = match split_host_port(authority, 80) {
        Ok(value) => value,
        Err(error) => {
            write_proxy_error(&mut client, 400, "Bad Request").await?;
            return Err(error);
        }
    };
    let mut upstream = match connect_via_socks(&current_route, &host, port).await {
        Ok(stream) => stream,
        Err(error) => {
            write_proxy_error(&mut client, 502, "Bad Gateway").await?;
            return Err(error);
        }
    };
    let mut out = format!("{method} {path} {version}\r\n");
    for line in lines {
        let name = line.split(':').next().unwrap_or("").trim();
        if name.eq_ignore_ascii_case("Proxy-Connection")
            || name.eq_ignore_ascii_case("Proxy-Authorization")
        {
            continue;
        }
        out.push_str(line);
        out.push_str("\r\n");
    }
    out.push_str("\r\n");
    upstream.write_all(out.as_bytes()).await?;
    if !leftover.is_empty() {
        upstream.write_all(leftover).await?;
    }
    tokio::io::copy_bidirectional(&mut client, &mut upstream).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_list() -> String {
        [
            "Sweden (se)",
            "\tGothenburg (got) @ 57.70887°N, 11.97456°E",
            "\t\tse-got-wg-001 (185.213.154.66, 2a03:1b20:5:f011:31::a03f) - hosted by 31173",
            "\tStockholm (sto) @ 59.33258°N, 18.0649°E",
            "\t\tse-sto-wg-002 (185.65.135.67, 2a03:1b20:4:f011::a02f) - hosted by 31173",
            "\t\tse-sto-wg-003 (185.65.135.68, 2a03:1b20:4:f011::f201) - hosted by 31173",
        ]
        .join("\n")
    }

    #[test]
    fn parses_mullvad_relay_list_and_socks_names() {
        let relays = parse_relay_list(&sample_list());
        assert_eq!(relays.len(), 3);
        assert_eq!(relays[0].hostname, "se-got-wg-001");
        assert_eq!(relays[0].country_code, "se");
        assert_eq!(relays[0].city_code, "got");
        assert_eq!(relays[0].city_name, "Gothenburg");
        assert_eq!(
            relays[0].socks_host,
            "se-got-wg-socks5-001.relays.mullvad.net"
        );
        assert_eq!(relays[0].ipv4.as_deref(), Some("185.213.154.66"));
        assert_eq!(
            socks_host_for("us-lax-wg-607").unwrap(),
            "us-lax-wg-socks5-607.relays.mullvad.net"
        );
        assert!(socks_host_for("bad-relay").is_err());
    }

    #[test]
    fn picks_relay_by_country_city_and_server() {
        let relays = parse_relay_list(&sample_list());
        let config = Config {
            provider: Provider::Mullvad,
            mullvad_country: "se".into(),
            mullvad_city: "got".into(),
            mullvad_server: String::new(),
            ..Config::default()
        };
        let picked = pick_relay(&relays, &config, &[], true).unwrap();
        assert_eq!(picked.hostname, "se-got-wg-001");

        let exact = Config {
            mullvad_server: "se-sto-wg-003".into(),
            mullvad_city: "sto".into(),
            ..config.clone()
        };
        assert_eq!(
            pick_relay(&relays, &exact, &[], true).unwrap().hostname,
            "se-sto-wg-003"
        );

        let broad = Config {
            mullvad_city: String::new(),
            ..config.clone()
        };
        let rotated = pick_relay(
            &relays,
            &broad,
            &["se-got-wg-001".into()],
            false,
        )
        .unwrap();
        assert!(rotated.hostname.starts_with("se-sto-wg-"));

        let exhausted = pick_relay(
            &relays,
            &config,
            &["se-got-wg-001".into()],
            false,
        );
        assert!(exhausted.is_err());

        let exhausted_country = pick_relay(
            &relays,
            &config,
            &[
                "se-got-wg-001".into(),
                "se-sto-wg-002".into(),
                "se-sto-wg-003".into(),
            ],
            false,
        );
        assert!(exhausted_country.is_err());
    }

    #[test]
    fn catalog_groups_countries_cities_and_relays() {
        let catalog = build_catalog(parse_relay_list(&sample_list()));
        assert_eq!(catalog.len(), 1);
        assert_eq!(catalog[0].country_name, "Sweden");
        assert_eq!(catalog[0].cities.len(), 2);
        assert_eq!(catalog[0].cities[0].city_code, "got");
        assert_eq!(catalog[0].cities[1].relays.len(), 2);
    }

    #[test]
    fn splits_proxy_targets() {
        assert_eq!(
            split_host_port("api.ipify.org:443", 80).unwrap(),
            ("api.ipify.org".into(), 443)
        );
        assert_eq!(split_host_port("example.com", 443).unwrap(), ("example.com".into(), 443));
        assert_eq!(
            split_host_port("[2001:db8::1]:8443", 443).unwrap(),
            ("2001:db8::1".into(), 8443)
        );
        assert!(split_host_port("bad host:443", 443).is_err());
    }

    #[tokio::test]
    #[ignore = "requires a running Mullvad VPN daemon and network access"]
    async fn live_mullvad_bridge_connects_probes_and_rotates_without_touching_system_relay() {
        let status_before = cli_status(45).await.unwrap();
        let config = Config {
            provider: Provider::Mullvad,
            mullvad_country: "se".into(),
            mullvad_port: 40010,
            verify_ip: true,
            timeout_secs: 45,
            ..Config::default()
        }
        .sanitized()
        .unwrap();
        let cancel = CancellationToken::new();
        let connected = connect(&config, &cancel).await.unwrap();
        assert!(connected.connected, "{connected:?}");
        let first_relay = connected.relay.clone().expect("route relay");
        let first = probe(&config).await;
        assert!(first.ip.is_some(), "first probe failed: {first:?}");
        let outcome = rotate_attempt(&config, &cancel).await;
        assert!(outcome.success, "rotation failed: {}", outcome.message);
        assert!(outcome.old_ip.is_some() && outcome.new_ip.is_some());
        assert_ne!(outcome.old_ip, outcome.new_ip);
        assert_ne!(outcome.relay.as_deref(), Some(first_relay.as_str()));
        let status_after = cli_status(45).await.unwrap();
        assert!(status_after.connected);
        assert_eq!(status_before.relay, status_after.relay);
        let second = probe(&config).await;
        assert!(second.ip.is_some(), "second probe failed: {second:?}");
        assert_ne!(first.ip, second.ip);
        disconnect(&config).await.unwrap();
        stop_bridge().await;
    }
}

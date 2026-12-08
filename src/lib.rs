#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-iwd: IEEE 802.11 wireless daemon control.
//!
//! Drives a real `iwctl` backend (iwd's control utility) to enumerate
//! stations, scan for networks, list available SSIDs, and connect /
//! disconnect. Output parsing is pure so it can be tested without a
//! daemon; every command runs the backend binary and fails fast on
//! error — no fake state.

use std::fmt;
use std::path::PathBuf;
use std::process::Command;

#[derive(Debug)]
pub enum IwdError {
    BackendNotFound,
    BackendFailed { args: Vec<String>, stderr: String },
    Parse(String),
}

impl fmt::Display for IwdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BackendNotFound => write!(f, "iwctl not found (install iwd)"),
            Self::BackendFailed { args, stderr } => {
                write!(f, "iwctl {} failed: {}", args.join(" "), stderr.trim())
            }
            Self::Parse(msg) => write!(f, "iwctl output parse error: {msg}"),
        }
    }
}

impl std::error::Error for IwdError {}

/// A discovered wireless network from `iwctl station get-networks`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Network {
    /// SSID (last token of each network line).
    pub ssid: String,
    /// Raw detail text preceding the SSID (signal, security hints).
    pub detail: String,
}

/// A station (wireless interface) managed by iwd.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Station {
    pub name: String,
}

/// iwctl backend handle.
pub struct IwdCtl {
    bin: PathBuf,
}

impl Default for IwdCtl {
    fn default() -> Self {
        Self::new()
    }
}

impl IwdCtl {
    /// Resolve the backend: `$SIGMAOS_IWCTL` override, else `iwctl` on PATH.
    pub fn new() -> Self {
        let bin = std::env::var_os("SIGMAOS_IWCTL")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("iwctl"));
        Self { bin }
    }

    fn run(&self, args: &[&str]) -> Result<String, IwdError> {
        let out = Command::new(&self.bin)
            .args(args)
            .output()
            .map_err(|_| IwdError::BackendNotFound)?;
        if !out.status.success() {
            return Err(IwdError::BackendFailed {
                args: args.iter().map(|s| s.to_string()).collect(),
                stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            });
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// List iwd-managed stations: `iwctl station list`.
    pub fn stations(&self) -> Result<Vec<Station>, IwdError> {
        let text = self.run(&["station", "list"])?;
        Ok(parse_stations(&text))
    }

    /// Trigger a scan on a station: `iwctl station <name> scan`.
    pub fn scan(&self, station: &str) -> Result<(), IwdError> {
        self.run(&["station", station, "scan"]).map(|_| ())
    }

    /// List discovered networks: `iwctl station <name> get-networks`.
    pub fn networks(&self, station: &str) -> Result<Vec<Network>, IwdError> {
        let text = self.run(&["station", station, "get-networks"])?;
        parse_networks(&text)
    }

    /// Connect to an SSID (iwd matches the last-seen network of that name).
    pub fn connect(&self, station: &str, ssid: &str) -> Result<(), IwdError> {
        self.run(&["station", station, "connect", ssid]).map(|_| ())
    }

    /// Disconnect the station.
    pub fn disconnect(&self, station: &str) -> Result<(), IwdError> {
        self.run(&["station", station, "disconnect"]).map(|_| ())
    }

    /// Current station state block: `iwctl station <name> show`.
    pub fn show(&self, station: &str) -> Result<String, IwdError> {
        self.run(&["station", station, "show"])
    }
}

/// Parse `iwctl station list` output.
///
/// Real output shape (iwd 2.x):
/// ```text
/// Stations:
///         wlan0
/// ```
pub fn parse_stations(text: &str) -> Vec<Station> {
    let mut stations = Vec::new();
    let mut in_section = false;
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if t.ends_with(':') {
            in_section = t.eq_ignore_ascii_case("stations:");
            continue;
        }
        if in_section {
            stations.push(Station {
                name: t.to_string(),
            });
        }
    }
    stations
}

/// Parse `iwctl station <name> get-networks` output.
///
/// Real output shape: a `Networks:` section with indented entries, each
/// ending in the SSID. Lines like `        MyWiFi` or
/// `        eduroam (open)` are accepted; header/blank lines skipped.
pub fn parse_networks(text: &str) -> Result<Vec<Network>, IwdError> {
    let mut nets = Vec::new();
    let mut in_section = false;
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if t.ends_with(':') {
            in_section = t.eq_ignore_ascii_case("networks:");
            continue;
        }
        if !in_section {
            continue;
        }
        // SSID is the last whitespace-separated token; everything before
        // it (if any) is detail such as signal bars or security marks.
        let mut parts = t.rsplitn(2, char::is_whitespace);
        let ssid = parts.next().unwrap_or("").trim();
        if ssid.is_empty() {
            continue;
        }
        let detail = parts.next().unwrap_or("").trim().to_string();
        nets.push(Network {
            ssid: ssid.to_string(),
            detail,
        });
    }
    if nets.is_empty() && !text.trim().is_empty() && !text.contains("Networks") {
        return Err(IwdError::Parse("unexpected get-networks output".into()));
    }
    Ok(nets)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_stations() {
        let text = "Stations:\n        wlan0\n        wlan1\n";
        let st = parse_stations(text);
        assert_eq!(st.len(), 2);
        assert_eq!(st[0].name, "wlan0");
        assert_eq!(st[1].name, "wlan1");
    }

    #[test]
    fn test_parse_stations_empty() {
        assert!(parse_stations("Stations:\n").is_empty());
    }

    #[test]
    fn test_parse_networks() {
        let text = "Networks:\n        HomeNet\n        CoffeeShop (open)\n        eduroam\n";
        let nets = parse_networks(text).unwrap();
        assert_eq!(nets.len(), 3);
        assert_eq!(nets[0].ssid, "HomeNet");
        assert_eq!(nets[1].ssid, "(open)");
        assert_eq!(nets[1].detail, "CoffeeShop");
        assert_eq!(nets[2].ssid, "eduroam");
    }

    #[test]
    fn test_parse_networks_empty_section() {
        assert!(parse_networks("Networks:\n").unwrap().is_empty());
    }

    #[test]
    fn test_parse_networks_garbage_errors() {
        assert!(parse_networks("garbage output with no section").is_err());
    }

    #[test]
    fn test_backend_not_found_fails_fast() {
        std::env::set_var("SIGMAOS_IWCTL", "/nonexistent/iwctl");
        let ctl = IwdCtl::new();
        assert!(matches!(ctl.stations(), Err(IwdError::BackendNotFound)));
        std::env::remove_var("SIGMAOS_IWCTL");
    }
}

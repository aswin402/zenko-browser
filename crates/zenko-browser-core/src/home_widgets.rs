//! Owner-only atomic local storage for visual animated `zenko://home` widget preferences
//! (Weather/AQI/Solar city & coordinates, Stocks tickers, Crypto coins, FX currencies, Clock timezone)
//! and cached live feed snapshots (`browser_home_feeds_cache.json`).

use crate::constants::{
    ZBROWSER_HOME_CRYPTO_MAX, ZBROWSER_HOME_CRYPTO_PRESETS, ZBROWSER_HOME_FEEDS_CACHE_FILENAME,
    ZBROWSER_HOME_FX_CURRENCIES, ZBROWSER_HOME_STOCKS_MAX, ZBROWSER_HOME_WIDGET_DATA_FILENAME,
};
use crate::error::{BrowserError, Result};
use crate::vault::write_owner_only_atomic;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::path::Path;

/// Persisted user preferences for visual animated `zenko://home` widgets (`browser_home_widgets.json`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HomeWidgetsData {
    /// City display name for Live Weather, Air Quality & UV, and Solar & Lunar Orbit.
    #[serde(default = "default_weather_city")]
    pub weather_city: String,
    /// Latitude (`-90.0..=90.0`) for Open-Meteo Weather & Air Quality feeds.
    #[serde(default = "default_weather_lat")]
    pub weather_lat: f64,
    /// Longitude (`-180.0..=180.0`) for Open-Meteo Weather & Air Quality feeds.
    #[serde(default = "default_weather_lon")]
    pub weather_lon: f64,
    /// Temperature display unit (`c` | `f`).
    #[serde(default = "default_temp_unit")]
    pub temp_unit: String,
    /// Watchlist stock/index ticker symbols (e.g. `AAPL`, `NVDA`, `MSFT`, `TSLA`, `^GSPC`).
    #[serde(default = "default_stock_symbols")]
    pub stock_symbols: Vec<String>,
    /// CoinGecko coin IDs (`bitcoin`, `ethereum`, `solana`, ...).
    #[serde(default = "default_crypto_ids")]
    pub crypto_ids: Vec<String>,
    /// Base currency code for FX Currency Pulse (`USD`, `EUR`, `GBP`, `INR`, `JPY`, ...).
    #[serde(default = "default_fx_base")]
    pub fx_base: String,
    /// Target currency codes for FX Currency Pulse.
    #[serde(default = "default_fx_targets")]
    pub fx_targets: Vec<String>,
    /// Chronograph Dial timezone (`local` or IANA timezone like `Asia/Tokyo`).
    #[serde(default = "default_clock_tz")]
    pub clock_tz: String,
    /// Chronograph Dial display label (`Local`, `Tokyo`, `London`, ...).
    #[serde(default = "default_clock_label")]
    pub clock_label: String,
}

fn default_weather_city() -> String {
    "San Francisco".to_string()
}
fn default_weather_lat() -> f64 {
    37.7749
}
fn default_weather_lon() -> f64 {
    -122.4194
}
fn default_temp_unit() -> String {
    "c".to_string()
}
fn default_stock_symbols() -> Vec<String> {
    vec![
        "AAPL".to_string(),
        "NVDA".to_string(),
        "MSFT".to_string(),
        "TSLA".to_string(),
    ]
}
fn default_crypto_ids() -> Vec<String> {
    vec![
        "bitcoin".to_string(),
        "ethereum".to_string(),
        "solana".to_string(),
    ]
}
fn default_fx_base() -> String {
    "USD".to_string()
}
fn default_fx_targets() -> Vec<String> {
    vec![
        "EUR".to_string(),
        "GBP".to_string(),
        "INR".to_string(),
        "JPY".to_string(),
    ]
}
fn default_clock_tz() -> String {
    "local".to_string()
}
fn default_clock_label() -> String {
    "Local".to_string()
}

impl Default for HomeWidgetsData {
    fn default() -> Self {
        Self {
            weather_city: default_weather_city(),
            weather_lat: default_weather_lat(),
            weather_lon: default_weather_lon(),
            temp_unit: default_temp_unit(),
            stock_symbols: default_stock_symbols(),
            crypto_ids: default_crypto_ids(),
            fx_base: default_fx_base(),
            fx_targets: default_fx_targets(),
            clock_tz: default_clock_tz(),
            clock_label: default_clock_label(),
        }
    }
}

fn is_safe_ticker(raw: &str) -> bool {
    let s = raw.trim();
    !s.is_empty()
        && s.len() <= 14
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'^'))
}

fn is_safe_iana_or_local(raw: &str) -> bool {
    let s = raw.trim();
    if s.eq_ignore_ascii_case("local") {
        return true;
    }
    !s.is_empty()
        && s.len() <= 48
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_' | b'-' | b'+'))
}

impl HomeWidgetsData {
    /// Returns a bounded, sanitized copy suitable for owner-only atomic persistence.
    #[must_use]
    pub fn sanitized(&self) -> Self {
        let city_clean: String = self
            .weather_city
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(48)
            .collect();
        let weather_city = match city_clean.is_empty() {
            true => default_weather_city(),
            false => city_clean,
        };
        let weather_lat = match self.weather_lat.is_finite() {
            true => self.weather_lat.clamp(-90.0, 90.0),
            false => default_weather_lat(),
        };
        let weather_lon = match self.weather_lon.is_finite() {
            true => self.weather_lon.clamp(-180.0, 180.0),
            false => default_weather_lon(),
        };
        let temp_unit = match self.temp_unit.trim().eq_ignore_ascii_case("f") {
            true => "f".to_string(),
            false => "c".to_string(),
        };

        let mut seen_sym = HashSet::new();
        let mut stock_symbols = Vec::with_capacity(self.stock_symbols.len().min(ZBROWSER_HOME_STOCKS_MAX));
        for raw in &self.stock_symbols {
            if stock_symbols.len() >= ZBROWSER_HOME_STOCKS_MAX {
                break;
            }
            let up = raw.trim().to_ascii_uppercase();
            if is_safe_ticker(&up) && seen_sym.insert(up.clone()) {
                stock_symbols.push(up);
            }
        }
        if stock_symbols.is_empty() {
            stock_symbols = default_stock_symbols();
        }

        let mut seen_crypto = HashSet::new();
        let mut crypto_ids = Vec::with_capacity(self.crypto_ids.len().min(ZBROWSER_HOME_CRYPTO_MAX));
        for raw in &self.crypto_ids {
            if crypto_ids.len() >= ZBROWSER_HOME_CRYPTO_MAX {
                break;
            }
            let lc = raw.trim().to_ascii_lowercase();
            if let Some(p) = ZBROWSER_HOME_CRYPTO_PRESETS.iter().find(|c| c.id == lc)
                && seen_crypto.insert(p.id)
            {
                crypto_ids.push(p.id.to_string());
            }
        }
        if crypto_ids.is_empty() {
            crypto_ids = default_crypto_ids();
        }

        let base_up = self.fx_base.trim().to_ascii_uppercase();
        let fx_base = ZBROWSER_HOME_FX_CURRENCIES
            .iter()
            .copied()
            .find(|&c| c == base_up)
            .map_or_else(default_fx_base, str::to_string);

        let mut seen_fx = HashSet::new();
        let mut fx_targets = Vec::with_capacity(4);
        for raw in &self.fx_targets {
            if fx_targets.len() >= 5 {
                break;
            }
            let up = raw.trim().to_ascii_uppercase();
            if up != fx_base
                && ZBROWSER_HOME_FX_CURRENCIES.contains(&up.as_str())
                && seen_fx.insert(up.clone())
            {
                fx_targets.push(up);
            }
        }
        if fx_targets.is_empty() {
            fx_targets = ZBROWSER_HOME_FX_CURRENCIES
                .iter()
                .copied()
                .filter(|&c| c != fx_base)
                .take(4)
                .map(str::to_string)
                .collect();
        }

        let clock_tz = match is_safe_iana_or_local(&self.clock_tz) {
            true => {
                let s = self.clock_tz.trim();
                match s.eq_ignore_ascii_case("local") {
                    true => "local".to_string(),
                    false => s.to_string(),
                }
            }
            false => default_clock_tz(),
        };
        let label_clean: String = self
            .clock_label
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(32)
            .collect();
        let clock_label = match label_clean.is_empty() {
            true => match clock_tz.as_str() {
                "local" => "Local".to_string(),
                other => other.rsplit('/').next().unwrap_or(other).replace('_', " "),
            },
            false => label_clean,
        };

        Self {
            weather_city,
            weather_lat,
            weather_lon,
            temp_unit,
            stock_symbols,
            crypto_ids,
            fx_base,
            fx_targets,
            clock_tz,
            clock_label,
        }
    }
}

/// Loads local `zenko://home` widget preferences or returns sensible defaults when absent.
#[must_use]
pub fn load_home_widgets_data(data_dir: &Path) -> HomeWidgetsData {
    let path = data_dir.join(ZBROWSER_HOME_WIDGET_DATA_FILENAME);
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<HomeWidgetsData>(&raw).ok())
        .map(|d| d.sanitized())
        .unwrap_or_default()
}

/// Atomically persists sanitized `zenko://home` widget preferences with `0600` permissions.
///
/// # Errors
/// Returns an error if serialization fails or the owner-only atomic file write fails.
pub fn save_home_widgets_data(data_dir: &Path, data: &HomeWidgetsData) -> Result<HomeWidgetsData> {
    std::fs::create_dir_all(data_dir)?;
    let clean = data.sanitized();
    let bytes = serde_json::to_vec_pretty(&clean)
        .map_err(|e| BrowserError::Config(format!("failed to serialize home widgets data: {e}")))?;
    write_owner_only_atomic(&data_dir.join(ZBROWSER_HOME_WIDGET_DATA_FILENAME), &bytes)?;
    Ok(clean)
}

/// Loads cached live feed responses (`weather`, `air_quality`, `stocks`, `crypto`, `currency`)
/// for instant 0ms initial rendering on `zenko://home`.
#[must_use]
pub fn load_home_feeds_cache(data_dir: &Path) -> Value {
    let path = data_dir.join(ZBROWSER_HOME_FEEDS_CACHE_FILENAME);
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}))
}

/// Atomically saves the live feed cache snapshot with `0600` permissions.
///
/// # Errors
/// Returns an error if writing the cache file fails.
pub fn save_home_feeds_cache(data_dir: &Path, cache: &Value) -> Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let bytes = serde_json::to_vec(cache)
        .map_err(|e| BrowserError::Config(format!("failed to serialize home feeds cache: {e}")))?;
    write_owner_only_atomic(&data_dir.join(ZBROWSER_HOME_FEEDS_CACHE_FILENAME), &bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_widgets_data_sanitizes_and_roundtrips() {
        let dir = std::env::temp_dir().join(format!("zenko_widgets_{}", crate::new_id()));
        let defaults = load_home_widgets_data(&dir);
        assert_eq!(defaults.weather_city, "San Francisco");
        assert_eq!(defaults.stock_symbols.len(), 4);
        assert_eq!(defaults.crypto_ids.len(), 3);

        let dirty = HomeWidgetsData {
            weather_city: "  Tokyo\u{0007} ".into(),
            weather_lat: 35.6762,
            weather_lon: 139.6503,
            temp_unit: "F".into(),
            stock_symbols: vec![
                "aapl".into(),
                "AAPL".into(),
                "bad;rm".into(),
                "RELIANCE.NS".into(),
            ],
            crypto_ids: vec!["bitcoin".into(), "boguscoin".into(), "solana".into()],
            fx_base: "eur".into(),
            fx_targets: vec!["EUR".into(), "USD".into(), "INR".into(), "FAKE".into()],
            clock_tz: "Asia/Tokyo".into(),
            clock_label: "".into(),
        };

        let saved = save_home_widgets_data(&dir, &dirty).expect("save widgets data");
        assert_eq!(saved.weather_city, "Tokyo");
        assert_eq!(saved.temp_unit, "f");
        assert_eq!(saved.stock_symbols, vec!["AAPL", "RELIANCE.NS"]);
        assert_eq!(saved.crypto_ids, vec!["bitcoin", "solana"]);
        assert_eq!(saved.fx_base, "EUR");
        assert_eq!(saved.fx_targets, vec!["USD", "INR"]);
        assert_eq!(saved.clock_tz, "Asia/Tokyo");
        assert_eq!(saved.clock_label, "Tokyo");

        let reloaded = load_home_widgets_data(&dir);
        assert_eq!(reloaded, saved);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

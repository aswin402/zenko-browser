//! Zero-API-key, privacy-first native HTTPS feed fetcher & local TTL cache for
//! visual animated `zenko://home` widgets (Open-Meteo Weather & Air Quality, Yahoo Finance
//! Stocks, CoinGecko Crypto, Frankfurter FX Currency) plus shell background image caching.
//!
//! Only fetches feeds for widgets the user has explicitly enabled, with strict HTTPS domain
//! allowlisting, bounded timeouts, bounded response sizes, and owner-only `0600` disk caching.

use base64::Engine;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use zenko_browser_core::{
    BookmarkHealthReport, BookmarkLinkCheckResult, BookmarkLinkStatus, HomeWidgetsData,
    ZBROWSER_ASSET_FONT_MAX_BYTES, ZBROWSER_ASSET_IMAGE_MAX_BYTES, ZBROWSER_ASSET_URI_PREFIX,
    ZBROWSER_HOME_WALLPAPER_MAX_LEN, ZBROWSER_SHELL_BG_IMAGE_CACHE_BASENAME,
    apply_bookmark_health_results, current_utc_rfc3339, expand_local_asset_path,
    find_duplicate_bookmarks, import_font_asset_bytes, import_image_asset_bytes,
    import_image_asset_from_data_url, import_image_asset_from_local_path, load_bookmarks_store,
    load_home_feeds_cache, resolve_asset_file_path, save_home_feeds_cache, write_owner_only_atomic,
};

const FEED_MAX_BYTES: &str = "393216";
const FEED_TIMEOUT_SECS: &str = "8";
const WEATHER_TTL_SECS: u64 = 900;
const AQI_TTL_SECS: u64 = 1200;
const STOCKS_TTL_SECS: u64 = 120;
const CRYPTO_TTL_SECS: u64 = 120;
const CURRENCY_TTL_SECS: u64 = 1800;

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn percent_encode_component(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 12);
    for b in raw.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

fn curl_fetch_https_json(url: &str) -> Option<Value> {
    if !url.starts_with("https://") {
        return None;
    }
    let out = Command::new("curl")
        .args([
            "-fsSL",
            "--proto",
            "=https",
            "--max-time",
            FEED_TIMEOUT_SECS,
            "--max-filesize",
            FEED_MAX_BYTES,
            "-H",
            "Accept: application/json",
            "-A",
            "ZenkoBrowser/1.0 (+https://github.com/aswin402/zenko-browser)",
            url,
        ])
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    serde_json::from_slice::<Value>(&out.stdout).ok()
}

fn downsample_series(vals: &[f64], max_points: usize) -> Vec<f64> {
    let finite: Vec<f64> = vals.iter().copied().filter(|v| v.is_finite()).collect();
    if finite.len() <= max_points || max_points < 2 {
        return finite;
    }
    let mut out = Vec::with_capacity(max_points);
    let last = finite.len() - 1;
    for i in 0..max_points {
        let idx = (i * last) / (max_points - 1);
        out.push((finite[idx] * 10000.0).round() / 10000.0);
    }
    out
}

/// Converts Unix days since 1970-01-01 into `(year, month, day)` using Howard Hinnant's
/// deterministic civil-from-days algorithm (zero external date crates).
fn civil_date_from_unix_secs(secs: u64) -> String {
    let z = (secs / 86_400) as i64 + 719_468;
    let era = match z >= 0 {
        true => z / 146_097,
        false => (z - 146_096) / 146_097,
    };
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = match mp < 10 {
        true => mp + 3,
        false => mp - 9,
    };
    let year = y + i64::from(m <= 2);
    format!("{year:04}-{m:02}-{d:02}")
}

fn fetch_weather_feed(lat: f64, lon: f64) -> Option<Value> {
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat:.4}&longitude={lon:.4}&current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m,is_day&hourly=temperature_2m&daily=weather_code,temperature_2m_max,temperature_2m_min,sunrise,sunset,uv_index_max&timezone=auto&forecast_days=5"
    );
    let raw = curl_fetch_https_json(&url)?;
    let cur = raw.get("current")?;
    let temp_c = cur.get("temperature_2m").and_then(Value::as_f64)?;
    let feels_c = cur
        .get("apparent_temperature")
        .and_then(Value::as_f64)
        .unwrap_or(temp_c);
    let humidity = cur
        .get("relative_humidity_2m")
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
        .round() as i64;
    let wind_kmh = cur
        .get("wind_speed_10m")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let code = cur.get("weather_code").and_then(Value::as_i64).unwrap_or(0);
    let is_day = cur.get("is_day").and_then(Value::as_i64).unwrap_or(1) != 0;

    let hourly_raw: Vec<f64> = raw
        .pointer("/hourly/temperature_2m")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .take(24)
                .filter_map(Value::as_f64)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let hourly = downsample_series(&hourly_raw, 12);

    let times = raw
        .pointer("/daily/time")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let codes = raw
        .pointer("/daily/weather_code")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mins = raw
        .pointer("/daily/temperature_2m_min")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let maxs = raw
        .pointer("/daily/temperature_2m_max")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let sunrises = raw
        .pointer("/daily/sunrise")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let sunsets = raw
        .pointer("/daily/sunset")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let uvs = raw
        .pointer("/daily/uv_index_max")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let mut daily = Vec::with_capacity(5);
    for i in 0..times.len().min(5) {
        daily.push(json!({
            "date": times.get(i).and_then(Value::as_str).unwrap_or(""),
            "code": codes.get(i).and_then(Value::as_i64).unwrap_or(0),
            "min_c": mins.get(i).and_then(Value::as_f64).unwrap_or(temp_c),
            "max_c": maxs.get(i).and_then(Value::as_f64).unwrap_or(temp_c),
        }));
    }

    let sunrise = sunrises
        .first()
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let sunset = sunsets
        .first()
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let uv_max = uvs.first().and_then(Value::as_f64).unwrap_or(0.0);
    let tz = raw
        .get("timezone")
        .and_then(Value::as_str)
        .unwrap_or("UTC")
        .to_string();

    Some(json!({
        "temp_c": (temp_c * 10.0).round() / 10.0,
        "feels_c": (feels_c * 10.0).round() / 10.0,
        "humidity": humidity,
        "wind_kmh": (wind_kmh * 10.0).round() / 10.0,
        "code": code,
        "is_day": is_day,
        "sunrise": sunrise,
        "sunset": sunset,
        "uv_max": (uv_max * 10.0).round() / 10.0,
        "timezone": tz,
        "hourly": hourly,
        "daily": daily,
    }))
}

fn fetch_air_quality_feed(lat: f64, lon: f64) -> Option<Value> {
    let url = format!(
        "https://air-quality-api.open-meteo.com/v1/air-quality?latitude={lat:.4}&longitude={lon:.4}&current=us_aqi,pm2_5,pm10,ozone,uv_index&timezone=auto"
    );
    let raw = curl_fetch_https_json(&url)?;
    let cur = raw.get("current")?;
    Some(json!({
        "us_aqi": cur.get("us_aqi").and_then(Value::as_f64).unwrap_or(0.0).round() as i64,
        "pm2_5": cur.get("pm2_5").and_then(Value::as_f64).unwrap_or(0.0),
        "pm10": cur.get("pm10").and_then(Value::as_f64).unwrap_or(0.0),
        "ozone": cur.get("ozone").and_then(Value::as_f64).unwrap_or(0.0),
        "uv_index": cur.get("uv_index").and_then(Value::as_f64).unwrap_or(0.0),
    }))
}

/// Resolves city names via Open-Meteo's free zero-key Geocoding API.
pub fn geocode_weather_city(query: &str) -> Vec<Value> {
    let trimmed = query.trim();
    if trimmed.len() < 2 || trimmed.len() > 64 {
        return Vec::new();
    }
    let url = format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=5&language=en&format=json",
        percent_encode_component(trimmed)
    );
    let Some(raw) = curl_fetch_https_json(&url) else {
        return Vec::new();
    };
    raw.get("results")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let name = item.get("name")?.as_str()?;
                    let lat = item.get("latitude")?.as_f64()?;
                    let lon = item.get("longitude")?.as_f64()?;
                    let country = item.get("country").and_then(Value::as_str).unwrap_or("");
                    let admin1 = item.get("admin1").and_then(Value::as_str).unwrap_or("");
                    Some(json!({
                        "name": name,
                        "admin1": admin1,
                        "country": country,
                        "lat": lat,
                        "lon": lon,
                    }))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn fetch_single_stock(symbol: &str) -> Option<Value> {
    let enc = percent_encode_component(symbol);
    let url = format!(
        "https://query1.finance.yahoo.com/v8/finance/chart/{enc}?range=1d&interval=15m"
    );
    let raw = curl_fetch_https_json(&url)?;
    let res = raw.pointer("/chart/result/0")?;
    let meta = res.get("meta")?;
    let price = meta.get("regularMarketPrice").and_then(Value::as_f64)?;
    let prev = meta
        .get("chartPreviousClose")
        .or_else(|| meta.get("previousClose"))
        .and_then(Value::as_f64)
        .unwrap_or(price);
    let change_pct = match prev > 0.0 {
        true => ((price - prev) / prev) * 100.0,
        false => 0.0,
    };
    let closes: Vec<f64> = res
        .pointer("/indicators/quote/0/close")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default();
    let mut spark = downsample_series(&closes, 22);
    if spark.len() < 2 {
        spark = vec![prev, price];
    }
    Some(json!({
        "symbol": symbol,
        "name": meta.get("shortName").or_else(|| meta.get("longName")).and_then(Value::as_str).unwrap_or(symbol),
        "price": (price * 100.0).round() / 100.0,
        "change_pct": (change_pct * 100.0).round() / 100.0,
        "currency": meta.get("currency").and_then(Value::as_str).unwrap_or("USD"),
        "spark": spark,
    }))
}

fn fetch_stocks_feed(symbols: &[String]) -> Option<Value> {
    let mut items = Vec::with_capacity(symbols.len());
    for sym in symbols {
        if let Some(q) = fetch_single_stock(sym) {
            items.push(q);
        }
    }
    if items.is_empty() {
        return None;
    }
    Some(json!({ "items": items }))
}

fn fetch_crypto_feed(ids: &[String]) -> Option<Value> {
    let joined = ids
        .iter()
        .map(|s| percent_encode_component(s))
        .collect::<Vec<_>>()
        .join(",");
    let url = format!(
        "https://api.coingecko.com/api/v3/coins/markets?vs_currency=usd&ids={joined}&order=market_cap_desc&sparkline=true&price_change_percentage=24h"
    );
    let raw = curl_fetch_https_json(&url)?;
    let arr = raw.as_array()?;
    let mut items = Vec::with_capacity(arr.len());
    for c in arr {
        let Some(id) = c.get("id").and_then(Value::as_str) else {
            continue;
        };
        let Some(price) = c.get("current_price").and_then(Value::as_f64) else {
            continue;
        };
        let change_24h = c
            .get("price_change_percentage_24h")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let spark_raw: Vec<f64> = c
            .pointer("/sparkline_in_7d/price")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_f64).collect())
            .unwrap_or_default();
        let spark = downsample_series(&spark_raw, 24);
        items.push(json!({
            "id": id,
            "symbol": c.get("symbol").and_then(Value::as_str).unwrap_or(id).to_ascii_uppercase(),
            "name": c.get("name").and_then(Value::as_str).unwrap_or(id),
            "price": price,
            "change_24h": (change_24h * 100.0).round() / 100.0,
            "spark": spark,
        }));
    }
    if items.is_empty() {
        return None;
    }
    Some(json!({ "items": items }))
}

fn fetch_currency_feed(base: &str, targets: &[String]) -> Option<Value> {
    let now = now_unix_secs();
    let start_date = civil_date_from_unix_secs(now.saturating_sub(10 * 86_400));
    let to_csv = targets.join(",");
    let url = format!(
        "https://api.frankfurter.app/{start_date}..?from={}&to={}",
        percent_encode_component(base),
        percent_encode_component(&to_csv),
    );
    let raw = curl_fetch_https_json(&url)?;
    let rates_obj = raw.get("rates").and_then(Value::as_object)?;
    let mut dates: Vec<&String> = rates_obj.keys().collect();
    dates.sort();
    let latest_date = dates.last().map(|s| s.as_str()).unwrap_or("");
    let mut out_rates = Vec::with_capacity(targets.len());
    for code in targets {
        let mut series = Vec::with_capacity(dates.len());
        for d in &dates {
            if let Some(v) = rates_obj
                .get(*d)
                .and_then(|day| day.get(code))
                .and_then(Value::as_f64)
            {
                series.push(v);
            }
        }
        let Some(&latest) = series.last() else {
            continue;
        };
        let first = series.first().copied().unwrap_or(latest);
        let pct = match first > 0.0 {
            true => ((latest - first) / first) * 100.0,
            false => 0.0,
        };
        out_rates.push(json!({
            "code": code,
            "rate": latest,
            "change_pct": (pct * 100.0).round() / 100.0,
            "spark": downsample_series(&series, 10),
        }));
    }
    if out_rates.is_empty() {
        return None;
    }
    Some(json!({
        "base": base,
        "updated": latest_date,
        "rates": out_rates,
    }))
}

fn is_cache_fresh(cache: &Value, key: &str, expected_sig: &str, ttl_secs: u64, force: bool) -> bool {
    if force {
        return false;
    }
    let Some(entry) = cache.get(key) else {
        return false;
    };
    let sig_ok = entry
        .get("sig")
        .and_then(Value::as_str)
        .is_some_and(|s| s == expected_sig);
    let fetched_at = entry.get("ts").and_then(Value::as_u64).unwrap_or(0);
    sig_ok && now_unix_secs().saturating_sub(fetched_at) < ttl_secs
}

/// Fetches only the live feeds required by `enabled_widgets`, honoring local TTL caching and
/// persisting any freshly retrieved entries atomically into `browser_home_feeds_cache.json`.
pub fn fetch_enabled_home_feeds(
    data_dir: &Path,
    enabled_widgets: &[String],
    prefs: &HomeWidgetsData,
    force: bool,
) -> Value {
    let clean = prefs.sanitized();
    let mut cache = load_home_feeds_cache(data_dir);
    let now = now_unix_secs();
    let mut dirty = false;

    let want_weather = enabled_widgets
        .iter()
        .any(|w| matches!(w.as_str(), "weather" | "solar_orbit"));
    let want_aqi = enabled_widgets.iter().any(|w| w == "air_quality");
    let want_stocks = enabled_widgets.iter().any(|w| w == "stocks");
    let want_crypto = enabled_widgets.iter().any(|w| w == "crypto");
    let want_fx = enabled_widgets.iter().any(|w| w == "currency");

    let geo_sig = format!("{:.3},{:.3}", clean.weather_lat, clean.weather_lon);
    if want_weather && !is_cache_fresh(&cache, "weather", &geo_sig, WEATHER_TTL_SECS, force)
        && let Some(data) = fetch_weather_feed(clean.weather_lat, clean.weather_lon)
        && let Some(obj) = cache.as_object_mut()
    {
        obj.insert("weather".into(), json!({ "ts": now, "sig": geo_sig, "data": data }));
        dirty = true;
    }

    if want_aqi && !is_cache_fresh(&cache, "air_quality", &geo_sig, AQI_TTL_SECS, force)
        && let Some(data) = fetch_air_quality_feed(clean.weather_lat, clean.weather_lon)
        && let Some(obj) = cache.as_object_mut()
    {
        obj.insert("air_quality".into(), json!({ "ts": now, "sig": geo_sig, "data": data }));
        dirty = true;
    }

    let stock_sig = clean.stock_symbols.join(",");
    if want_stocks && !is_cache_fresh(&cache, "stocks", &stock_sig, STOCKS_TTL_SECS, force)
        && let Some(data) = fetch_stocks_feed(&clean.stock_symbols)
        && let Some(obj) = cache.as_object_mut()
    {
        obj.insert("stocks".into(), json!({ "ts": now, "sig": stock_sig, "data": data }));
        dirty = true;
    }

    let crypto_sig = clean.crypto_ids.join(",");
    if want_crypto && !is_cache_fresh(&cache, "crypto", &crypto_sig, CRYPTO_TTL_SECS, force)
        && let Some(data) = fetch_crypto_feed(&clean.crypto_ids)
        && let Some(obj) = cache.as_object_mut()
    {
        obj.insert("crypto".into(), json!({ "ts": now, "sig": crypto_sig, "data": data }));
        dirty = true;
    }

    let fx_sig = format!("{}:{}", clean.fx_base, clean.fx_targets.join(","));
    if want_fx && !is_cache_fresh(&cache, "currency", &fx_sig, CURRENCY_TTL_SECS, force)
        && let Some(data) = fetch_currency_feed(&clean.fx_base, &clean.fx_targets)
        && let Some(obj) = cache.as_object_mut()
    {
        obj.insert("currency".into(), json!({ "ts": now, "sig": fx_sig, "data": data }));
        dirty = true;
    }

    if dirty {
        let _ = save_home_feeds_cache(data_dir, &cache);
    }
    cache
}

fn fnv1a64_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn is_safe_remote_image_url(url: &str) -> bool {
    let trimmed = url.trim();
    let Some(rest) = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
    else {
        return false;
    };
    let host = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .split('@')
        .next_back()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if host.is_empty()
        || host == "localhost"
        || host.ends_with(".local")
        || host.starts_with("127.")
        || host.starts_with("10.")
        || host.starts_with("192.168.")
        || host.starts_with("169.254.")
        || host.starts_with('[')
    {
        return false;
    }
    true
}

/// Downloads a validated remote image (`https://` / `http://`) safely into `<data_dir>/assets/images/`
/// with magic-byte format detection, returning `(zenko://asset/images/..., local_path)`.
pub fn import_remote_image_to_asset(data_dir: &Path, raw_url: &str) -> Option<(String, PathBuf)> {
    if !is_safe_remote_image_url(raw_url) {
        return None;
    }
    let cap = ZBROWSER_ASSET_IMAGE_MAX_BYTES.to_string();
    let out = Command::new("curl")
        .args([
            "-fsSL",
            "--proto",
            "=https,http",
            "--max-time",
            "12",
            "--max-filesize",
            &cap,
            "-A",
            "ZenkoBrowser/1.0",
            raw_url.trim(),
        ])
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    let hint = raw_url
        .split(['?', '#'])
        .next()
        .and_then(|p| Path::new(p).extension())
        .and_then(|e| e.to_str());
    import_image_asset_bytes(data_dir, &out.stdout, hint).ok()
}

/// Downloads a validated remote font (`https://`) safely into `<data_dir>/assets/fonts/`.
pub fn import_remote_font_to_asset(
    data_dir: &Path,
    raw_url: &str,
) -> Option<(String, &'static str, PathBuf)> {
    if !is_safe_remote_image_url(raw_url) {
        return None;
    }
    let cap = ZBROWSER_ASSET_FONT_MAX_BYTES.to_string();
    let out = Command::new("curl")
        .args([
            "-fsSL",
            "--proto",
            "=https,http",
            "--max-time",
            "12",
            "--max-filesize",
            &cap,
            "-A",
            "ZenkoBrowser/1.0",
            raw_url.trim(),
        ])
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    let hint = raw_url
        .split(['?', '#'])
        .next()
        .and_then(|p| Path::new(p).extension())
        .and_then(|e| e.to_str());
    import_font_asset_bytes(data_dir, &out.stdout, hint).ok()
}

/// Resolves any image source (`zenko://asset/...`, local path `/...` or `~/...` or `file://...`,
/// `data:image/...`, or remote `https://...`) into a local cached asset `(zenko://asset/..., PathBuf)`.
pub fn resolve_any_image_to_asset(data_dir: &Path, raw_input: &str) -> Option<(String, PathBuf)> {
    let trimmed = raw_input.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with(ZBROWSER_ASSET_URI_PREFIX) {
        let p = resolve_asset_file_path(data_dir, trimmed)?;
        return Some((trimmed.to_string(), p));
    }
    if trimmed.starts_with("data:image/") {
        return import_image_asset_from_data_url(data_dir, trimmed).ok();
    }
    if expand_local_asset_path(trimmed).is_some() {
        return import_image_asset_from_local_path(data_dir, trimmed).ok();
    }
    if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        return import_remote_image_to_asset(data_dir, trimmed);
    }
    None
}

/// Decodes a `data:image/...;base64,...` shell wallpaper immediately into `<data_dir>/assets/images/`
/// so Cairo and `zenko://asset/` can render uploaded shell wallpapers reliably.
pub fn materialize_shell_bg_data_url(data_dir: &Path, raw_url: &str) -> Option<PathBuf> {
    if let Ok((_, path)) = import_image_asset_from_data_url(data_dir, raw_url) {
        return Some(path);
    }
    let trimmed = raw_url.trim();
    if trimmed.is_empty() || trimmed.len() > ZBROWSER_HOME_WALLPAPER_MAX_LEN {
        return None;
    }
    let (ext, b64) = if let Some(rest) = trimmed.strip_prefix("data:image/png;base64,") {
        ("png", rest)
    } else if let Some(rest) = trimmed.strip_prefix("data:image/jpeg;base64,") {
        ("jpg", rest)
    } else if let Some(rest) = trimmed.strip_prefix("data:image/webp;base64,") {
        ("webp", rest)
    } else {
        return None;
    };
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .ok()?;
    if bytes.is_empty() || bytes.len() > ZBROWSER_HOME_WALLPAPER_MAX_LEN {
        return None;
    }
    let tag = fnv1a64_hex(&bytes);
    let path = data_dir.join(format!("{ZBROWSER_SHELL_BG_IMAGE_CACHE_BASENAME}_{tag}.{ext}"));
    if !path.exists() {
        let _ = std::fs::create_dir_all(data_dir);
        write_owner_only_atomic(&path, &bytes).ok()?;
    }
    Some(path)
}

/// Returns a cached local image path for a remote shell background URL if already downloaded,
/// or downloads it synchronously (intended for background threads).
pub fn fetch_and_cache_shell_bg_remote(data_dir: &Path, raw_url: &str) -> Option<PathBuf> {
    if let Some(p) = resolve_asset_file_path(data_dir, raw_url) {
        return Some(p);
    }
    if let Some((_, p)) = import_remote_image_to_asset(data_dir, raw_url) {
        return Some(p);
    }
    None
}

/// Returns the already-cached local path for a `zenko://asset/` or legacy shell background URL without blocking.
pub fn cached_shell_bg_remote_path(data_dir: &Path, raw_url: &str) -> Option<PathBuf> {
    if let Some(p) = resolve_asset_file_path(data_dir, raw_url) {
        return Some(p);
    }
    if let Ok((_, p)) = import_image_asset_from_local_path(data_dir, raw_url) {
        return Some(p);
    }
    if !is_safe_remote_image_url(raw_url) {
        return None;
    }
    let tag = fnv1a64_hex(raw_url.trim().as_bytes());
    let path = data_dir.join(format!("{ZBROWSER_SHELL_BG_IMAGE_CACHE_BASENAME}_{tag}.img"));
    path.exists().then_some(path)
}

/// Probes a single public HTTP(S) bookmark URL without leaking `Referer` or cookies,
/// returning `(http_status, optional_redirect_target, detail)`.
fn probe_bookmark_url_desktop(url: &str) -> BookmarkLinkCheckResult {
    if !is_safe_remote_image_url(url) {
        return BookmarkLinkCheckResult {
            id: String::new(),
            url: url.to_string(),
            status: BookmarkLinkStatus::Skipped,
            http_status: 0,
            redirected_url: None,
            detail: "Skipped local/non-public host".into(),
        };
    }
    let run_probe = |use_head: bool| -> Option<(u16, Option<String>)> {
        let mut cmd = Command::new("curl");
        cmd.args([
            "-sS",
            "--proto",
            "=http,https",
            "--max-time",
            "6",
            "-o",
            "/dev/null",
            "-w",
            "%{http_code}\n%{redirect_url}",
            "-A",
            "ZenkoBrowser/1.0 (+https://github.com/aswin402/zenko-browser)",
        ]);
        if use_head {
            cmd.arg("-I");
        } else {
            cmd.args(["-r", "0-0"]);
        }
        cmd.arg(url);
        let out = cmd.output().ok()?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        let mut lines = stdout.lines();
        let code = lines
            .next()
            .and_then(|s| s.trim().parse::<u16>().ok())
            .unwrap_or(0);
        let redir = lines
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);
        if code == 0 && !out.status.success() {
            return None;
        }
        Some((code, redir))
    };

    let first = run_probe(true);
    let probed = match first {
        Some((405 | 501 | 403, _)) => run_probe(false).or(first),
        other => other,
    };
    match probed {
        Some((code @ (200..=299 | 304), _)) => BookmarkLinkCheckResult {
            id: String::new(),
            url: url.to_string(),
            status: BookmarkLinkStatus::Ok,
            http_status: code,
            redirected_url: None,
            detail: format!("HTTP {code}"),
        },
        Some((code @ (301 | 308), redir)) => BookmarkLinkCheckResult {
            id: String::new(),
            url: url.to_string(),
            status: BookmarkLinkStatus::Redirect,
            http_status: code,
            redirected_url: redir,
            detail: format!("Permanent redirect ({code})"),
        },
        Some((code @ (302 | 303 | 307), redir)) => BookmarkLinkCheckResult {
            id: String::new(),
            url: url.to_string(),
            status: BookmarkLinkStatus::Ok,
            http_status: code,
            redirected_url: redir,
            detail: format!("Temporary redirect ({code})"),
        },
        Some((code, _)) if code > 0 => BookmarkLinkCheckResult {
            id: String::new(),
            url: url.to_string(),
            status: BookmarkLinkStatus::Broken,
            http_status: code,
            redirected_url: None,
            detail: format!("HTTP {code}"),
        },
        _ => BookmarkLinkCheckResult {
            id: String::new(),
            url: url.to_string(),
            status: BookmarkLinkStatus::Broken,
            http_status: 0,
            redirected_url: None,
            detail: "Connection / DNS error".into(),
        },
    }
}

/// Runs the native desktop bookmark health & duplicate checker (bounded 6-worker thread pool,
/// SSRF-guarded, zero-Referer) and persists link health statuses atomically.
pub fn check_bookmarks_health_desktop(data_dir: &Path) -> BookmarkHealthReport {
    let all = load_bookmarks_store(data_dir);
    let duplicate_groups = find_duplicate_bookmarks(&all);
    let links: Vec<(String, String)> = all
        .into_iter()
        .filter(|b| !b.is_separator() && !b.url.trim().is_empty())
        .map(|b| (b.id, b.url))
        .collect();

    let total_links = links.len();
    let workers = total_links.clamp(1, 6);
    let queue = std::sync::Arc::new(std::sync::Mutex::new(links.into_iter()));
    let collected = std::sync::Arc::new(std::sync::Mutex::new(Vec::with_capacity(total_links)));
    let mut handles = Vec::with_capacity(workers);
    for _ in 0..workers {
        let q = queue.clone();
        let out = collected.clone();
        handles.push(std::thread::spawn(move || {
            loop {
                let next = q.lock().ok().and_then(|mut guard| guard.next());
                let Some((id, url)) = next else {
                    break;
                };
                let mut res = probe_bookmark_url_desktop(&url);
                res.id = id;
                if let Ok(mut guard) = out.lock() {
                    guard.push(res);
                }
            }
        }));
    }
    for h in handles {
        let _ = h.join();
    }
    let results = collected
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let _ = apply_bookmark_health_results(data_dir, &results);

    let mut report = BookmarkHealthReport {
        checked_at: current_utc_rfc3339(),
        total_links,
        duplicate_groups,
        ..Default::default()
    };
    for r in &results {
        match r.status {
            BookmarkLinkStatus::Ok => report.ok_count += 1,
            BookmarkLinkStatus::Redirect => report.redirect_count += 1,
            BookmarkLinkStatus::Broken => report.broken_count += 1,
            BookmarkLinkStatus::Skipped | BookmarkLinkStatus::Unchecked => {
                report.skipped_count += 1
            }
        }
    }
    report.results = results;
    report
}

/// Anonymously downloads a single verified public CDN library asset (strictly validated against
/// `ZBROWSER_LOCAL_CDN_HOSTS`, zero `Referer`, zero `Cookie`, bounded 4 MiB) into `~/.zenko/localcdn/`.
/// Returns `true` when freshly cached on disk.
pub fn warm_local_cdn_url(
    data_dir: &Path,
    raw_url: &str,
    google_fonts_mode: zenko_browser_core::GoogleFontsMode,
) -> bool {
    let Some(matched) = zenko_browser_core::match_local_cdn_url(raw_url, google_fonts_mode) else {
        return false;
    };
    if let Some(existing) = zenko_browser_core::local_cdn_cache_path(data_dir, &matched.cache_key)
        && existing.is_file()
    {
        return false;
    }
    let max_bytes = zenko_browser_core::ZBROWSER_LOCAL_CDN_MAX_ASSET_BYTES.to_string();
    let out = Command::new("curl")
        .args([
            "-fsSL",
            "--proto",
            "=https",
            "--max-time",
            "8",
            "--max-filesize",
            &max_bytes,
            "-H",
            "Referer:",
            "-H",
            "Origin:",
            "-H",
            "Cookie:",
            "-A",
            "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15",
            &matched.clean_fetch_url,
        ])
        .output();
    let Ok(res) = out else {
        return false;
    };
    if !res.status.success() || res.stdout.is_empty() {
        return false;
    }
    // Sanity-reject accidental HTML error pages masquerading as JS/CSS bundles.
    let head = res.stdout.get(..64).unwrap_or(&res.stdout);
    let head_trim = String::from_utf8_lossy(head).trim_start().to_ascii_lowercase();
    if (matched.mime.contains("javascript") || matched.mime.contains("css"))
        && (head_trim.starts_with("<!doctype html") || head_trim.starts_with("<html"))
    {
        return false;
    }
    if zenko_browser_core::store_local_cdn_asset(data_dir, &matched.cache_key, &res.stdout).is_ok()
    {
        let _ = zenko_browser_core::record_local_cdn_telemetry(data_dir, 0, 0, 1);
        return true;
    }
    false
}

/// Pre-fetches the curated core LocalCDN library pack (`ZBROWSER_LOCAL_CDN_CORE_PREFETCH`) in a
/// bounded 4-worker pool into `<data_dir>/localcdn/`. Returns `(newly_cached, total_pack_size)`.
pub fn prefetch_local_cdn_core_pack(data_dir: &Path) -> (usize, usize) {
    let urls: Vec<String> = zenko_browser_core::ZBROWSER_LOCAL_CDN_CORE_PREFETCH
        .iter()
        .map(|&(_, u)| u.to_string())
        .collect();
    let total = urls.len();
    let queue = std::sync::Arc::new(std::sync::Mutex::new(urls.into_iter()));
    let cached = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut handles = Vec::with_capacity(4);
    for _ in 0..4 {
        let q = queue.clone();
        let cnt = cached.clone();
        let dir = data_dir.to_path_buf();
        handles.push(std::thread::spawn(move || {
            loop {
                let next = q.lock().ok().and_then(|mut g| g.next());
                let Some(url) = next else {
                    break;
                };
                if warm_local_cdn_url(&dir, &url, zenko_browser_core::GoogleFontsMode::LocalCache) {
                    cnt.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            }
        }));
    }
    for h in handles {
        let _ = h.join();
    }
    (cached.load(std::sync::atomic::Ordering::Relaxed), total)
}

fn is_allowed_audit_http_url(url: &str, allow_local: bool) -> bool {
    let low = url.trim().to_ascii_lowercase();
    if !(low.starts_with("http://") || low.starts_with("https://")) {
        return false;
    }
    if low.contains("169.254.169.254") || low.contains("metadata.google.internal") {
        return false;
    }
    allow_local || is_safe_remote_image_url(url)
}

/// Spawns `curl` and reads at most `max_bytes` from stdout before terminating the child so servers
/// that ignore `Range` can never stall downloading multi-megabyte HTML payloads.
/// When `stop_after_headers` is true, reading stops immediately once the final HTTP header block
/// terminates (`\r\n\r\n` or `\n\n`), achieving zero body download without `405` HEAD rejections.
fn curl_read_bounded(args: &[&str], max_bytes: usize, stop_after_headers: bool) -> Option<Vec<u8>> {
    use std::io::Read;
    use std::process::Stdio;
    let mut child = Command::new("curl")
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut buf = Vec::with_capacity(max_bytes.min(16_384));
    if let Some(mut stdout) = child.stdout.take() {
        if stop_after_headers {
            let mut chunk = [0u8; 1024];
            while buf.len() < max_bytes {
                let Ok(n) = stdout.read(&mut chunk) else { break };
                if n == 0 {
                    break;
                }
                let take = n.min(max_bytes - buf.len());
                buf.extend_from_slice(&chunk[..take]);
                // Stop once we have a non-3xx/non-1xx header block ending with CRLFCRLF.
                if let Some(sep) = buf.windows(4).rposition(|w| w == b"\r\n\r\n") {
                    let head_txt = String::from_utf8_lossy(&buf[..sep]);
                    let last_st = head_txt
                        .lines()
                        .rev()
                        .find(|l| l.starts_with("HTTP/"))
                        .and_then(|l| l.split_whitespace().nth(1))
                        .and_then(|s| s.parse::<u16>().ok())
                        .unwrap_or(0);
                    if last_st >= 200 && !matches!(last_st, 301 | 302 | 303 | 307 | 308) {
                        buf.truncate(sep + 4);
                        break;
                    }
                }
            }
        } else {
            let _ = stdout.take(max_bytes as u64).read_to_end(&mut buf);
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    Some(buf)
}

/// Parses an HTTP response buffer (handling `100 Continue` or multi-hop `-I -L` header chains by
/// returning the final header block + optional body prefix).
fn parse_final_http_response(
    raw: &str,
) -> (u16, std::collections::BTreeMap<String, String>, Option<String>, &str) {
    let mut rest = raw;
    let mut last_head = raw;
    let mut body = "";

    for _ in 0..8 {
        let trimmed = rest.trim_start_matches(['\r', '\n']);
        if !trimmed.starts_with("HTTP/") {
            break;
        }
        if let Some((h, b)) = trimmed
            .split_once("\r\n\r\n")
            .or_else(|| trimmed.split_once("\n\n"))
        {
            last_head = h;
            body = b;
            let next_trim = b.trim_start_matches(['\r', '\n']);
            if next_trim.starts_with("HTTP/") {
                rest = next_trim;
                continue;
            }
            break;
        } else {
            last_head = trimmed;
            body = "";
            break;
        }
    }

    let mut lines = last_head.lines();
    let status_line = lines.next().unwrap_or("");
    let raw_status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    let logical_status = match raw_status {
        206 => 200,
        other => other,
    };

    let mut headers: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    let mut location: Option<String> = None;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim();
            let val = v.trim();
            if key.is_empty() {
                continue;
            }
            if key.eq_ignore_ascii_case("location") {
                location = Some(val.to_string());
            }
            if !key.eq_ignore_ascii_case("set-cookie") && headers.len() < 48 {
                headers.insert(key.to_string(), val.chars().take(240).collect());
            }
        }
    }
    (logical_status, headers, location, body)
}

/// Traces an HTTP(S) redirect chain hop-by-hop (up to 10 hops, zero `Referer`, zero `Cookie`,
/// bounded 12 KB read per hop so servers ignoring `Range` never stall), capturing status codes,
/// `Location` targets, full HTTP response headers, and `<meta http-equiv="refresh">` redirects.
pub fn trace_redirect_chain_desktop(
    start_url: &str,
    allow_local: bool,
) -> zenko_browser_core::RedirectChainReport {
    let trimmed = start_url.trim();
    let mut hops: Vec<zenko_browser_core::RedirectHop> = Vec::new();

    if !is_allowed_audit_http_url(trimmed, allow_local) {
        return zenko_browser_core::analyze_redirect_chain(
            trimmed,
            vec![zenko_browser_core::RedirectHop {
                index: 1,
                url: trimmed.to_string(),
                status: 0,
                hop_kind: "error".into(),
                location: None,
                headers: std::collections::BTreeMap::new(),
            }],
        );
    }

    let mut current = trimmed.to_string();
    let mut visited: std::collections::HashSet<String> = std::collections::HashSet::new();

    for idx in 1..=10usize {
        if !visited.insert(current.to_ascii_lowercase()) {
            hops.push(zenko_browser_core::RedirectHop {
                index: idx,
                url: current.clone(),
                status: 0,
                hop_kind: "loop".into(),
                location: None,
                headers: std::collections::BTreeMap::new(),
            });
            break;
        }

        // Use fast zero-body HEAD first for redirect hops (avoids Range/stream stalls on 301s).
        let head_bytes = curl_read_bounded(
            &[
                "-sSI",
                "--proto",
                "=http,https",
                "--connect-timeout",
                "3",
                "--max-time",
                "5",
                "-H",
                "Referer:",
                "-H",
                "Cookie:",
                "-A",
                "ZenkoBrowser/1.0 (+https://github.com/aswin402/zenko-browser)",
                &current,
            ],
            8_192,
            false,
        );
        let head_raw = head_bytes
            .as_deref()
            .map(String::from_utf8_lossy)
            .unwrap_or_default();
        let (h_status, h_headers, h_loc, _) = parse_final_http_response(&head_raw);

        let (logical_status, headers, location, body_prefix_owned) =
            if matches!(h_status, 301 | 302 | 303 | 307 | 308) {
                (h_status, h_headers, h_loc, String::new())
            } else if matches!(h_status, 200)
                && h_headers
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
                    .is_none_or(|(_, v)| v.to_ascii_lowercase().contains("html"))
            {
                // Final 200 HTML: peek up to 8 KB to detect `<meta http-equiv="refresh">` if any.
                let body_peek = curl_read_bounded(
                    &[
                        "-sS",
                        "-i",
                        "--proto",
                        "=http,https",
                        "--connect-timeout",
                        "3",
                        "--max-time",
                        "5",
                        "--range",
                        "0-4095",
                        "-H",
                        "Referer:",
                        "-H",
                        "Cookie:",
                        "-A",
                        "ZenkoBrowser/1.0 (+https://github.com/aswin402/zenko-browser)",
                        &current,
                    ],
                    10_240,
                    false,
                );
                if let Some(b) = body_peek {
                    let s = String::from_utf8_lossy(&b);
                    let (st, hdrs, loc, bp) = parse_final_http_response(&s);
                    let merged_hdrs = if hdrs.is_empty() { h_headers } else { hdrs };
                    let merged_st = if st == 0 { h_status } else { st };
                    (merged_st, merged_hdrs, loc.or(h_loc), bp.to_string())
                } else {
                    (h_status, h_headers, h_loc, String::new())
                }
            } else if matches!(h_status, 0 | 403 | 405 | 501) {
                // Server rejected HEAD -> single bounded GET fallback.
                let Some(b) = curl_read_bounded(
                    &[
                        "-sS",
                        "-i",
                        "--proto",
                        "=http,https",
                        "--connect-timeout",
                        "3",
                        "--max-time",
                        "5",
                        "--range",
                        "0-4095",
                        "-H",
                        "Referer:",
                        "-H",
                        "Cookie:",
                        "-A",
                        "ZenkoBrowser/1.0 (+https://github.com/aswin402/zenko-browser)",
                        &current,
                    ],
                    10_240,
                    false,
                ) else {
                    hops.push(zenko_browser_core::RedirectHop {
                        index: idx,
                        url: current.clone(),
                        status: 0,
                        hop_kind: "error".into(),
                        location: None,
                        headers: std::collections::BTreeMap::new(),
                    });
                    break;
                };
                let s = String::from_utf8_lossy(&b);
                let (st, hdrs, loc, bp) = parse_final_http_response(&s);
                (st, hdrs, loc, bp.to_string())
            } else {
                (h_status, h_headers, h_loc, String::new())
            };
        let body_prefix = body_prefix_owned.as_str();

        if matches!(logical_status, 301 | 302 | 303 | 307 | 308)
            && let Some(loc_raw) = location.as_deref()
            && let Some(next_url) = zenko_browser_core::resolve_redirect_location(&current, loc_raw)
        {
            hops.push(zenko_browser_core::RedirectHop {
                index: idx,
                url: current.clone(),
                status: logical_status,
                hop_kind: format!("http_{logical_status}"),
                location: Some(next_url.clone()),
                headers,
            });
            if !is_allowed_audit_http_url(&next_url, allow_local) {
                break;
            }
            current = next_url;
            continue;
        }

        if logical_status == 200
            && let Some(meta_raw) = zenko_browser_core::extract_meta_refresh_target(body_prefix)
            && let Some(next_url) =
                zenko_browser_core::resolve_redirect_location(&current, &meta_raw)
            && next_url != current
        {
            hops.push(zenko_browser_core::RedirectHop {
                index: idx,
                url: current.clone(),
                status: logical_status,
                hop_kind: "meta_refresh".into(),
                location: Some(next_url.clone()),
                headers,
            });
            if !is_allowed_audit_http_url(&next_url, allow_local) {
                break;
            }
            current = next_url;
            continue;
        }

        hops.push(zenko_browser_core::RedirectHop {
            index: idx,
            url: current.clone(),
            status: logical_status,
            hop_kind: if logical_status == 0 {
                "error".into()
            } else {
                "final".into()
            },
            location,
            headers,
        });
        break;
    }

    zenko_browser_core::analyze_redirect_chain(trimmed, hops)
}

/// Fast zero-body HEAD response header fetcher with 60-second in-memory TTL cache (automatic
/// bounded GET fallback when servers reject HEAD with 405/501/403).
pub fn fetch_response_headers_desktop(
    url: &str,
    allow_local: bool,
) -> std::collections::BTreeMap<String, String> {
    use std::collections::{BTreeMap, HashMap};
    use std::sync::{Mutex, OnceLock};
    use std::time::Instant;

    static CACHE: OnceLock<Mutex<HashMap<String, (Instant, BTreeMap<String, String>)>>> =
        OnceLock::new();
    let trimmed = url.trim();
    if !is_allowed_audit_http_url(trimmed, allow_local) {
        return BTreeMap::new();
    }
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some((ts, cached)) = guard.get(trimmed)
        && ts.elapsed().as_secs() < 60
    {
        return cached.clone();
    }

    // Single-RTT GET that aborts reading immediately at CRLFCRLF (zero body download + zero 405 HEAD retries!).
    let mut hdrs = BTreeMap::new();
    if let Some(bytes) = curl_read_bounded(
        &[
            "-sS",
            "-i",
            "-L",
            "--max-redirs",
            "4",
            "--proto",
            "=http,https",
            "--connect-timeout",
            "3",
            "--max-time",
            "4",
            "-H",
            "Referer:",
            "-H",
            "Cookie:",
            "-A",
            "ZenkoBrowser/1.0 (+https://github.com/aswin402/zenko-browser)",
            trimmed,
        ],
        16_384,
        true,
    ) {
        let raw = String::from_utf8_lossy(&bytes);
        let (_, parsed_hdrs, _, _) = parse_final_http_response(&raw);
        hdrs = parsed_hdrs;
    }

    if !hdrs.is_empty()
        && let Ok(mut guard) = cache.lock()
    {
        if guard.len() >= 64 {
            guard.clear();
        }
        guard.insert(trimmed.to_string(), (Instant::now(), hdrs.clone()));
    }
    hdrs
}

/// Fetches and evaluates `<origin>/robots.txt` for `page_url` (RFC 9309, bounded 32 KB).
pub fn fetch_robots_txt_desktop(
    page_url: &str,
    allow_local: bool,
) -> zenko_browser_core::RobotsTxtAudit {
    let trimmed = page_url.trim();
    let Some((scheme, rest)) = trimmed.split_once("://") else {
        return zenko_browser_core::analyze_robots_txt("", 0, "", "/");
    };
    let origin_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let origin = format!("{scheme}://{}", &rest[..origin_end]);
    let target_path = rest[origin_end..]
        .split(['?', '#'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("/");
    let robots_url = format!("{origin}/robots.txt");
    if !is_allowed_audit_http_url(&robots_url, allow_local) {
        return zenko_browser_core::analyze_robots_txt(&robots_url, 0, "", target_path);
    }
    let Some(bytes) = curl_read_bounded(
        &[
            "-sS",
            "-i",
            "-L",
            "--max-redirs",
            "3",
            "--proto",
            "=http,https",
            "--max-time",
            "4",
            "-H",
            "Referer:",
            "-H",
            "Cookie:",
            "-A",
            "ZenkoBrowser/1.0 (+https://github.com/aswin402/zenko-browser)",
            &robots_url,
        ],
        36_864,
        false,
    ) else {
        return zenko_browser_core::analyze_robots_txt(&robots_url, 0, "", target_path);
    };
    let raw = String::from_utf8_lossy(&bytes);
    let (status, _, _, body) = parse_final_http_response(&raw);
    zenko_browser_core::analyze_robots_txt(&robots_url, status, body, target_path)
}

/// Checks up to 30 unique page links in a bounded 6-worker thread pool (SEO Minion / Ahrefs
/// Broken Link Checker parity — zero `Referer`, zero `Cookie`, SSRF-guarded).
pub fn check_page_links_desktop(urls: &[String], allow_local: bool) -> Value {
    let mut unique: Vec<String> = Vec::new();
    for u in urls {
        let t = u.trim();
        if is_allowed_audit_http_url(t, allow_local)
            && !unique.iter().any(|x| x == t)
            && unique.len() < 30
        {
            unique.push(t.to_string());
        }
    }
    let total = unique.len();
    if total == 0 {
        return json!({ "checked": 0, "ok": 0, "redirects": 0, "broken": 0, "items": [] });
    }
    let workers = total.clamp(1, 6);
    let queue = std::sync::Arc::new(std::sync::Mutex::new(unique.into_iter()));
    let results = std::sync::Arc::new(std::sync::Mutex::new(Vec::with_capacity(total)));
    let mut handles = Vec::with_capacity(workers);
    for _ in 0..workers {
        let q = queue.clone();
        let out = results.clone();
        handles.push(std::thread::spawn(move || {
            loop {
                let next = q.lock().ok().and_then(|mut g| g.next());
                let Some(u) = next else { break };
                // Follow up to 4 redirects to verify final destination status (catches 404 behind 301 www->apex).
                let cmd_out = Command::new("curl")
                    .args([
                        "-sS",
                        "-I",
                        "-L",
                        "--max-redirs",
                        "4",
                        "--proto",
                        "=http,https",
                        "--connect-timeout",
                        "3",
                        "--max-time",
                        "5",
                        "-o",
                        "/dev/null",
                        "-w",
                        "%{http_code}\n%{url_effective}",
                        "-H",
                        "Referer:",
                        "-H",
                        "Cookie:",
                        "-A",
                        "ZenkoBrowser/1.0 (+https://github.com/aswin402/zenko-browser)",
                        &u,
                    ])
                    .output();
                let (mut code, mut final_u) = match cmd_out {
                    Ok(o) => {
                        let s = String::from_utf8_lossy(&o.stdout);
                        let mut ls = s.lines();
                        let c = ls.next().and_then(|x| x.trim().parse::<u16>().ok()).unwrap_or(0);
                        let fu = ls.next().map(|x| x.trim().to_string()).unwrap_or_default();
                        (c, fu)
                    }
                    Err(_) => (0, String::new()),
                };
                if matches!(code, 403 | 405 | 501)
                    && let Some(b) = curl_read_bounded(
                        &[
                            "-sS", "-i", "-L", "--max-redirs", "4", "--proto", "=http,https",
                            "--connect-timeout", "3", "--max-time", "5", "-H", "Referer:", "-H", "Cookie:", &u,
                        ],
                        8_192,
                        true,
                    )
                {
                    let raw = String::from_utf8_lossy(&b);
                    let (st, _, _, _) = parse_final_http_response(&raw);
                    if st > 0 {
                        code = st;
                    }
                }
                if final_u == u {
                    final_u.clear();
                }
                let state = match code {
                    200..=299 | 304 => "ok",
                    300..=399 => "redirect",
                    _ => "broken",
                };
                if let Ok(mut g) = out.lock() {
                    g.push(json!({
                        "url": u,
                        "status": code,
                        "state": state,
                        "redirect": if final_u.is_empty() { Value::Null } else { json!(final_u) },
                        "detail": if code > 0 { format!("HTTP {code}") } else { "Connection error".into() },
                    }));
                }
            }
        }));
    }
    for h in handles {
        let _ = h.join();
    }
    let items = results.lock().map(|g| g.clone()).unwrap_or_default();
    let mut ok_n = 0usize;
    let mut redir_n = 0usize;
    let mut broken_n = 0usize;
    for it in &items {
        let st = it.get("status").and_then(Value::as_u64).unwrap_or(0);
        match st {
            200..=299 | 304 => ok_n += 1,
            300..=399 => redir_n += 1,
            _ => broken_n += 1,
        }
    }
    json!({
        "checked": items.len(),
        "ok": ok_n,
        "redirects": redir_n,
        "broken": broken_n,
        "items": items,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_date_downsample_and_shell_bg_data_url_work() {
        assert_eq!(civil_date_from_unix_secs(0), "1970-01-01");
        assert_eq!(civil_date_from_unix_secs(1_735_689_600), "2025-01-01");

        let ds = downsample_series(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0], 3);
        assert_eq!(ds, vec![1.0, 3.0, 6.0]);

        assert!(is_safe_remote_image_url("https://images.unsplash.com/photo.jpg"));
        assert!(!is_safe_remote_image_url("http://127.0.0.1/secret.png"));
        assert!(!is_safe_remote_image_url("http://169.254.169.254/latest"));
        assert!(!is_safe_remote_image_url("file:///etc/passwd"));

        let dir = std::env::temp_dir().join(format!("zenko_shell_bg_{}", zenko_browser_core::new_id()));
        let b64 = base64::engine::general_purpose::STANDARD.encode([137u8, 80, 78, 71, 13, 10, 26, 10]);
        let path = materialize_shell_bg_data_url(&dir, &format!("data:image/png;base64,{b64}"))
            .expect("materialize png");
        assert!(path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

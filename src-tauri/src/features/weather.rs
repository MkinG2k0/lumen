use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

use crate::core::models::WeatherPrefs;
use crate::core::state::{guard, AppState};
use crate::shell::window::write_prefs;

pub const WEATHER_STATUS_EVENT: &str = "weather-status";
pub const WEATHER_PREFS_EVENT: &str = "weather-prefs";

const REFRESH_TTL: Duration = Duration::from_secs(15 * 60);
const ERROR_RETRY_TTL: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherCurrent {
    pub temp: f64,
    pub feels_like: f64,
    pub weather_code: u16,
    pub is_day: bool,
    pub uv_index: f64,
    pub rain_chance: u8,
    pub precipitation_mm: f64,
    pub wind_speed_kmh: f64,
    pub wind_dir_deg: u16,
    pub humidity: u8,
    pub pressure_hpa: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherHourlyPoint {
    pub time: String,
    pub hour_label: String,
    pub temp: f64,
    pub rain_chance: u8,
    pub precipitation_mm: f64,
    pub uv_index: f64,
    pub weather_code: u16,
    pub is_day: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherDailyPoint {
    pub date: String,
    pub weather_code: u16,
    pub temp_min: f64,
    pub temp_max: f64,
    pub rain_chance_max: u8,
    pub precipitation_mm: f64,
    pub uv_index_max: f64,
    pub sunrise: String,
    pub sunset: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherStatus {
    pub place: String,
    pub timezone: String,
    pub updated_at: String,
    pub unit: String,
    pub current: WeatherCurrent,
    pub hourly: Vec<WeatherHourlyPoint>,
    pub daily: Vec<WeatherDailyPoint>,
    pub error: Option<String>,
    pub show_in_toolbar: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherCitySuggestion {
    pub name: String,
    pub admin1: String,
    pub country: String,
    pub lat: f64,
    pub lon: f64,
    pub timezone: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FetchKey {
    city: String,
    lat_bits: Option<i64>,
    lon_bits: Option<i64>,
    unit: String,
}

impl FetchKey {
    fn from_prefs(prefs: &WeatherPrefs) -> Self {
        Self {
            city: prefs.city.clone(),
            lat_bits: prefs.lat.map(|v| (v * 10_000.0).round() as i64),
            lon_bits: prefs.lon.map(|v| (v * 10_000.0).round() as i64),
            unit: prefs.unit.clone(),
        }
    }
}

#[derive(Default)]
struct CachedWeather {
    fetch_key: Option<FetchKey>,
    fetched_at: Option<Instant>,
    last_attempt_at: Option<Instant>,
    status: Option<WeatherStatus>,
    error: Option<String>,
}

#[derive(Default)]
pub struct WeatherState {
    cache: Mutex<CachedWeather>,
}

fn http_client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent("lumen-weather")
        .build()
        .map_err(|err| err.to_string())
}

fn read_prefs(app: &AppHandle) -> WeatherPrefs {
    app.try_state::<AppState>()
        .map(|state| guard(&state.prefs).weather.clone().clamped())
        .unwrap_or_default()
}

fn feature_enabled(app: &AppHandle) -> bool {
    app.try_state::<AppState>()
        .map(|state| guard(&state.prefs).is_active("weather"))
        .unwrap_or(false)
}

fn val_f64(arr: Option<&Vec<Value>>, idx: usize) -> f64 {
    arr.and_then(|v| v.get(idx))
        .and_then(|v| v.as_f64())
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
}

fn val_u8_pct(arr: Option<&Vec<Value>>, idx: usize) -> u8 {
    val_f64(arr, idx).round().clamp(0.0, 100.0) as u8
}

fn val_u16(arr: Option<&Vec<Value>>, idx: usize) -> u16 {
    val_f64(arr, idx).round().clamp(0.0, 65535.0) as u16
}

fn val_str(arr: Option<&Vec<Value>>, idx: usize) -> String {
    arr.and_then(|v| v.get(idx))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

fn extract_hhmm_from_iso(iso: &str) -> String {
    if let Some((_, rest)) = iso.split_once('T') {
        if rest.len() >= 5 {
            return rest[..5].to_string();
        }
    }
    String::new()
}

pub fn parse_open_meteo_forecast(
    raw: &Value,
    place: &str,
    unit: &str,
    show_in_toolbar: bool,
) -> Result<WeatherStatus, String> {
    let current_obj = raw
        .get("current")
        .and_then(|v| v.as_object())
        .ok_or_else(|| "Open-Meteo: отсутствует блок current".to_string())?;

    let timezone = raw
        .get("timezone")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let current_time = current_obj
        .get("time")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let updated_at = extract_hhmm_from_iso(current_time);

    let hourly_obj = raw.get("hourly").and_then(|v| v.as_object());
    let h_times = hourly_obj
        .and_then(|o| o.get("time"))
        .and_then(|v| v.as_array());
    let h_temp = hourly_obj
        .and_then(|o| o.get("temperature_2m"))
        .and_then(|v| v.as_array());
    let h_rain = hourly_obj
        .and_then(|o| o.get("precipitation_probability"))
        .and_then(|v| v.as_array());
    let h_precip = hourly_obj
        .and_then(|o| o.get("precipitation"))
        .and_then(|v| v.as_array());
    let h_uv = hourly_obj
        .and_then(|o| o.get("uv_index"))
        .and_then(|v| v.as_array());
    let h_code = hourly_obj
        .and_then(|o| o.get("weather_code"))
        .and_then(|v| v.as_array());
    let h_is_day = hourly_obj
        .and_then(|o| o.get("is_day"))
        .and_then(|v| v.as_array());

    // Find start index in hourly array matching current hour (YYYY-MM-DDTHH)
    let current_hour_prefix = if current_time.len() >= 13 {
        &current_time[..13]
    } else {
        ""
    };
    let start_idx = h_times
        .and_then(|times| {
            if current_hour_prefix.is_empty() {
                return None;
            }
            times.iter().position(|item| {
                item.as_str()
                    .map(|s| s.starts_with(current_hour_prefix))
                    .unwrap_or(false)
            })
        })
        .unwrap_or(0);

    let mut hourly = Vec::new();
    if let Some(times) = h_times {
        let end_idx = (start_idx + 24).min(times.len());
        for idx in start_idx..end_idx {
            let time = val_str(Some(times), idx);
            let hour_label = extract_hhmm_from_iso(&time);
            hourly.push(WeatherHourlyPoint {
                time,
                hour_label,
                temp: val_f64(h_temp, idx),
                rain_chance: val_u8_pct(h_rain, idx),
                precipitation_mm: val_f64(h_precip, idx).max(0.0),
                uv_index: val_f64(h_uv, idx).max(0.0),
                weather_code: val_u16(h_code, idx),
                is_day: val_f64(h_is_day, idx) >= 0.5,
            });
        }
    }

    let fallback_uv = hourly.first().map(|p| p.uv_index).unwrap_or(0.0);
    let fallback_rain = hourly.first().map(|p| p.rain_chance).unwrap_or(0);

    let current = WeatherCurrent {
        temp: current_obj
            .get("temperature_2m")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0),
        feels_like: current_obj
            .get("apparent_temperature")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0),
        weather_code: current_obj
            .get("weather_code")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u16,
        is_day: current_obj
            .get("is_day")
            .and_then(|v| v.as_u64())
            .map(|v| v != 0)
            .unwrap_or(true),
        uv_index: current_obj
            .get("uv_index")
            .and_then(|v| v.as_f64())
            .unwrap_or(fallback_uv)
            .max(0.0),
        rain_chance: current_obj
            .get("precipitation_probability")
            .and_then(|v| v.as_f64())
            .map(|v| v.round().clamp(0.0, 100.0) as u8)
            .unwrap_or(fallback_rain),
        precipitation_mm: current_obj
            .get("precipitation")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0)
            .max(0.0),
        wind_speed_kmh: current_obj
            .get("wind_speed_10m")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0)
            .max(0.0),
        wind_dir_deg: current_obj
            .get("wind_direction_10m")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0)
            .rem_euclid(360.0) as u16,
        humidity: current_obj
            .get("relative_humidity_2m")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0)
            .round()
            .clamp(0.0, 100.0) as u8,
        pressure_hpa: current_obj
            .get("surface_pressure")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0)
            .max(0.0),
    };

    let daily_obj = raw.get("daily").and_then(|v| v.as_object());
    let d_dates = daily_obj
        .and_then(|o| o.get("time"))
        .and_then(|v| v.as_array());
    let d_code = daily_obj
        .and_then(|o| o.get("weather_code"))
        .and_then(|v| v.as_array());
    let d_min = daily_obj
        .and_then(|o| o.get("temperature_2m_min"))
        .and_then(|v| v.as_array());
    let d_max = daily_obj
        .and_then(|o| o.get("temperature_2m_max"))
        .and_then(|v| v.as_array());
    let d_rain = daily_obj
        .and_then(|o| o.get("precipitation_probability_max"))
        .and_then(|v| v.as_array());
    let d_precip = daily_obj
        .and_then(|o| o.get("precipitation_sum"))
        .and_then(|v| v.as_array());
    let d_uv = daily_obj
        .and_then(|o| o.get("uv_index_max"))
        .and_then(|v| v.as_array());
    let d_sunrise = daily_obj
        .and_then(|o| o.get("sunrise"))
        .and_then(|v| v.as_array());
    let d_sunset = daily_obj
        .and_then(|o| o.get("sunset"))
        .and_then(|v| v.as_array());

    let mut daily = Vec::new();
    if let Some(dates) = d_dates {
        for idx in 0..dates.len().min(7) {
            let sunrise_raw = val_str(d_sunrise, idx);
            let sunset_raw = val_str(d_sunset, idx);
            daily.push(WeatherDailyPoint {
                date: val_str(Some(dates), idx),
                weather_code: val_u16(d_code, idx),
                temp_min: val_f64(d_min, idx),
                temp_max: val_f64(d_max, idx),
                rain_chance_max: val_u8_pct(d_rain, idx),
                precipitation_mm: val_f64(d_precip, idx).max(0.0),
                uv_index_max: val_f64(d_uv, idx).max(0.0),
                sunrise: extract_hhmm_from_iso(&sunrise_raw),
                sunset: extract_hhmm_from_iso(&sunset_raw),
            });
        }
    }

    Ok(WeatherStatus {
        place: place.to_string(),
        timezone,
        updated_at,
        unit: if unit == "f" { "f".into() } else { "c".into() },
        current,
        hourly,
        daily,
        error: None,
        show_in_toolbar,
    })
}

pub fn parse_geocoding_results(raw: &Value) -> Vec<WeatherCitySuggestion> {
    let Some(items) = raw.get("results").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let name = item.get("name")?.as_str()?.trim().to_string();
            let lat = item.get("latitude")?.as_f64()?;
            let lon = item.get("longitude")?.as_f64()?;
            if name.is_empty() || !lat.is_finite() || !lon.is_finite() {
                return None;
            }
            Some(WeatherCitySuggestion {
                name,
                admin1: item
                    .get("admin1")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                country: item
                    .get("country")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                lat,
                lon,
                timezone: item
                    .get("timezone")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
            })
        })
        .collect()
}

fn search_cities_internal(query: &str) -> Result<Vec<WeatherCitySuggestion>, String> {
    let trimmed = query.trim();
    if trimmed.len() < 2 {
        return Ok(Vec::new());
    }
    let client = http_client()?;
    let raw: Value = client
        .get("https://geocoding-api.open-meteo.com/v1/search")
        .query(&[
            ("name", trimmed),
            ("count", "6"),
            ("language", "ru"),
            ("format", "json"),
        ])
        .send()
        .map_err(|_| "Геокодер Open-Meteo не ответил".to_string())?
        .json()
        .map_err(|_| "Геокодер вернул некорректный JSON".to_string())?;
    Ok(parse_geocoding_results(&raw))
}

fn detect_geo_internal() -> Result<WeatherCitySuggestion, String> {
    let client = http_client()?;
    if let Ok(resp) = client.get("https://ipwho.is/").send() {
        if let Ok(json) = resp.json::<Value>() {
            let ok = json.get("success").and_then(|v| v.as_bool()).unwrap_or(true);
            let lat = json.get("latitude").and_then(|v| v.as_f64());
            let lon = json.get("longitude").and_then(|v| v.as_f64());
            if ok {
                if let (Some(lat), Some(lon)) = (lat, lon) {
                    let city = json
                        .get("city")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    let country = json
                        .get("country")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    let timezone = json
                        .get("timezone")
                        .and_then(|v| v.get("id"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    return Ok(WeatherCitySuggestion {
                        name: if city.is_empty() {
                            format!("{lat:.2}, {lon:.2}")
                        } else {
                            city
                        },
                        admin1: String::new(),
                        country,
                        lat,
                        lon,
                        timezone,
                    });
                }
            }
        }
    }

    if let Ok(resp) = client.get("https://ipapi.co/json/").send() {
        if let Ok(json) = resp.json::<Value>() {
            let lat = json.get("latitude").and_then(|v| v.as_f64());
            let lon = json.get("longitude").and_then(|v| v.as_f64());
            if let (Some(lat), Some(lon)) = (lat, lon) {
                let city = json
                    .get("city")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let country = json
                    .get("country_name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let timezone = json
                    .get("timezone")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                return Ok(WeatherCitySuggestion {
                    name: if city.is_empty() {
                        format!("{lat:.2}, {lon:.2}")
                    } else {
                        city
                    },
                    admin1: String::new(),
                    country,
                    lat,
                    lon,
                    timezone,
                });
            }
        }
    }

    Err("Не удалось определить геопозицию по IP".into())
}

fn fetch_forecast_for_prefs(app: &AppHandle, prefs: &WeatherPrefs) -> Result<WeatherStatus, String> {
    let mut resolved = prefs.clone();

    if resolved.lat.is_none() || resolved.lon.is_none() {
        if !resolved.city.trim().is_empty() {
            let cities = search_cities_internal(&resolved.city)?;
            if let Some(first) = cities.into_iter().next() {
                resolved.city = first.name;
                resolved.country = first.country;
                resolved.lat = Some(first.lat);
                resolved.lon = Some(first.lon);
                resolved.timezone = first.timezone;
            } else {
                return Err(format!("Город «{}» не найден", resolved.city));
            }
        } else {
            let detected = detect_geo_internal()?;
            resolved.city = detected.name;
            resolved.country = detected.country;
            resolved.lat = Some(detected.lat);
            resolved.lon = Some(detected.lon);
            resolved.timezone = detected.timezone;
            // Save detected geo so we don't query IP geolocation on every poll
            if let Some(state) = app.try_state::<AppState>() {
                let saved = {
                    let mut all = guard(&state.prefs);
                    all.weather = resolved.clone().clamped();
                    all.clone()
                };
                let _ = write_prefs(&state.root, &saved);
                let _ = app.emit(WEATHER_PREFS_EVENT, &saved.weather);
            }
        }
    }

    let lat = resolved.lat.ok_or("Нет широты")?;
    let lon = resolved.lon.ok_or("Нет долготы")?;
    let lat_s = format!("{lat:.4}");
    let lon_s = format!("{lon:.4}");
    let temp_unit = if resolved.unit == "f" {
        "fahrenheit"
    } else {
        "celsius"
    };

    let client = http_client()?;
    let raw: Value = client
        .get("https://api.open-meteo.com/v1/forecast")
        .query(&[
            ("latitude", lat_s.as_str()),
            ("longitude", lon_s.as_str()),
            (
                "current",
                "temperature_2m,apparent_temperature,weather_code,is_day,precipitation_probability,precipitation,wind_speed_10m,wind_direction_10m,relative_humidity_2m,surface_pressure,uv_index",
            ),
            (
                "hourly",
                "temperature_2m,precipitation_probability,precipitation,uv_index,weather_code,is_day",
            ),
            (
                "daily",
                "weather_code,temperature_2m_max,temperature_2m_min,uv_index_max,precipitation_probability_max,precipitation_sum,sunrise,sunset",
            ),
            ("temperature_unit", temp_unit),
            ("timezone", "auto"),
            ("forecast_days", "7"),
        ])
        .send()
        .map_err(|_| "Сервис погоды Open-Meteo не ответил".to_string())?
        .json()
        .map_err(|_| "Open-Meteo вернул некорректный JSON".to_string())?;

    let place = if resolved.city.is_empty() {
        format!("{lat:.2}, {lon:.2}")
    } else {
        resolved.city.clone()
    };
    parse_open_meteo_forecast(&raw, &place, &resolved.unit, resolved.show_in_toolbar)
}

fn build_fallback_status(cache: &CachedWeather, prefs: &WeatherPrefs) -> WeatherStatus {
    if let Some(mut status) = cache.status.clone() {
        status.error = cache.error.clone();
        status.show_in_toolbar = prefs.show_in_toolbar;
        return status;
    }
    WeatherStatus {
        place: prefs.city.clone(),
        timezone: prefs.timezone.clone(),
        unit: prefs.unit.clone(),
        error: cache.error.clone(),
        show_in_toolbar: prefs.show_in_toolbar,
        ..WeatherStatus::default()
    }
}

fn refresh_internal(app: &AppHandle, force: bool) -> WeatherStatus {
    let prefs = read_prefs(app);
    let target_key = FetchKey::from_prefs(&prefs);
    let weather_state = app.state::<WeatherState>();
    let now = Instant::now();

    let needs_fetch = {
        let cache = guard(&weather_state.cache);
        if force {
            true
        } else if cache.fetch_key.as_ref() != Some(&target_key) {
            true
        } else if let Some(fetched_at) = cache.fetched_at {
            now.duration_since(fetched_at) >= REFRESH_TTL
        } else if let Some(attempt_at) = cache.last_attempt_at {
            now.duration_since(attempt_at) >= ERROR_RETRY_TTL
        } else {
            true
        }
    };

    if needs_fetch {
        {
            let mut cache = guard(&weather_state.cache);
            cache.last_attempt_at = Some(now);
        }
        match fetch_forecast_for_prefs(app, &prefs) {
            Ok(status) => {
                let latest_prefs = read_prefs(app);
                let latest_key = FetchKey::from_prefs(&latest_prefs);
                let mut cache = guard(&weather_state.cache);
                cache.fetch_key = Some(latest_key);
                cache.fetched_at = Some(Instant::now());
                cache.status = Some(status);
                cache.error = None;
            }
            Err(err) => {
                let mut cache = guard(&weather_state.cache);
                cache.error = Some(err);
            }
        }
    }

    let latest_prefs = read_prefs(app);
    let cache = guard(&weather_state.cache);
    let status = build_fallback_status(&cache, &latest_prefs);
    drop(cache);
    let _ = app.emit(WEATHER_STATUS_EVENT, &status);
    status
}

pub fn spawn(app: AppHandle) {
    thread::spawn(move || loop {
        if feature_enabled(&app) {
            let _ = refresh_internal(&app, false);
        }
        thread::sleep(Duration::from_secs(60));
    });
}

pub fn cached_status(app: &AppHandle) -> Option<WeatherStatus> {
    let prefs = read_prefs(app);
    let state = app.try_state::<WeatherState>()?;
    let cache = guard(&state.cache);
    cache
        .status
        .is_some()
        .then(|| build_fallback_status(&cache, &prefs))
}

#[tauri::command]
pub async fn weather_status(app: AppHandle) -> Result<WeatherStatus, String> {
    let prefs = read_prefs(&app);
    let cached = {
        let state = app.state::<WeatherState>();
        let cache = guard(&state.cache);
        cache
            .status
            .is_some()
            .then(|| build_fallback_status(&cache, &prefs))
    };
    if let Some(status) = cached {
        return Ok(status);
    }
    crate::shell::off_ui(move || refresh_internal(&app, false)).await
}

#[tauri::command]
pub async fn weather_refresh(app: AppHandle) -> Result<WeatherStatus, String> {
    crate::shell::off_ui(move || refresh_internal(&app, true)).await
}

#[tauri::command]
pub fn weather_prefs(app: AppHandle) -> WeatherPrefs {
    read_prefs(&app)
}

#[tauri::command]
pub fn set_weather_prefs(app: AppHandle, prefs: WeatherPrefs) -> WeatherPrefs {
    let clamped = prefs.clamped();
    let state = app.state::<AppState>();
    let saved = {
        let mut all = guard(&state.prefs);
        all.weather = clamped.clone();
        all.clone()
    };
    let _ = write_prefs(&state.root, &saved);
    let _ = app.emit(WEATHER_PREFS_EVENT, &clamped);
    let handle = app.clone();
    thread::spawn(move || {
        let _ = refresh_internal(&handle, true);
    });
    clamped
}

#[tauri::command]
pub async fn weather_search_city(query: String) -> Result<Vec<WeatherCitySuggestion>, String> {
    crate::shell::off_ui(move || search_cities_internal(&query)).await?
}

#[tauri::command]
pub async fn weather_detect_geo() -> Result<WeatherCitySuggestion, String> {
    crate::shell::off_ui(detect_geo_internal).await?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_open_meteo_forecast_extracts_current_24h_slice_and_7d() {
        let mut h_times = Vec::new();
        let mut h_temps = Vec::new();
        let mut h_rain = Vec::new();
        let mut h_precip = Vec::new();
        let mut h_uv = Vec::new();
        let mut h_code = Vec::new();
        let mut h_day = Vec::new();

        for day in [14u8, 15u8] {
            for hour in 0u8..24u8 {
                h_times.push(json!(format!("2026-12-{day:02}T{hour:02}:00")));
                h_temps.push(json!(10.0 + f64::from(hour) * 0.2));
                h_rain.push(json!((hour * 3) % 100));
                h_precip.push(json!(if hour == 23 { 1.4 } else { 0.0 }));
                h_uv.push(json!(if (10..=15).contains(&hour) { 4.5 } else { 0.0 }));
                h_code.push(json!(if hour == 23 { 61 } else { 2 }));
                h_day.push(json!(if (8..=17).contains(&hour) { 1 } else { 0 }));
            }
        }

        let d_dates: Vec<Value> = (14..21).map(|d| json!(format!("2026-12-{d:02}"))).collect();
        let d_code = vec![json!(61); 7];
        let d_min = vec![json!(5.0); 7];
        let d_max = vec![json!(15.0); 7];
        let d_rain = vec![json!(65); 7];
        let d_precip = vec![json!(3.2); 7];
        let d_uv = vec![json!(5.2); 7];
        let d_sunrise = vec![json!("2026-12-14T08:45"); 7];
        let d_sunset = vec![json!("2026-12-14T16:00"); 7];

        let payload = json!({
            "timezone": "Europe/Moscow",
            "current": {
                "time": "2026-12-14T22:15",
                "temperature_2m": 14.2,
                "apparent_temperature": 12.1,
                "weather_code": 2,
                "is_day": 0,
                "uv_index": 3.4,
                "precipitation_probability": 65,
                "precipitation": 0.4,
                "wind_speed_10m": 18.5,
                "wind_direction_10m": 215,
                "relative_humidity_2m": 78,
                "surface_pressure": 1012.4
            },
            "hourly": {
                "time": h_times,
                "temperature_2m": h_temps,
                "precipitation_probability": h_rain,
                "precipitation": h_precip,
                "uv_index": h_uv,
                "weather_code": h_code,
                "is_day": h_day
            },
            "daily": {
                "time": d_dates,
                "weather_code": d_code,
                "temperature_2m_min": d_min,
                "temperature_2m_max": d_max,
                "precipitation_probability_max": d_rain,
                "precipitation_sum": d_precip,
                "uv_index_max": d_uv,
                "sunrise": d_sunrise,
                "sunset": d_sunset
            }
        });

        let status = parse_open_meteo_forecast(&payload, "Москва", "c", true).expect("parsed");
        assert_eq!(status.place, "Москва");
        assert_eq!(status.timezone, "Europe/Moscow");
        assert_eq!(status.updated_at, "22:15");
        assert!((status.current.temp - 14.2).abs() < 1e-6);
        assert!((status.current.uv_index - 3.4).abs() < 1e-6);
        assert_eq!(status.current.rain_chance, 65);
        assert!(!status.current.is_day);
        assert_eq!(status.hourly.len(), 24);
        assert_eq!(status.hourly[0].hour_label, "22:00");
        assert_eq!(status.hourly[2].hour_label, "00:00");
        assert_eq!(status.daily.len(), 7);
        assert_eq!(status.daily[0].sunrise, "08:45");
        assert_eq!(status.daily[0].sunset, "16:00");
    }

    #[test]
    fn parse_open_meteo_forecast_handles_short_hourly_array() {
        let payload = json!({
            "timezone": "UTC",
            "current": {
                "time": "2026-12-14T23:00",
                "temperature_2m": 10.0,
                "apparent_temperature": 9.0,
                "weather_code": 0,
                "is_day": 0
            },
            "hourly": {
                "time": ["2026-12-14T23:00", "2026-12-15T00:00"],
                "temperature_2m": [10.0, 9.5],
                "precipitation_probability": [10, 20],
                "precipitation": [0.0, 0.1],
                "uv_index": [0.0, 0.0],
                "weather_code": [0, 1],
                "is_day": [0, 0]
            },
            "daily": {
                "time": ["2026-12-14"],
                "weather_code": [0],
                "temperature_2m_min": [5.0],
                "temperature_2m_max": [12.0],
                "precipitation_probability_max": [20],
                "precipitation_sum": [0.1],
                "uv_index_max": [2.0],
                "sunrise": ["2026-12-14T08:00"],
                "sunset": ["2026-12-14T16:30"]
            }
        });

        let status = parse_open_meteo_forecast(&payload, "Test", "c", false).expect("parsed");
        assert_eq!(status.hourly.len(), 2);
        assert_eq!(status.daily.len(), 1);
        assert_eq!(status.current.rain_chance, 10);
    }

    #[test]
    fn parse_geocoding_results_maps_city_country_coords() {
        let raw = json!({
            "results": [
                {
                    "name": "Казань",
                    "admin1": "Татарстан",
                    "country": "Россия",
                    "latitude": 55.7961,
                    "longitude": 49.1064,
                    "timezone": "Europe/Moscow"
                }
            ]
        });
        let list = parse_geocoding_results(&raw);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "Казань");
        assert_eq!(list[0].admin1, "Татарстан");
        assert_eq!(list[0].country, "Россия");
        assert!((list[0].lat - 55.7961).abs() < 1e-4);
    }

    #[test]
    fn weather_prefs_clamped_sanitizes_unit_and_coords() {
        let dirty = WeatherPrefs {
            city: "  Москва  ".into(),
            country: " Россия ".into(),
            lat: Some(120.0),
            lon: Some(-250.0),
            timezone: "Europe/Moscow".into(),
            unit: "kelvin".into(),
            show_in_toolbar: true,
        };
        let clean = dirty.clamped();
        assert_eq!(clean.city, "Москва");
        assert_eq!(clean.unit, "c");
        assert_eq!(clean.lat, Some(90.0));
        assert_eq!(clean.lon, Some(-180.0));
    }
}

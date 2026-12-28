use std::collections::HashSet;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::System::SystemInformation::GetLocalTime;

use crate::core::models::{PrayerOffsetsMap, PrayerPrefs};
use crate::core::state::{guard, AppState};
use crate::shell::notify::{self, NoticeRequest};
use crate::shell::window::write_prefs;

pub const PRAYER_STATUS_EVENT: &str = "prayer-status";
pub const PRAYER_PREFS_EVENT: &str = "prayer-prefs";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PrayerName {
    Fajr,
    Dhuhr,
    Asr,
    Maghrib,
    Isha,
}

impl PrayerName {
    pub const ALL: [PrayerName; 5] = [
        PrayerName::Fajr,
        PrayerName::Dhuhr,
        PrayerName::Asr,
        PrayerName::Maghrib,
        PrayerName::Isha,
    ];

    pub fn key(self) -> &'static str {
        match self {
            PrayerName::Fajr => "fajr",
            PrayerName::Dhuhr => "dhuhr",
            PrayerName::Asr => "asr",
            PrayerName::Maghrib => "maghrib",
            PrayerName::Isha => "isha",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PrayerName::Fajr => "Фаджр",
            PrayerName::Dhuhr => "Зухр",
            PrayerName::Asr => "Аср",
            PrayerName::Maghrib => "Магриб",
            PrayerName::Isha => "Иша",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrayerTimings {
    pub fajr: String,
    pub dhuhr: String,
    pub asr: String,
    pub maghrib: String,
    pub isha: String,
}

impl PrayerTimings {
    pub fn get(&self, name: PrayerName) -> &str {
        match name {
            PrayerName::Fajr => &self.fajr,
            PrayerName::Dhuhr => &self.dhuhr,
            PrayerName::Asr => &self.asr,
            PrayerName::Maghrib => &self.maghrib,
            PrayerName::Isha => &self.isha,
        }
    }

    pub fn is_complete(&self) -> bool {
        !self.fajr.is_empty()
            && !self.dhuhr.is_empty()
            && !self.asr.is_empty()
            && !self.maghrib.is_empty()
            && !self.isha.is_empty()
    }
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrayerStatus {
    pub date_key: String,
    pub place: String,
    pub timezone: String,
    pub hijri_date: String,
    pub sunrise: String,
    pub timings: PrayerTimings,
    pub next_prayer: Option<PrayerName>,
    pub next_time: String,
    pub remaining_seconds: i64,
    pub error: Option<String>,
    pub show_in_toolbar: bool,
    pub toolbar_show_countdown: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedGeo {
    pub city: String,
    pub lat: f64,
    pub lon: f64,
    pub timezone: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FetchKey {
    date_key: String,
    geo_mode: String,
    city: String,
    lat_bits: Option<i64>,
    lon_bits: Option<i64>,
    method: u8,
    school: u8,
}

impl FetchKey {
    fn from_prefs(date_key: &str, prefs: &PrayerPrefs) -> Self {
        Self {
            date_key: date_key.to_string(),
            geo_mode: prefs.geo_mode.clone(),
            city: prefs.city.trim().to_lowercase(),
            lat_bits: prefs.lat.map(|v| (v * 10000.0).round() as i64),
            lon_bits: prefs.lon.map(|v| (v * 10000.0).round() as i64),
            method: prefs.method,
            school: prefs.school,
        }
    }
}

#[derive(Debug, Clone, Default)]
struct CachedSchedule {
    date_key: String,
    place: String,
    timezone: String,
    hijri_date: String,
    sunrise: String,
    raw_timings: PrayerTimings,
    error: Option<String>,
    fetch_key: Option<FetchKey>,
}

pub struct PrayerState {
    cache: Mutex<CachedSchedule>,
    notified: Mutex<HashSet<(String, &'static str, &'static str)>>,
}

impl Default for PrayerState {
    fn default() -> Self {
        Self {
            cache: Mutex::new(CachedSchedule::default()),
            notified: Mutex::new(HashSet::new()),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct LocalDateTime {
    year: u16,
    month: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
}

impl LocalDateTime {
    fn now() -> Self {
        let lt = unsafe { GetLocalTime() };
        Self {
            year: lt.wYear,
            month: lt.wMonth,
            day: lt.wDay,
            hour: lt.wHour,
            minute: lt.wMinute,
            second: lt.wSecond,
        }
    }

    fn date_key(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    fn seconds_of_day(self) -> i64 {
        (self.hour as i64) * 3600 + (self.minute as i64) * 60 + (self.second as i64)
    }
}

fn http_client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent("lumen-prayer")
        .build()
        .map_err(|err| err.to_string())
}

fn parse_hhmm(value: &str) -> Option<i32> {
    let head = value.trim().get(..5)?;
    let bytes = head.as_bytes();
    if bytes.len() == 5
        && bytes[2] == b':'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, byte)| i == 2 || byte.is_ascii_digit())
    {
        let h: i32 = head[0..2].parse().ok()?;
        let m: i32 = head[3..5].parse().ok()?;
        if (0..=23).contains(&h) && (0..=59).contains(&m) {
            return Some(h * 60 + m);
        }
    }
    None
}

fn format_minutes(total_minutes: i32) -> String {
    let wrapped = total_minutes.rem_euclid(24 * 60);
    format!("{:02}:{:02}", wrapped / 60, wrapped % 60)
}

fn apply_offset(raw: &str, offset_min: i16) -> String {
    let Some(base) = parse_hhmm(raw) else {
        return raw.to_string();
    };
    format_minutes(base + i32::from(offset_min))
}

pub fn apply_offsets(raw: &PrayerTimings, offsets: &PrayerOffsetsMap) -> PrayerTimings {
    PrayerTimings {
        fajr: apply_offset(&raw.fajr, offsets.fajr),
        dhuhr: apply_offset(&raw.dhuhr, offsets.dhuhr),
        asr: apply_offset(&raw.asr, offsets.asr),
        maghrib: apply_offset(&raw.maghrib, offsets.maghrib),
        isha: apply_offset(&raw.isha, offsets.isha),
    }
}

pub fn compute_next_prayer(
    timings: &PrayerTimings,
    now_seconds_of_day: i64,
) -> Option<(PrayerName, String, i64)> {
    if !timings.is_complete() {
        return None;
    }
    for name in PrayerName::ALL {
        let clock = timings.get(name);
        if let Some(mins) = parse_hhmm(clock) {
            let target_sec = i64::from(mins) * 60;
            if target_sec > now_seconds_of_day {
                return Some((name, clock.to_string(), target_sec - now_seconds_of_day));
            }
        }
    }
    // После Иша — следующий намаз Фаджр следующего дня.
    let fajr_mins = parse_hhmm(&timings.fajr)?;
    let remaining = 24 * 3600 - now_seconds_of_day + i64::from(fajr_mins) * 60;
    Some((PrayerName::Fajr, timings.fajr.clone(), remaining))
}

fn is_prayer_enabled(prefs: &PrayerPrefs, name: PrayerName) -> bool {
    match name {
        PrayerName::Fajr => prefs.enabled_prayers.fajr,
        PrayerName::Dhuhr => prefs.enabled_prayers.dhuhr,
        PrayerName::Asr => prefs.enabled_prayers.asr,
        PrayerName::Maghrib => prefs.enabled_prayers.maghrib,
        PrayerName::Isha => prefs.enabled_prayers.isha,
    }
}

struct FetchedSchedule {
    place: String,
    timezone: String,
    hijri_date: String,
    sunrise: String,
    timings: PrayerTimings,
}

fn geocode_city(client: &reqwest::blocking::Client, city: &str) -> Result<(f64, f64, String, String), String> {
    let geo: Value = client
        .get("https://geocoding-api.open-meteo.com/v1/search")
        .query(&[("name", city), ("count", "1"), ("language", "ru")])
        .send()
        .map_err(|_| "Геокодер не ответил".to_string())?
        .json()
        .map_err(|_| "Геокодер вернул некорректный JSON".to_string())?;
    let Some(place) = geo.get("results").and_then(|item| item.get(0)) else {
        return Err("Город не найден".into());
    };
    let lat = place
        .get("latitude")
        .and_then(|item| item.as_f64())
        .ok_or("Нет широты")?;
    let lon = place
        .get("longitude")
        .and_then(|item| item.as_f64())
        .ok_or("Нет долготы")?;
    let name = place
        .get("name")
        .and_then(|item| item.as_str())
        .unwrap_or(city)
        .to_string();
    let timezone = place
        .get("timezone")
        .and_then(|item| item.as_str())
        .unwrap_or("")
        .to_string();
    Ok((lat, lon, name, timezone))
}

fn extract_hhmm(timings: &Value, key: &str) -> Result<String, String> {
    let raw = timings
        .get(key)
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("Нет времени {key}"))?;
    let mins = parse_hhmm(raw).ok_or_else(|| format!("Неверный формат {key}"))?;
    Ok(format_minutes(mins))
}

fn format_hijri(data: &Value) -> String {
    let Some(hijri) = data.get("date").and_then(|d| d.get("hijri")) else {
        return String::new();
    };
    let day = hijri.get("day").and_then(|v| v.as_str()).unwrap_or("");
    let month = hijri
        .get("month")
        .and_then(|m| m.get("en"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let year = hijri.get("year").and_then(|v| v.as_str()).unwrap_or("");
    if day.is_empty() || month.is_empty() || year.is_empty() {
        return String::new();
    }
    format!("{day} {month} {year}")
}

fn fetch_schedule(prefs: &PrayerPrefs) -> Result<FetchedSchedule, String> {
    let client = http_client()?;
    let (lat, lon, place, timezone) = if prefs.geo_mode == "coords" {
        let lat = prefs.lat.ok_or("Укажите широту (lat)")?;
        let lon = prefs.lon.ok_or("Укажите долготу (lon)")?;
        let label = if !prefs.city.trim().is_empty() {
            prefs.city.trim().to_string()
        } else {
            format!("{lat:.2}, {lon:.2}")
        };
        (lat, lon, label, prefs.timezone.clone())
    } else {
        let city = prefs.city.trim();
        if city.is_empty() {
            return Err("Укажите город".into());
        }
        geocode_city(&client, city)?
    };

    let lat_s = lat.to_string();
    let lon_s = lon.to_string();
    let method_s = prefs.method.min(23).to_string();
    let school_s = prefs.school.min(1).to_string();
    let mut pairs = vec![
        ("latitude", lat_s.as_str()),
        ("longitude", lon_s.as_str()),
        ("method", method_s.as_str()),
        ("school", school_s.as_str()),
    ];
    if timezone.contains('/') {
        pairs.push(("timezonestring", timezone.as_str()));
    }

    let body: Value = client
        .get("https://api.aladhan.com/v1/timings")
        .query(&pairs)
        .send()
        .map_err(|_| "Сервис времени намаза не ответил".to_string())?
        .json()
        .map_err(|_| "Некорректный ответ сервиса намаза".to_string())?;
    let data = body.get("data").ok_or("Нет данных ответа")?;
    let timings = data.get("timings").ok_or("Нет расписания timings")?;

    Ok(FetchedSchedule {
        place,
        timezone,
        hijri_date: format_hijri(data),
        sunrise: extract_hhmm(timings, "Sunrise").unwrap_or_default(),
        timings: PrayerTimings {
            fajr: extract_hhmm(timings, "Fajr")?,
            dhuhr: extract_hhmm(timings, "Dhuhr")?,
            asr: extract_hhmm(timings, "Asr")?,
            maghrib: extract_hhmm(timings, "Maghrib")?,
            isha: extract_hhmm(timings, "Isha")?,
        },
    })
}

fn read_prefs(app: &AppHandle) -> PrayerPrefs {
    app.try_state::<AppState>()
        .map(|state| guard(&state.prefs).prayer.clone().clamped())
        .unwrap_or_default()
}

fn feature_enabled(app: &AppHandle) -> bool {
    app.try_state::<AppState>()
        .map(|state| guard(&state.prefs).is_active("prayer"))
        .unwrap_or(false)
}

fn build_status(cache: &CachedSchedule, prefs: &PrayerPrefs, now: LocalDateTime) -> PrayerStatus {
    let timings = apply_offsets(&cache.raw_timings, &prefs.offsets);
    let next = compute_next_prayer(&timings, now.seconds_of_day());
    let (next_prayer, next_time, remaining_seconds) = match next {
        Some((name, time, rem)) => (Some(name), time, rem),
        None => (None, String::new(), 0),
    };
    PrayerStatus {
        date_key: if cache.date_key.is_empty() {
            now.date_key()
        } else {
            cache.date_key.clone()
        },
        place: if cache.place.is_empty() {
            prefs.city.clone()
        } else {
            cache.place.clone()
        },
        timezone: if cache.timezone.is_empty() {
            prefs.timezone.clone()
        } else {
            cache.timezone.clone()
        },
        hijri_date: cache.hijri_date.clone(),
        sunrise: cache.sunrise.clone(),
        timings,
        next_prayer,
        next_time,
        remaining_seconds,
        error: cache.error.clone(),
        show_in_toolbar: prefs.show_in_toolbar,
        toolbar_show_countdown: prefs.toolbar_show_countdown,
    }
}

fn refresh_internal(app: &AppHandle, force: bool) -> PrayerStatus {
    let now = LocalDateTime::now();
    let date_key = now.date_key();
    let prefs = read_prefs(app);
    let target_key = FetchKey::from_prefs(&date_key, &prefs);
    let prayer_state = app.state::<PrayerState>();

    let needs_fetch = {
        let cache = guard(&prayer_state.cache);
        force || cache.fetch_key.as_ref() != Some(&target_key) || !cache.raw_timings.is_complete()
    };

    if needs_fetch {
        match fetch_schedule(&prefs) {
            Ok(fetched) => {
                let mut cache = guard(&prayer_state.cache);
                cache.date_key = date_key;
                cache.place = fetched.place;
                cache.timezone = fetched.timezone;
                cache.hijri_date = fetched.hijri_date;
                cache.sunrise = fetched.sunrise;
                cache.raw_timings = fetched.timings;
                cache.error = None;
                cache.fetch_key = Some(target_key);
            }
            Err(err) => {
                let mut cache = guard(&prayer_state.cache);
                cache.error = Some(err);
                cache.fetch_key = Some(target_key);
            }
        }
    }

    let cache = guard(&prayer_state.cache);
    let status = build_status(&cache, &prefs, now);
    let _ = app.emit(PRAYER_STATUS_EVENT, &status);
    status
}

fn check_notifications(app: &AppHandle, status: &PrayerStatus, prefs: &PrayerPrefs, now: LocalDateTime) {
    if !feature_enabled(app) || !status.timings.is_complete() {
        return;
    }
    let prayer_state = app.state::<PrayerState>();
    let mut notified = guard(&prayer_state.notified);
    let today = now.date_key();
    // Очищаем отметки прошлых дней.
    notified.retain(|(date, _, _)| date == &today);

    let now_min = (now.hour as i32) * 60 + (now.minute as i32);
    let remind_min = i32::from(prefs.remind_before_min);

    for name in PrayerName::ALL {
        if !is_prayer_enabled(prefs, name) {
            continue;
        }
        let clock = status.timings.get(name);
        let Some(prayer_min) = parse_hhmm(clock) else {
            continue;
        };

        if remind_min > 0 && now_min == prayer_min - remind_min {
            let key = (today.clone(), name.key(), "pre");
            if notified.insert(key) {
                let title = format!("Скоро {} ({})", name.label(), clock);
                let body = format!(
                    "Через {} мин · {}",
                    remind_min,
                    if status.place.is_empty() {
                        "Время намаза".to_string()
                    } else {
                        status.place.clone()
                    }
                );
                let req = NoticeRequest::warn(title, body)
                    .with_source("Намаз")
                    .with_priority(prefs.priority_notify);
                notify::show(app, req);
            }
        }

        if prefs.notify_on_time && now_min == prayer_min {
            let key = (today.clone(), name.key(), "on_time");
            if notified.insert(key) {
                let title = format!("Время намаза: {}", name.label());
                let body = format!(
                    "{}{}",
                    clock,
                    if status.place.is_empty() {
                        String::new()
                    } else {
                        format!(" · {}", status.place)
                    }
                );
                let req = NoticeRequest::info(title, body)
                    .with_source("Намаз")
                    .with_priority(prefs.priority_notify);
                notify::show(app, req);
            }
        }
    }
}

pub fn spawn(app: AppHandle) {
    thread::Builder::new()
        .name("lumen-prayer".into())
        .spawn(move || {
            let mut last_fetch = Instant::now() - Duration::from_secs(600);
            let mut last_emit = Instant::now() - Duration::from_secs(60);
            loop {
                if feature_enabled(&app) {
                    let prefs = read_prefs(&app);
                    let now = LocalDateTime::now();
                    let need_retry = {
                        let state = app.state::<PrayerState>();
                        let cache = guard(&state.cache);
                        cache.error.is_some()
                            || cache.date_key != now.date_key()
                            || cache.fetch_key.as_ref() != Some(&FetchKey::from_prefs(&now.date_key(), &prefs))
                    };
                    if need_retry && last_fetch.elapsed() >= Duration::from_secs(45) {
                        last_fetch = Instant::now();
                        let status = refresh_internal(&app, false);
                        check_notifications(&app, &status, &prefs, now);
                        last_emit = Instant::now();
                    } else if last_emit.elapsed() >= Duration::from_secs(15) {
                        let state = app.state::<PrayerState>();
                        let cache = guard(&state.cache);
                        let status = build_status(&cache, &prefs, now);
                        let _ = app.emit(PRAYER_STATUS_EVENT, &status);
                        drop(cache);
                        check_notifications(&app, &status, &prefs, now);
                        last_emit = Instant::now();
                    }
                }
                thread::sleep(Duration::from_secs(5));
            }
        })
        .ok();
}

pub fn cached_status(app: &AppHandle) -> Option<PrayerStatus> {
    let prefs = read_prefs(app);
    let state = app.try_state::<PrayerState>()?;
    let cache = guard(&state.cache);
    if !cache.raw_timings.is_complete() {
        return None;
    }
    Some(build_status(&cache, &prefs, LocalDateTime::now()))
}

#[tauri::command]
pub async fn prayer_status(app: AppHandle) -> Result<PrayerStatus, String> {
    tauri::async_runtime::spawn_blocking(move || refresh_internal(&app, false))
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn prayer_refresh(app: AppHandle) -> Result<PrayerStatus, String> {
    tauri::async_runtime::spawn_blocking(move || refresh_internal(&app, true))
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub fn prayer_prefs(app: AppHandle) -> Result<PrayerPrefs, String> {
    Ok(read_prefs(&app))
}

#[tauri::command]
pub fn set_prayer_prefs(app: AppHandle, prefs: PrayerPrefs) -> Result<PrayerStatus, String> {
    let clamped = prefs.clamped();
    let (next_prefs, root) = {
        let state = app.state::<AppState>();
        let mut guard_prefs = guard(&state.prefs);
        guard_prefs.prayer = clamped.clone();
        (guard_prefs.clone(), state.root.clone())
    };
    write_prefs(&root, &next_prefs)?;
    let _ = app.emit(PRAYER_PREFS_EVENT, &clamped);

    let now = LocalDateTime::now();
    let target_key = FetchKey::from_prefs(&now.date_key(), &clamped);
    let prayer_state = app.state::<PrayerState>();
    let (status, needs_fetch) = {
        let mut cache = guard(&prayer_state.cache);
        let changed = cache.fetch_key.as_ref() != Some(&target_key);
        if changed {
            cache.timezone.clear();
            cache.place = if clamped.geo_mode == "coords" {
                match (clamped.lat, clamped.lon) {
                    (Some(lat), Some(lon)) => format!("{lat:.2}, {lon:.2}"),
                    _ => clamped.city.clone(),
                }
            } else {
                clamped.city.clone()
            };
        }
        (build_status(&cache, &clamped, now), changed)
    };
    let _ = app.emit(PRAYER_STATUS_EVENT, &status);

    if needs_fetch {
        let handle = app.clone();
        thread::Builder::new()
            .name("lumen-prayer-refresh".into())
            .spawn(move || {
                refresh_internal(&handle, true);
            })
            .ok();
    }

    Ok(status)
}

#[tauri::command]
pub async fn prayer_detect_geo() -> Result<DetectedGeo, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let client = http_client()?;
        let body: Value = client
            .get("https://ipwho.is/")
            .send()
            .map_err(|_| "Сервис геолокации не ответил".to_string())?
            .json()
            .map_err(|_| "Некорректный ответ геолокации".to_string())?;
        if body.get("success").and_then(|v| v.as_bool()) == Some(false) {
            return Err("Не удалось определить местоположение".into());
        }
        let city = body
            .get("city")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let lat = body
            .get("latitude")
            .and_then(|v| v.as_f64())
            .ok_or("Нет широты")?;
        let lon = body
            .get("longitude")
            .and_then(|v| v.as_f64())
            .ok_or("Нет долготы")?;
        let timezone = body
            .get("timezone")
            .and_then(|tz| tz.get("id"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        Ok(DetectedGeo {
            city,
            lat,
            lon,
            timezone,
        })
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn prayer_test_notify(app: AppHandle) -> Result<(), String> {
    let prefs = read_prefs(&app);
    let req = NoticeRequest::info("Скоро Аср (14:37)", "Тестовое приоритетное уведомление о намазе")
        .with_source("Намаз")
        .with_priority(prefs.priority_notify);
    notify::show(&app, req);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_timings() -> PrayerTimings {
        PrayerTimings {
            fajr: "05:26".into(),
            dhuhr: "11:37".into(),
            asr: "14:37".into(),
            maghrib: "16:19".into(),
            isha: "17:42".into(),
        }
    }

    #[test]
    fn computes_next_prayer_during_day_and_after_isha() {
        let t = sample_timings();
        let at_noon = 12 * 3600;
        let next = compute_next_prayer(&t, at_noon).expect("next prayer");
        assert_eq!(next.0, PrayerName::Asr);
        assert_eq!(next.1, "14:37");
        assert_eq!(next.2, 2 * 3600 + 37 * 60);

        let after_isha = 22 * 3600;
        let next_fajr = compute_next_prayer(&t, after_isha).expect("next fajr");
        assert_eq!(next_fajr.0, PrayerName::Fajr);
        assert_eq!(next_fajr.1, "05:26");
        assert_eq!(next_fajr.2, 2 * 3600 + 5 * 3600 + 26 * 60);
    }

    #[test]
    fn applies_positive_and_negative_minute_offsets() {
        let t = sample_timings();
        let offsets = PrayerOffsetsMap {
            fajr: -10,
            dhuhr: 5,
            asr: 0,
            maghrib: 2,
            isha: -15,
        };
        let adjusted = apply_offsets(&t, &offsets);
        assert_eq!(adjusted.fajr, "05:16");
        assert_eq!(adjusted.dhuhr, "11:42");
        assert_eq!(adjusted.asr, "14:37");
        assert_eq!(adjusted.maghrib, "16:21");
        assert_eq!(adjusted.isha, "17:27");
    }
}

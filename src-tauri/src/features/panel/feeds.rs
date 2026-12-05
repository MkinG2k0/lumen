use serde_json::Value;

use crate::core::models::PanelLive;

#[derive(Debug)]
pub struct WeatherHit {
    pub temp: Option<f32>,
    pub condition: String,
    pub place: String,
    pub humidity: Option<u8>,
    pub feels: Option<f32>,
    pub wind: Option<f32>,
    pub uv: Option<f32>,
}

fn condition_text(code: i64) -> &'static str {
    match code {
        0 | 1 => "ясно",
        2 => "облачно",
        3 => "пасмурно",
        45 | 48 => "туман",
        51..=67 => "дождь",
        71..=77 | 85 | 86 => "снег",
        80..=82 => "ливень",
        95..=99 => "гроза",
        _ => "погода",
    }
}

struct Geo {
    lat: f64,
    lon: f64,
    name: String,
    timezone: String,
}

fn http_client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(8))
        .user_agent("lumen-panel")
        .build()
        .map_err(|err| err.to_string())
}

fn locate(client: &reqwest::blocking::Client, city: &str, lang: &str) -> Result<Geo, String> {
    let geo: Value = client
        .get("https://geocoding-api.open-meteo.com/v1/search")
        .query(&[("name", city), ("count", "1"), ("language", lang)])
        .send()
        .map_err(|_| "Геокодер не ответил".to_string())?
        .json()
        .map_err(|_| "Геокодер ответил не json".to_string())?;
    let Some(place) = geo.get("results").and_then(|item| item.get(0)) else {
        return Err("город не найден".into());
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
    Ok(Geo {
        lat,
        lon,
        name,
        timezone,
    })
}

fn hhmm(value: &str) -> Option<String> {
    let head = value.trim().get(..5)?;
    let bytes = head.as_bytes();
    if bytes.len() == 5
        && bytes[2] == b':'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, byte)| i == 2 || byte.is_ascii_digit())
    {
        Some(head.to_string())
    } else {
        None
    }
}

pub(crate) fn prayer_line(timings: &Value) -> Option<String> {
    let keys = ["Fajr", "Dhuhr", "Asr", "Maghrib", "Isha"];
    let mut parts = Vec::with_capacity(5);
    for key in keys {
        parts.push(hhmm(timings.get(key)?.as_str()?)?);
    }
    Some(parts.join(","))
}

pub fn fetch_weather(city: &str, weather_lang: &str) -> Result<WeatherHit, String> {
    let city = city.trim();
    if city.is_empty() {
        return Ok(WeatherHit {
            temp: None,
            condition: String::new(),
            place: String::new(),
            humidity: None,
            feels: None,
            wind: None,
            uv: None,
        });
    }
    let lang = if weather_lang.trim().is_empty() {
        "ru"
    } else {
        weather_lang.trim()
    };
    let client = http_client()?;
    let geo = match locate(&client, city, lang) {
        Ok(geo) => geo,
        Err(err) if err == "город не найден" => {
            return Ok(WeatherHit {
                temp: None,
                condition: "город не найден".into(),
                place: city.into(),
                humidity: None,
                feels: None,
                wind: None,
                uv: None,
            });
        }
        Err(err) => return Err(err),
    };
    let lat_s = geo.lat.to_string();
    let lon_s = geo.lon.to_string();
    let name = geo.name;
    let forecast: Value = client
        .get("https://api.open-meteo.com/v1/forecast")
        .query(&[
            ("latitude", lat_s.as_str()),
            ("longitude", lon_s.as_str()),
            (
                "current",
                "temperature_2m,relative_humidity_2m,weather_code,apparent_temperature,wind_speed_10m,uv_index",
            ),
            ("timezone", "auto"),
        ])
        .send()
        .map_err(|_| "Погода не ответила".to_string())?
        .json()
        .map_err(|_| "Погода ответила не json".to_string())?;
    let current = forecast.get("current").ok_or("В погоде нет current")?;
    let temp = current
        .get("temperature_2m")
        .and_then(|item| item.as_f64())
        .map(|item| item as f32);
    let code = current
        .get("weather_code")
        .and_then(|item| item.as_i64())
        .unwrap_or(-1);
    let humidity = current
        .get("relative_humidity_2m")
        .and_then(|item| item.as_f64())
        .map(|item| item.round().clamp(0.0, 100.0) as u8);
    let feels = current
        .get("apparent_temperature")
        .and_then(|item| item.as_f64())
        .map(|item| item as f32);
    let wind = current
        .get("wind_speed_10m")
        .and_then(|item| item.as_f64())
        .map(|item| item as f32);
    let uv = current
        .get("uv_index")
        .and_then(|item| item.as_f64())
        .map(|item| item as f32);
    Ok(WeatherHit {
        temp,
        condition: condition_text(code).into(),
        place: name,
        humidity,
        feels,
        wind,
        uv,
    })
}

/// Пять намазов по координатам города (Aladhan).
pub fn fetch_prayer(
    city: &str,
    weather_lang: &str,
    method: u8,
    school: u8,
) -> Result<String, String> {
    let city = city.trim();
    if city.is_empty() {
        return Ok(String::new());
    }
    let lang = if weather_lang.trim().is_empty() {
        "ru"
    } else {
        weather_lang.trim()
    };
    let client = http_client()?;
    let geo = locate(&client, city, lang)?;
    let lat = geo.lat.to_string();
    let lon = geo.lon.to_string();
    let method_s = method.min(23).to_string();
    let school_s = school.min(1).to_string();
    let mut pairs = vec![
        ("latitude", lat.as_str()),
        ("longitude", lon.as_str()),
        ("method", method_s.as_str()),
        ("school", school_s.as_str()),
    ];
    if geo.timezone.contains('/') {
        pairs.push(("timezonestring", geo.timezone.as_str()));
    }
    let body: Value = client
        .get("https://api.aladhan.com/v1/timings")
        .query(&pairs)
        .send()
        .map_err(|_| "Времена намаза не ответили".to_string())?
        .json()
        .map_err(|_| "Времена намаза не json".to_string())?;
    let timings = body
        .get("data")
        .and_then(|item| item.get("timings"))
        .ok_or("Нет timings")?;
    prayer_line(timings).ok_or_else(|| "Нет пяти времён".into())
}

pub fn apply_weather(live: &mut PanelLive, hit: WeatherHit) {
    live.temp = hit.temp;
    live.condition = hit.condition;
    live.place = hit.place;
    live.humidity = hit.humidity;
    live.feels = hit.feels;
    live.wind = hit.wind;
    live.uv = hit.uv;
}

pub fn apply_prayer(live: &mut PanelLive, times: String) {
    live.prayer = times;
}

#[cfg(test)]
mod tests {
    use super::{fetch_prayer, fetch_weather, prayer_line};

    #[test]
    fn prayer_line_keeps_five_clocks() {
        let value = serde_json::json!({
            "Fajr": "05:26",
            "Dhuhr": "11:37",
            "Asr": "14:37",
            "Maghrib": "16:19",
            "Isha": "17:42 (MSK)"
        });
        assert_eq!(
            prayer_line(&value).as_deref(),
            Some("05:26,11:37,14:37,16:19,17:42")
        );
    }

    #[test]
    fn empty_city_skips_fetch_cleanly() {
        let weather = fetch_weather("   ", "ru").expect("empty city weather");
        assert!(weather.place.is_empty());
        assert!(weather.temp.is_none());
        let prayer = fetch_prayer("", "ru", 14, 1).expect("empty city prayer");
        assert!(prayer.is_empty());
    }
}

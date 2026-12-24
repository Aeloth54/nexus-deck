//! Weather from Open-Meteo, which asks for no registration. It starts only if a page has a city:
//! only the name of the city goes out.

use crate::Shared;
use nexus_text::tr;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::sleep;

const EVERY: Duration = Duration::from_secs(15 * 60);
const RETRY: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Weather {
    pub temperature: i32,
    pub min: Option<i32>,
    pub max: Option<i32>,
    pub text: &'static str,
    pub icon: &'static str,
}

pub async fn run(shared: Arc<Shared>) {
    let mut needs = shared.needs.subscribe();
    let mut places: BTreeMap<String, (f64, f64)> = BTreeMap::new();
    loop {
        let cities = needs.borrow_and_update().cities.clone();
        let mut found = BTreeMap::new();
        let mut missing = false;
        for city in &cities {
            match read(&shared, city, &mut places).await {
                Some(weather) => drop(found.insert(city.clone(), weather)),
                None => {
                    missing = true;
                    tracing::warn!("weather not available for {city}");
                    if let Some(old) = shared.state.borrow().weather.get(city) {
                        found.insert(city.clone(), old.clone());
                    }
                }
            }
        }
        shared.state.send_if_modified(|s| {
            let different = s.weather != found;
            if different {
                s.weather = found;
            }
            different
        });
        let wait = if missing { RETRY } else { EVERY };
        // Other changes to the configuration must not repeat the requests.
        let changed = async {
            loop {
                if needs.changed().await.is_err() {
                    std::future::pending::<()>().await;
                }
                if needs.borrow_and_update().cities != cities {
                    break;
                }
            }
        };
        if cities.is_empty() {
            changed.await;
        } else {
            tokio::select! { () = changed => {}, () = sleep(wait) => {} }
        }
    }
}

async fn read(
    shared: &Shared,
    city: &str,
    places: &mut BTreeMap<String, (f64, f64)>,
) -> Option<Weather> {
    let get = async |url: &str, query: &[(&str, String)]| -> Option<Value> {
        let sent = shared.http.get(url).query(query).send().await.ok()?;
        sent.error_for_status().ok()?.json().await.ok()
    };
    let (lat, lon) = match places.get(city) {
        Some(known) => *known,
        None => {
            let query = [
                ("name", city.to_owned()),
                ("count", "1".into()),
                ("language", nexus_text::language().into()),
            ];
            let answer = get(&shared.services.geocoding, &query).await?;
            let place = answer["results"].get(0)?;
            let found = (place["latitude"].as_f64()?, place["longitude"].as_f64()?);
            places.insert(city.to_owned(), found);
            found
        }
    };
    let query = [
        ("latitude", lat.to_string()),
        ("longitude", lon.to_string()),
        ("current", "temperature_2m,weather_code,is_day".into()),
        ("daily", "temperature_2m_max,temperature_2m_min".into()),
        ("forecast_days", "1".into()),
        ("timezone", "auto".into()),
    ];
    let answer = get(&shared.services.forecast, &query).await?;
    let round = |v: &Value| v.as_f64().map(|v| v.round() as i32);
    let current = &answer["current"];
    let (text, icon) = describe(current["weather_code"].as_u64()?, current["is_day"] == 1);
    Some(Weather {
        temperature: round(&current["temperature_2m"])?,
        min: round(&answer["daily"]["temperature_2m_min"][0]),
        max: round(&answer["daily"]["temperature_2m_max"][0]),
        text,
        icon,
    })
}

/// WMO codes.
fn describe(code: u64, day: bool) -> (&'static str, &'static str) {
    match code {
        0 => (
            tr!("Clear"),
            if day {
                "fa-solid fa-sun"
            } else {
                "fa-solid fa-moon"
            },
        ),
        1 | 2 => (
            tr!("Partly cloudy"),
            if day {
                "fa-solid fa-cloud-sun"
            } else {
                "fa-solid fa-cloud-moon"
            },
        ),
        3 => (tr!("Cloudy"), "fa-solid fa-cloud"),
        45 | 48 => (tr!("Fog"), "fa-solid fa-smog"),
        51..=57 => (tr!("Drizzle"), "fa-solid fa-cloud-rain"),
        61..=67 => (tr!("Rain"), "fa-solid fa-cloud-rain"),
        71..=77 | 85 | 86 => (tr!("Snow"), "fa-solid fa-snowflake"),
        80..=82 => (tr!("Showers"), "fa-solid fa-cloud-showers-heavy"),
        95..=99 => (tr!("Thunderstorm"), "fa-solid fa-cloud-bolt"),
        _ => (tr!("Variable"), "fa-solid fa-cloud"),
    }
}

use crate::{exchange_dir, unix_now};
use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const GAMES: [&str; 2] = ["poe1", "poe2"];

pub fn base_currency(game: &str) -> (&'static str, &'static str) {
    if game == "poe2" {
        ("exalted", "ex")
    } else {
        ("chaos", "c")
    }
}

pub fn number(value: f64) -> String {
    let precision = if value >= 100.0 {
        0
    } else if value >= 10.0 {
        1
    } else if value >= 1.0 {
        2
    } else if value > 0.0 && value < 0.01 {
        // Keep small fractions of a Divine meaningful at high exchange rates.
        (1.0 - value.log10().floor()).min(10.0) as usize
    } else {
        3
    };
    let output = format!("{value:.precision$}");
    if precision == 0 {
        output
    } else {
        output
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    }
}

pub fn conversion(
    game: &str,
    rates: &HashMap<String, f64>,
    amount: f64,
    currency: &str,
) -> Option<String> {
    let (base, unit) = base_currency(game);
    let value = amount * rates.get(currency)?;
    let divine = *rates.get("divine")?;
    if !value.is_finite() || value <= 0.0 || divine <= 0.0 {
        return None;
    }
    Some(if currency == "divine" {
        format!("{}{unit}", number(value))
    } else if currency == base {
        format!("{}d", number(value / divine))
    } else {
        format!("{}{unit} / {}d", number(value), number(value / divine))
    })
}

#[derive(Clone, Debug)]
pub struct RateSnapshot {
    pub hour: u64,
    pub default_league: String,
    pub by_league: HashMap<String, HashMap<String, f64>>,
}

pub struct RateState {
    pub snapshot: Option<RateSnapshot>,
    pub next_refresh: Instant,
    pub fetching: bool,
}

// Keep the existing PoE1 cache in place. League names and timestamps can overlap.
fn directory(game: &str) -> PathBuf {
    if game == "poe2" {
        exchange_dir().join("poe2")
    } else {
        exchange_dir()
    }
}

impl RateState {
    pub fn load(game: &str, retention: u64) -> Self {
        let snapshot = if retention == 0 {
            None
        } else {
            load_latest_snapshot(game)
        };
        let last = fs::read(directory(game).join("last_attempt.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<u64>(&bytes).ok())
            .or_else(|| {
                fs::metadata(snapshot_path(game, snapshot.as_ref()?.hour))
                    .ok()?
                    .modified()
                    .ok()?
                    .duration_since(UNIX_EPOCH)
                    .ok()
                    .map(|t| t.as_secs())
            });
        // A failed fetch or disabled retention can leave only the attempt marker.
        let interval: u64 = if snapshot.is_some() { 3600 } else { 60 };
        let delay = last
            .map(|t| interval.saturating_sub(unix_now().saturating_sub(t)))
            .unwrap_or(0);
        Self {
            snapshot,
            next_refresh: Instant::now() + Duration::from_secs(delay),
            fetching: false,
        }
    }

    pub fn begin(&mut self, game: &str) {
        self.fetching = true;
        self.next_refresh = Instant::now() + Duration::from_secs(3600);
        if fs::create_dir_all(directory(game)).is_ok() {
            let _ = fs::write(
                directory(game).join("last_attempt.json"),
                unix_now().to_string(),
            );
        }
    }
}

fn snapshot_path(game: &str, hour: u64) -> PathBuf {
    directory(game).join(format!("{hour}.json"))
}

pub fn prune_snapshots(hours: u64) -> (usize, u64) {
    // Snapshot filenames are the start of the completed exchange hour.
    let cutoff = (unix_now() / 3600).saturating_sub(hours) * 3600;
    let mut count = 0;
    let mut bytes = 0;
    for game in GAMES {
        if let Ok(entries) = fs::read_dir(directory(game)) {
            for entry in entries.flatten() {
                let path = entry.path();
                let Some(hour) = path
                    .file_stem()
                    .and_then(|v| v.to_str())
                    .and_then(|v| v.parse::<u64>().ok())
                else {
                    continue;
                };
                if path.extension().and_then(|v| v.to_str()) != Some("json") {
                    continue;
                }
                if hours == 0 || hour < cutoff {
                    let _ = fs::remove_file(path);
                    continue;
                }
                if let Ok(metadata) = entry.metadata() {
                    count += 1;
                    bytes += metadata.len();
                }
            }
        }
    }
    (count, bytes)
}

pub fn save_snapshot(game: &str, snapshot: &RateSnapshot) {
    if fs::create_dir_all(directory(game)).is_err() {
        return;
    }
    let value = serde_json::json!({"hour":snapshot.hour,"default_league":snapshot.default_league,"by_league":snapshot.by_league});
    if let Ok(bytes) = serde_json::to_vec(&value) {
        let _ = fs::write(snapshot_path(game, snapshot.hour), bytes);
    }
}

fn load_latest_snapshot(game: &str) -> Option<RateSnapshot> {
    let mut hours: Vec<u64> = fs::read_dir(directory(game))
        .ok()?
        .flatten()
        .filter_map(|e| e.path().file_stem()?.to_str()?.parse::<u64>().ok())
        .collect();
    hours.sort_unstable();
    for hour in hours.into_iter().rev() {
        let Ok(bytes) = fs::read(snapshot_path(game, hour)) else {
            continue;
        };
        let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            continue;
        };
        let (Some(default_league), Some(rates)) = (
            value.get("default_league").and_then(|v| v.as_str()),
            value.get("by_league"),
        ) else {
            continue;
        };
        if let Ok(by_league) =
            serde_json::from_value::<HashMap<String, HashMap<String, f64>>>(rates.clone())
        {
            return Some(RateSnapshot {
                hour,
                default_league: default_league.into(),
                by_league,
            });
        }
    }
    None
}

fn currency_key(name: &str) -> String {
    let name = name.trim().to_ascii_lowercase();
    name.strip_prefix("orb of ")
        .or_else(|| name.strip_suffix(" orb"))
        .unwrap_or(&name)
        .to_string()
}

pub fn fetch_rates(game: &str) -> Result<RateSnapshot, String> {
    let mut ids: HashMap<String, String> =
        serde_json::from_str(include_str!("../data/currency_ids.json"))
            .map_err(|e| e.to_string())?;
    let poe2 = game == "poe2";
    if poe2 {
        // Item IDs shared with PoE1 are already present in the bundled table.
        for (id, name) in [
            ("CurrencyAddModToRare2", "Greater Exalted Orb"),
            ("CurrencyAddModToRare3", "Perfect Exalted Orb"),
            ("CurrencyRerollRare2", "Greater Chaos Orb"),
            ("CurrencyRerollRare3", "Perfect Chaos Orb"),
            ("CurrencyAddSkillGemSocket3", "Lesser Jeweller's Orb"),
            ("CurrencyAddSkillGemSocket4", "Greater Jeweller's Orb"),
            ("CurrencyAddSkillGemSocket5", "Perfect Jeweller's Orb"),
            ("CurrencyAddEquipmentSocket", "Artificer's Orb"),
            ("CurrencyHinekorasLock", "Hinekora's Lock"),
            ("CurrencyFractureRare", "Fracturing Orb"),
            ("CurrencyUpgradeMagicToRare2", "Greater Regal Orb"),
            ("CurrencyUpgradeToMagic2", "Greater Orb of Transmutation"),
            ("CurrencyAddModToMagic2", "Greater Orb of Augmentation"),
        ] {
            ids.insert(format!("Metadata/Items/Currency/{id}"), name.into());
        }
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs();
    let hour = now / 3600 * 3600;
    let stamp = hour.saturating_sub(3600);
    let realm = if poe2 { "poe2/" } else { "" };
    let url = format!("https://web.poecdn.com/api/currency-exchange/{realm}{stamp}");
    let response = client
        .get(url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    let data: serde_json::Value = response.json().map_err(|e| e.to_string())?;
    let markets = data
        .get("markets")
        .and_then(|v| v.as_array())
        .ok_or("Missing markets")?;
    let base = if poe2 {
        "Metadata/Items/Currency/CurrencyAddModToRare"
    } else {
        "Metadata/Items/Currency/CurrencyRerollRare"
    };
    let mut by_league: HashMap<String, HashMap<String, f64>> = HashMap::new();
    let mut divine_volume: HashMap<String, f64> = HashMap::new();
    let mut fallback: Vec<(String, String, f64)> = Vec::new();
    for market in markets {
        let Some(league) = market.get("league").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(pair) = market.get("market_pair").and_then(|v| v.as_array()) else {
            continue;
        };
        if pair.len() != 2 {
            continue;
        }
        let Some(volumes) = market.get("volume_traded") else {
            continue;
        };
        let (Some(a), Some(b)) = (pair[0].as_str(), pair[1].as_str()) else {
            continue;
        };
        let volume = |id: &str| {
            volumes
                .get(id)
                .and_then(|v| v.as_f64())
                .filter(|v| v.is_finite() && *v > 0.0)
        };
        let (Some(va), Some(vb)) = (volume(a), volume(b)) else {
            continue;
        };
        const DIVINE: &str = "Metadata/Items/Currency/CurrencyModValues";
        if a == base || b == base {
            let (item, units, other) = if a == base { (b, va, vb) } else { (a, vb, va) };
            if let Some(name) = ids.get(item) {
                let rate = units / other;
                if rate.is_finite() && rate > 0.0 {
                    by_league
                        .entry(league.into())
                        .or_default()
                        .insert(currency_key(name), rate);
                    if item == DIVINE {
                        divine_volume.insert(league.into(), units);
                    }
                }
            }
        } else if a == DIVINE || b == DIVINE {
            let (item, divine, other) = if a == DIVINE {
                (b, va, vb)
            } else {
                (a, vb, va)
            };
            if let Some(name) = ids.get(item) {
                fallback.push((league.into(), currency_key(name), divine / other));
            }
        }
    }
    for (league, item, rate) in fallback {
        if let Some(rates) = by_league.get_mut(&league) {
            if let Some(divine) = rates.get("divine").copied() {
                rates.entry(item).or_insert(rate * divine);
            }
        }
    }
    for rates in by_league.values_mut() {
        rates.insert(base_currency(game).0.into(), 1.0);
    }
    let default_league = divine_volume
        .iter()
        .filter(|(name, _)| !matches!(name.as_str(), "Standard" | "Hardcore" | "Ruthless"))
        .max_by(|a, b| a.1.total_cmp(b.1))
        .or_else(|| divine_volume.iter().max_by(|a, b| a.1.total_cmp(b.1)))
        .map(|(name, _)| name.clone());
    let default_league =
        default_league.ok_or_else(|| format!("No divine/{} market", base_currency(game).0))?;
    Ok(RateSnapshot {
        hour: stamp,
        default_league,
        by_league,
    })
}

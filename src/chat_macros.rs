use crate::hotkey::{self, Guard};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use std::{collections::HashSet, fs, io};

#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    message: String,
    hotkey: Option<String>,
    #[serde(skip)]
    sent_at: Option<Instant>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Category {
    name: String,
    rows: Vec<Entry>,
    #[serde(default = "default_prefix")]
    prefix: String,
    #[serde(default)]
    color: Option<String>,
    #[serde(default)]
    price: String,
    #[serde(default = "default_highlight_seconds")]
    highlight_seconds: u32,
}

fn default_highlight_seconds() -> u32 {
    600
}

fn default_prefix() -> String {
    "%".into()
}

// Keep decimal prices exact, including fractions that cannot be represented by a float.
fn divine_price(input: &str) -> Result<String, String> {
    let input = input.trim().replace(',', ".");
    if input.is_empty() {
        return Ok(String::new());
    }
    let (whole, fraction) = input.split_once('.').unwrap_or((&input, ""));
    if (whole.is_empty() && fraction.is_empty())
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return Err("Enter a non-negative price in Divine.".into());
    }
    let whole = whole.trim_start_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    let fraction = fraction.trim_end_matches('0');
    if whole.len() + fraction.len() + usize::from(!fraction.is_empty()) > 16 {
        return Err("Use at most 16 characters for the service price.".into());
    }
    Ok(if fraction.is_empty() {
        whole.into()
    } else {
        format!("{whole}.{fraction}")
    })
}

impl Category {
    fn new(name: String) -> Self {
        Self {
            name,
            rows: vec![],
            prefix: default_prefix(),
            color: None,
            price: String::new(),
            highlight_seconds: default_highlight_seconds(),
        }
    }

    fn clear_expired(&mut self, now: Instant) {
        let duration = Duration::from_secs(self.highlight_seconds.into());
        for row in &mut self.rows {
            if row
                .sent_at
                .is_some_and(|sent| now.duration_since(sent) >= duration)
            {
                row.sent_at = None;
            }
        }
    }

    fn validate_style(&self) -> Result<(), String> {
        if !matches!(self.prefix.as_str(), "%" | "#" | "$" | "&" | "@" | "/" | "") {
            return Err("Choose a valid chat modifier.".into());
        }
        if let Some(color) = &self.color {
            if color.len() != 7
                || !color.starts_with('#')
                || !color[1..].bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err("Choose a valid tab color.".into());
            }
        }
        Ok(())
    }

    // The preview, button and global hotkey all use the same expansion.
    fn expand(&self, message: &str) -> Result<String, String> {
        if message.contains("{$}") && self.price.is_empty() {
            return Err("Set a service price before sending this macro.".into());
        }
        let mut text = String::new();
        if !message.starts_with(&self.prefix) {
            text.push_str(&self.prefix);
        }
        if message.contains("{$}") {
            text.push_str(&message.replace("{$}", &format!("{} Divine", self.price)));
        } else {
            text.push_str(message);
        }
        validate_text(&text, 1024)?;
        Ok(text)
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Config {
    enabled: bool,
    startup: String,
    categories: Vec<Category>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Action {
    Select {
        index: usize,
    },
    Create {
        name: String,
    },
    Rename {
        index: usize,
        name: String,
    },
    Delete {
        index: usize,
    },
    Move {
        index: usize,
        right: bool,
    },
    Style {
        index: usize,
        prefix: String,
        color: Option<String>,
    },
    Price {
        index: usize,
        value: String,
    },
    Highlight {
        index: usize,
        seconds: u32,
    },
    Save {
        index: Option<usize>,
        message: String,
    },
    Remove {
        index: usize,
    },
    Bind {
        index: usize,
        hotkey: Option<String>,
    },
    Enable {
        enabled: bool,
    },
    Startup {
        name: String,
    },
}

pub struct Macros {
    config: Config,
    selected: usize,
    unavailable: Vec<String>,
    load_error: Option<String>,
    pub next_expiry: Option<Instant>,
}

fn validate_text(value: &str, limit: usize) -> Result<(), String> {
    if value.trim().is_empty()
        || value.contains(|c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
    {
        return Err("Enter a non-empty single line.".into());
    }
    if value.chars().count() > limit {
        return Err(format!("Use at most {limit} characters."));
    }
    Ok(())
}

fn reserved(key: &str, travel: &str) -> bool {
    key == travel
        || matches!(key, "Ctrl+V" | "Shift+Alt+T" | "Ctrl+Shift+R" | "F12")
        || cfg!(debug_assertions) && matches!(key, "Ctrl+D" | "Ctrl+Alt+D")
}

impl Config {
    fn read() -> Result<Self, String> {
        let path = crate::data_dir().join("chat-macros.json");
        let bytes = fs::read(path).map_err(|e| e.to_string())?;
        let mut config: Config = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        let mut names = HashSet::new();
        for category in &mut config.categories {
            validate_text(&category.name, 50)?;
            category.validate_style()?;
            category.price = divine_price(&category.price)?;
            if !names.insert(category.name.to_lowercase()) {
                return Err("Duplicate category.".into());
            }
            let mut keys = HashSet::new();
            for row in &mut category.rows {
                validate_text(&row.message, 1024)?;
                if let Some(key) = &mut row.hotkey {
                    *key = hotkey::parse_macro(key).ok_or("Invalid shortcut.")?.label;
                    if !keys.insert(key.clone()) {
                        return Err("Duplicate shortcut.".into());
                    }
                }
            }
        }
        if config.categories.is_empty() {
            return Err("Missing category.".into());
        }
        if !config.categories.iter().any(|c| c.name == config.startup) {
            config.startup = config.categories[0].name.clone();
        }
        Ok(config)
    }

    fn write(&self) -> io::Result<()> {
        let dir = crate::data_dir();
        fs::create_dir_all(&dir)?;
        let tmp = dir.join("chat-macros.json.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, dir.join("chat-macros.json"))
    }

    fn edit(&mut self, selected: &mut usize, action: Action, travel: &str) -> Result<(), String> {
        let index = *selected;
        match action {
            Action::Select { index } if index < self.categories.len() => *selected = index,
            Action::Create { ref name } | Action::Rename { ref name, .. } => {
                let target = match action {
                    Action::Rename { index, .. } => Some(index),
                    _ => None,
                };
                let name = name.trim().to_string();
                validate_text(&name, 50)?;
                if self
                    .categories
                    .iter()
                    .enumerate()
                    .any(|(i, c)| Some(i) != target && c.name.to_lowercase() == name.to_lowercase())
                {
                    return Err("That category already exists.".into());
                }
                if let Some(i) = target {
                    let old = &mut self.categories.get_mut(i).ok_or("Missing category.")?.name;
                    if self.startup == *old {
                        self.startup = name.clone();
                    }
                    *old = name;
                } else {
                    *selected = self.categories.len();
                    self.categories.push(Category::new(name));
                }
            }
            Action::Delete { index }
                if self.categories.len() > 1 && index < self.categories.len() =>
            {
                let old = self.categories.remove(index);
                if index < *selected {
                    *selected -= 1;
                } else if index == *selected {
                    *selected = index.min(self.categories.len() - 1);
                }
                if old.name == self.startup {
                    self.startup = self.categories[*selected].name.clone();
                }
            }
            Action::Move { index, right } if index < self.categories.len() => {
                let next = if right {
                    index + 1
                } else {
                    index.saturating_sub(1)
                };
                if next < self.categories.len() {
                    self.categories.swap(index, next);
                    if *selected == index {
                        *selected = next;
                    } else if *selected == next {
                        *selected = index;
                    }
                }
            }
            Action::Style {
                index,
                prefix,
                color,
            } => {
                let category = self.categories.get_mut(index).ok_or("Missing category.")?;
                category.prefix = prefix;
                category.color = color;
                category.validate_style()?;
            }
            Action::Price { index, value } if index == *selected => {
                self.categories[index].price = divine_price(&value)?;
            }
            Action::Highlight { index, seconds } => {
                let category = self.categories.get_mut(index).ok_or("Missing category.")?;
                let now = Instant::now();
                // Shorter durations apply immediately. Extending one shouldn't revive old sends.
                category.clear_expired(now);
                category.highlight_seconds = seconds;
                category.clear_expired(now);
            }
            Action::Save {
                index: row,
                message,
            } => {
                validate_text(&message, 1024)?;
                let rows = &mut self.categories[index].rows;
                if let Some(i) = row {
                    let row = rows.get_mut(i).ok_or("Missing macro.")?;
                    if row.message != message {
                        row.message = message;
                        row.sent_at = None;
                    }
                } else {
                    rows.push(Entry {
                        message,
                        hotkey: None,
                        sent_at: None,
                    });
                }
            }
            Action::Remove { index: row } if row < self.categories[index].rows.len() => {
                self.categories[index].rows.remove(row);
            }
            Action::Bind { index: row, hotkey } => {
                let rows = &mut self.categories[index].rows;
                let binding = if let Some(value) = hotkey {
                    let key = hotkey::parse_macro(&value)
                        .ok_or("Invalid shortcut.")?
                        .label;
                    if reserved(&key, travel) {
                        return Err(format!("{key} is reserved."));
                    }
                    if rows
                        .iter()
                        .enumerate()
                        .any(|(i, r)| i != row && r.hotkey.as_ref() == Some(&key))
                    {
                        return Err(format!("{key} is already assigned in this category."));
                    }
                    Some(key)
                } else {
                    None
                };
                rows.get_mut(row).ok_or("Missing macro.")?.hotkey = binding;
            }
            Action::Enable { enabled } => self.enabled = enabled,
            Action::Startup { name } if self.categories.iter().any(|c| c.name == name) => {
                self.startup = name
            }
            _ => {
                return Err(
                    "Choose an existing macro or category. Keep at least one category.".into(),
                )
            }
        }
        Ok(())
    }
}

impl Macros {
    pub fn load() -> Self {
        let mut load_error = None;
        let config = Config::read().unwrap_or_else(|err| {
            if crate::data_dir()
                .join("chat-macros.json")
                .try_exists()
                .unwrap_or(true)
            {
                load_error = Some(format!(
                    "Could not load chat-macros.json. File left unchanged. {err}"
                ));
            }
            Config {
                enabled: load_error.is_none(),
                startup: "Default".into(),
                categories: vec![Category::new("Default".into())],
            }
        });
        let selected = config
            .categories
            .iter()
            .position(|c| c.name == config.startup)
            .unwrap_or(0);
        Self {
            config,
            selected,
            unavailable: vec![],
            load_error,
            next_expiry: None,
        }
    }

    pub fn settings(&self) -> Value {
        json!({"enabled":self.config.enabled,"startup":self.config.startup,"error":self.load_error,
            "categories":self.config.categories.iter().map(|c|&c.name).collect::<Vec<_>>()})
    }

    // Only the selected category needs a wake-up. Inactive categories catch up when selected.
    fn highlights(&mut self) -> Value {
        let category = &mut self.config.categories[self.selected];
        category.clear_expired(Instant::now());
        let duration = Duration::from_secs(category.highlight_seconds.into());
        let mut latest = None;
        let mut sent = Vec::new();
        self.next_expiry = None;
        for (index, row) in category.rows.iter().enumerate() {
            if let Some(at) = row.sent_at {
                sent.push(index);
                latest = latest.max(Some((at, index)));
                let deadline = at + duration;
                self.next_expiry = Some(self.next_expiry.map_or(deadline, |old| old.min(deadline)));
            }
        }
        let next = latest.and_then(|(_, last)| {
            let len = category.rows.len();
            (last + 1..len).chain(0..last).find(|&i| {
                let row = &category.rows[i];
                self.config.enabled
                    && row.sent_at.is_none()
                    && category.expand(&row.message).is_ok()
            })
        });
        json!({"sent":sent,"next":next})
    }

    pub fn mark_sent(&mut self, index: usize) {
        if let Some(row) = self.config.categories[self.selected].rows.get_mut(index) {
            row.sent_at = Some(Instant::now());
        }
    }

    pub fn refresh_highlights(&mut self, shell: &wry::WebView) {
        let marks = self.highlights();
        let _ = shell.evaluate_script(&format!("window.setMacroHighlights({marks})"));
    }

    pub fn publish(&mut self, shell: &wry::WebView, error: Option<String>) {
        let mut data = self.settings();
        data["highlights"] = self.highlights();
        data["selected"] = json!(self.selected);
        data["tabs"] = json!(self
            .config
            .categories
            .iter()
            .map(|c| json!({
                "color":c.color, "prefix":c.prefix, "highlight_seconds":c.highlight_seconds
            }))
            .collect::<Vec<_>>());
        let category = &self.config.categories[self.selected];
        data["price"] = json!(category.price);
        data["rows"] = json!(category
            .rows
            .iter()
            .map(|row| json!({
                "message":row.message, "hotkey":row.hotkey,
                "preview":category.expand(&row.message).ok()
            }))
            .collect::<Vec<_>>());
        data["unavailable"] = json!(self.unavailable);
        data["error"] = json!(self.load_error.as_ref().or(error.as_ref()));
        let _ = shell.evaluate_script(&format!("window.setChatMacros({data})"));
    }

    pub fn uses(&self, label: &str) -> bool {
        self.config
            .categories
            .iter()
            .any(|c| c.rows.iter().any(|r| r.hotkey.as_deref() == Some(label)))
    }

    pub fn lookup(&self, key: &str) -> Option<usize> {
        self.config.categories[self.selected]
            .rows
            .iter()
            .position(|r| r.hotkey.as_deref() == Some(key))
    }

    pub fn message(&self, index: usize) -> Result<String, String> {
        if !self.config.enabled {
            return Err("Chat macros are disabled in Options.".into());
        }
        let category = &self.config.categories[self.selected];
        category.expand(&category.rows.get(index).ok_or("Missing macro.")?.message)
    }

    pub fn sync(&mut self, mut guard: Option<&mut Guard>, travel: &str) {
        self.unavailable.clear();
        let rows = &self.config.categories[self.selected].rows;
        let keys = rows
            .iter()
            .filter_map(|r| r.hotkey.as_deref())
            .filter(|_| self.config.enabled);
        if let Some(g) = &mut guard {
            let keep: HashSet<_> = keys.clone().collect();
            g.retain_macros(|label| keep.contains(label) && !reserved(label, travel));
        }
        for label in keys {
            if reserved(label, travel)
                || !guard.as_mut().is_some_and(|g| {
                    g.register_macro(hotkey::parse_macro(label).unwrap())
                        .is_ok()
                })
            {
                self.unavailable.push(label.to_string());
            }
        }
    }

    pub fn change(
        &mut self,
        action: Action,
        mut guard: Option<&mut Guard>,
        travel: &str,
    ) -> Result<(), String> {
        if let Some(error) = &self.load_error {
            return Err(error.clone());
        }
        let mut next = self.config.clone();
        let mut selected = self.selected;
        let persist = !matches!(action, Action::Select { .. });
        let needs_sync = !matches!(
            action,
            Action::Style { .. } | Action::Price { .. } | Action::Highlight { .. }
        );
        let binding = match &action {
            Action::Bind { index, .. } => Some(*index),
            _ => None,
        };
        next.edit(&mut selected, action, travel)?;
        // Acquire the new shortcut before giving up the previous one.
        if let Some(i) = binding.filter(|_| next.enabled) {
            if let Some(key) = next.categories[selected].rows[i].hotkey.as_deref() {
                guard
                    .as_mut()
                    .ok_or("Global shortcuts are unavailable.")?
                    .register_macro(hotkey::parse_macro(key).unwrap())?;
            }
        }
        if persist {
            if let Err(error) = next.write() {
                self.sync(guard, travel);
                return Err(format!("Could not save chat macros. {error}"));
            }
        }
        self.config = next;
        self.selected = selected;
        if needs_sync {
            self.sync(guard, travel);
        }
        Ok(())
    }
}

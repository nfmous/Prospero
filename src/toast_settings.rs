use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct FontStyle {
    pub family: String,
    pub size: u8,
    pub bold: bool,
    pub italic: bool,
}

impl Default for FontStyle {
    fn default() -> Self { Self { family: "Segoe UI".into(), size: 20, bold: false, italic: false } }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ToastSettings {
    pub enabled: bool,
    pub base: FontStyle,
    pub unavailable: Option<FontStyle>,
    pub teleport: Option<FontStyle>,
    pub item_color: String,
    pub action_color: String,
    pub user_color: String,
    pub ping_sound: String,
    pub error_sound: String,
}

impl Default for ToastSettings {
    fn default() -> Self {
        Self { enabled: true, base: FontStyle::default(), unavailable: None, teleport: None,
            item_color: "#f2ce83".into(), action_color: "#e0eef5".into(), user_color: "#83d7c3".into(),
            ping_sound: String::new(), error_sound: String::new() }
    }
}

impl ToastSettings {
    pub fn validate(mut self, sounds: &[String]) -> Self {
        fn font(style: &mut FontStyle) {
            const FAMILIES: [&str; 6] = ["Segoe UI", "Arial", "Tahoma", "Verdana", "Georgia", "Consolas"];
            if !FAMILIES.contains(&style.family.as_str()) { style.family = "Segoe UI".into(); }
            style.size = style.size.clamp(12, 34);
        }
        fn color(value: &mut String, fallback: &str) {
            if value.len() != 7 || !value.starts_with('#') || !value[1..].bytes().all(|byte| byte.is_ascii_hexdigit()) {
                *value = fallback.into();
            }
        }
        font(&mut self.base);
        if let Some(style) = self.unavailable.as_mut() { font(style); }
        if let Some(style) = self.teleport.as_mut() { font(style); }
        color(&mut self.item_color, "#f2ce83");
        color(&mut self.action_color, "#e0eef5");
        color(&mut self.user_color, "#83d7c3");
        if !self.ping_sound.is_empty() && !sounds.contains(&self.ping_sound) { self.ping_sound.clear(); }
        if !self.error_sound.is_empty() && !sounds.contains(&self.error_sound) { self.error_sound.clear(); }
        self
    }

    pub fn is_error(message: &str) -> bool {
        let lower = message.to_ascii_lowercase();
        ["unavailable", "no longer", "failed", "could not", "requires", "no matching", "run a trade", "open a poe", "timed out", "error"].iter().any(|word| lower.contains(word))
    }
}

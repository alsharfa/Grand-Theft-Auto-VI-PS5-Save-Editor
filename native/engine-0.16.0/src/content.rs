//! Editable fields exposed by the story-save editor.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Choice {
    pub value: String,
    pub label: String,
}

impl Choice {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Field {
    pub key: String,
    pub label: String,
    pub detail: String,
    pub value: String,
    #[serde(flatten)]
    pub control: Control,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Control {
    Number { min: i64, max: i64 },
    Choice { options: Vec<Choice> },
    Info,
}

impl Field {
    pub fn number(
        key: impl Into<String>,
        label: impl Into<String>,
        detail: impl Into<String>,
        value: i64,
        min: i64,
        max: i64,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            detail: detail.into(),
            value: value.to_string(),
            control: Control::Number { min, max },
        }
    }
    pub fn choice(
        key: impl Into<String>,
        label: impl Into<String>,
        detail: impl Into<String>,
        value: impl Into<String>,
        options: Vec<Choice>,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            detail: detail.into(),
            value: value.into(),
            control: Control::Choice { options },
        }
    }
    pub fn info(
        key: impl Into<String>,
        label: impl Into<String>,
        detail: impl Into<String>,
        value: impl Into<String>,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            detail: detail.into(),
            value: value.into(),
            control: Control::Info,
        }
    }
    pub fn validate(&self, value: &str) -> Result<(), String> {
        match &self.control {
            Control::Number { min, max } => {
                let number = value
                    .parse::<i64>()
                    .map_err(|_| format!("Enter a whole number for {}.", self.label))?;
                if (*min..=*max).contains(&number) && number.to_string() == value {
                    return Ok(());
                }
                Err(format!(
                    "{} accepts whole numbers from {min} to {max}.",
                    self.label
                ))
            }
            Control::Choice { options } if options.iter().any(|o| o.value == value) => Ok(()),
            Control::Choice { .. } => Err(format!(
                "Choose one of the available options for {}.",
                self.label
            )),
            Control::Info => Err(format!("{} is informational.", self.label)),
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Section {
    pub fields: Vec<Field>,
    pub note: Option<String>,
}
impl Section {
    pub fn from_result(result: Result<Vec<Field>, String>) -> Self {
        match result {
            Ok(fields) => Self { fields, note: None },
            Err(message) => Self {
                fields: Vec::new(),
                note: Some(message),
            },
        }
    }
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub scope: String,
    pub category: String,
    pub key: String,
    pub value: String,
}

pub fn apply(bytes: &[u8], change: &Change) -> Result<Vec<u8>, String> {
    match change.category.as_str() {
        "bank" if matches!(change.key.as_str(), "checking" | "pocket" | "stash") => {
            let target = change
                .value
                .parse::<u64>()
                .map_err(|_| "Enter a whole-dollar bank amount.")?;
            let account = match change.key.as_str() {
                "checking" => crate::bank::Account::Checking,
                "pocket" => crate::bank::Account::Pocket,
                _ => crate::bank::Account::Stash,
            };
            crate::bank::set_balance(bytes, account, target)
        }
        "bank" if change.key == "family-savings" => {
            crate::savings::edit(bytes, &change.key, &change.value)
        }
        "wardrobe" => crate::weapons::wardrobe::edit(bytes, &change.key, &change.value),
        "supplies" => crate::weapons::supplies::edit(bytes, &change.key, &change.value),
        "weapons" => crate::weapons::edit(bytes, &change.key, &change.value),
        "skills" => crate::secrets::skills::edit(bytes, &change.key, &change.value),
        "cars" => crate::vehicles::edit(bytes, &change.key, &change.value),
        "loadout" => crate::weapons::loadout::edit(bytes, &change.key, &change.value),
        "trophies" => crate::secrets::edit_trophies(bytes, &change.key, &change.value),
        "secrets" => crate::secrets::edit(bytes, &change.key, &change.value),
        _ => Err("Unsupported edit.".into()),
    }
}

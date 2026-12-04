use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use crate::error::invalid;
use crate::money::Cents;

/// Environment variable that relocates every file the app reads or writes
/// (database and legacy config). Mostly useful for tests and portable setups.
pub const HOME_ENV: &str = "RENT_RECEIP_HOME";

/// Lessor details and defaults shared by every receipt.
///
/// Stored in the `settings` table. Before 0.2 this lived in a `config.toml`
/// file, which is still read once to import existing installs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub lessor_name: String,
    #[serde(default)]
    pub lessor_address: String,
    #[serde(default)]
    pub property_address: String,
    #[serde(default)]
    pub city: String,
    #[serde(rename = "default_rent_cents")]
    pub default_rent: Cents,
    #[serde(rename = "default_charges_cents", default)]
    pub default_charges: Cents,
    /// ISO code such as `EUR`, or a free label such as `FCFA`.
    #[serde(default = "default_currency")]
    pub currency: String,
    #[serde(default = "default_prefix")]
    pub receipt_prefix: String,
    #[serde(default = "default_next_number")]
    pub next_receipt_number: u64,
}

fn default_currency() -> String {
    "EUR".to_string()
}

/// The pre-0.2 `config.toml`, with amounts in whole currency units.
#[derive(Debug, Deserialize)]
struct LegacyConfig {
    lessor_name: String,
    #[serde(default)]
    lessor_address: String,
    #[serde(default)]
    property_address: String,
    #[serde(default)]
    city: String,
    #[serde(alias = "default_amount")]
    default_rent: u64,
    #[serde(default)]
    default_charges: u64,
    /// 0.1 defaulted to FCFA.
    #[serde(default = "legacy_currency")]
    currency: String,
    #[serde(default = "default_prefix")]
    receipt_prefix: String,
    #[serde(default = "default_next_number")]
    next_receipt_number: u64,
}

fn legacy_currency() -> String {
    "FCFA".to_string()
}

fn default_prefix() -> String {
    "Q".to_string()
}

fn default_next_number() -> u64 {
    1
}

fn project_dirs() -> Result<ProjectDirs> {
    ProjectDirs::from("io", "rent-receip", "rent-receip")
        .context("cannot determine the user directories")
}

fn home_override() -> Option<PathBuf> {
    std::env::var_os(HOME_ENV)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Location of the SQLite database.
pub fn database_path() -> Result<PathBuf> {
    let dir = match home_override() {
        Some(dir) => dir,
        None => project_dirs()?.data_dir().to_path_buf(),
    };
    Ok(dir.join("data.db"))
}

/// Location of the pre-0.2 `config.toml`, only read for the one-time import.
pub fn legacy_config_path() -> Result<PathBuf> {
    let dir = match home_override() {
        Some(dir) => dir,
        None => project_dirs()?.config_dir().to_path_buf(),
    };
    Ok(dir.join("config.toml"))
}

/// Formats a receipt number, e.g. `Q-0007`.
pub fn format_number(prefix: &str, number: u64) -> String {
    format!("{prefix}-{number:04}")
}

impl Settings {
    pub fn format_number(&self, number: u64) -> String {
        format_number(&self.receipt_prefix, number)
    }

    pub fn validate(&self) -> Result<()> {
        if self.lessor_name.trim().is_empty() {
            return Err(invalid("lessor name cannot be empty"));
        }
        if self.receipt_prefix.trim().is_empty() {
            return Err(invalid("receipt prefix cannot be empty"));
        }
        if self.currency.trim().is_empty() {
            return Err(invalid("currency cannot be empty"));
        }
        if self.next_receipt_number == 0 {
            return Err(invalid("next receipt number must be at least 1"));
        }
        Ok(())
    }

    /// Reads a pre-0.2 `config.toml`. Returns `None` when the file is absent.
    pub fn from_legacy_file(path: &Path) -> Result<Option<Self>> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(err) => {
                return Err(err).with_context(|| format!("cannot read {}", path.display()));
            }
        };
        let legacy: LegacyConfig = toml::from_str(&text)
            .with_context(|| format!("invalid config file at {}", path.display()))?;
        let cents = |units: u64| {
            Cents::from_units(units)
                .with_context(|| format!("amount too large in {}", path.display()))
        };
        Ok(Some(Settings {
            lessor_name: legacy.lessor_name,
            lessor_address: legacy.lessor_address,
            property_address: legacy.property_address,
            city: legacy.city,
            default_rent: cents(legacy.default_rent)?,
            default_charges: cents(legacy.default_charges)?,
            currency: legacy.currency,
            receipt_prefix: legacy.receipt_prefix,
            next_receipt_number: legacy.next_receipt_number,
        }))
    }

    /// Asks for every field on stdin. `current` pre-fills the answers, so
    /// re-running `init --force` only requires changing what is different.
    pub fn prompt(current: Option<&Settings>) -> Result<Self> {
        println!("Configuring rent-receip (press Enter to accept a default).\n");

        let lessor_name = prompt_required("Lessor full name", current.map(|s| &*s.lessor_name))?;
        let lessor_address = prompt(
            "Lessor address",
            Some(current.map_or("", |s| &s.lessor_address)),
        )?;
        let property_address = prompt(
            "Rented property address",
            Some(current.map_or("", |s| &s.property_address)),
        )?;
        let city = prompt(
            "City (used on the receipt)",
            Some(current.map_or("", |s| &s.city)),
        )?;

        let currency = prompt(
            "Currency (EUR, or another code)",
            Some(current.map_or("EUR", |s| &s.currency)),
        )?;
        let rent_default = current.map(|s| s.default_rent.to_string());
        let default_rent = prompt_amount(
            "Default monthly rent",
            rent_default.as_deref(),
            "650 or 650,50",
        )?;
        let charges_default = current.map_or("0".to_string(), |s| s.default_charges.to_string());
        let default_charges = prompt_amount(
            "Default monthly charges (0 if none)",
            Some(&charges_default),
            "45,30",
        )?;

        let receipt_prefix = prompt(
            "Receipt number prefix",
            Some(current.map_or("Q", |s| &s.receipt_prefix)),
        )?;

        Ok(Settings {
            lessor_name,
            lessor_address,
            property_address,
            city,
            default_rent,
            default_charges,
            currency,
            receipt_prefix,
            next_receipt_number: current.map_or(1, |s| s.next_receipt_number),
        })
    }
}

fn prompt(label: &str, default: Option<&str>) -> Result<String> {
    match default {
        Some(value) => print!("{label} [{value}]: "),
        None => print!("{label}: "),
    }
    io::stdout().flush().context("cannot flush stdout")?;

    let mut line = String::new();
    let read = io::stdin()
        .read_line(&mut line)
        .context("cannot read from stdin")?;
    if read == 0 {
        bail!("unexpected end of input; `init` needs answers on stdin");
    }

    let value = line.trim();
    if value.is_empty() {
        Ok(default.unwrap_or("").to_string())
    } else {
        Ok(value.to_string())
    }
}

fn prompt_required(label: &str, default: Option<&str>) -> Result<String> {
    loop {
        let value = prompt(label, default)?;
        if !value.is_empty() {
            return Ok(value);
        }
        println!("This field is required.");
    }
}

fn prompt_amount(label: &str, default: Option<&str>, example: &str) -> Result<Cents> {
    loop {
        let raw = prompt(label, default)?;
        match Cents::parse(&raw) {
            Some(value) => return Ok(value),
            None => println!("Please enter an amount, e.g. {example}."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_legacy_config_with_old_field_name() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(
            &path,
            "lessor_name = \"Jean Dupont\"\ndefault_amount = 350000\nnext_receipt_number = 7\n",
        )
        .unwrap();

        let settings = Settings::from_legacy_file(&path).unwrap().unwrap();
        assert_eq!(settings.lessor_name, "Jean Dupont");
        assert_eq!(
            settings.default_rent,
            Cents(35_000_000),
            "units become cents"
        );
        assert_eq!(settings.next_receipt_number, 7);
        assert_eq!(settings.currency, "FCFA", "0.1 defaulted to FCFA");
    }

    #[test]
    fn missing_legacy_config_is_not_an_error() {
        let dir = tempfile::tempdir().unwrap();
        assert!(
            Settings::from_legacy_file(&dir.path().join("config.toml"))
                .unwrap()
                .is_none()
        );
    }
}

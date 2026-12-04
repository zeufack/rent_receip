use std::path::PathBuf;

use clap::{ArgGroup, Args, Parser, Subcommand};
use rent_receip::money::Cents;

#[derive(Debug, Parser)]
#[command(
    name = "rent-receip",
    version,
    about = "Generate rent receipts (quittances de loyer) as PDF",
    arg_required_else_help = true
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Ask for the lessor details and defaults, and store them.
    Init {
        /// Overwrite existing settings (current values are offered as defaults).
        #[arg(long)]
        force: bool,
    },
    /// Generate a rent receipt PDF and record it in the history.
    New(Box<NewArgs>),
    /// Manage saved tenants.
    #[command(subcommand, arg_required_else_help = true)]
    Tenant(TenantCommand),
    /// List issued receipts, newest first.
    History {
        /// Only show receipts of this tenant.
        #[arg(long, short)]
        tenant: Option<String>,
    },
    /// Write the PDF of an issued receipt again, exactly as it was issued.
    Reprint {
        /// Receipt number, e.g. `Q-0007`.
        number: String,
        /// Output PDF path.
        #[arg(long, short)]
        out: Option<PathBuf>,
    },
    /// Print the database location and current settings.
    Show,
    /// Save a consistent copy of the database (safe while `serve` runs).
    Backup {
        /// Destination file. Defaults to `backups/data-<date>.db` next to
        /// the database.
        #[arg(long, short)]
        out: Option<PathBuf>,
    },
    /// Run the web interface and REST API (listens on 127.0.0.1 only).
    Serve {
        /// Port to listen on.
        #[arg(long, short, default_value_t = 8080)]
        port: u16,
        /// Address to listen on. Keep the loopback default unless the
        /// process runs in a container whose port is published on
        /// 127.0.0.1 only: the API has no authentication.
        #[arg(long, default_value = "127.0.0.1")]
        bind: std::net::IpAddr,
        /// Open the interface in the default browser.
        #[arg(long)]
        open: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum TenantCommand {
    /// Save a new tenant.
    Add {
        /// Short unique handle, e.g. `marie`.
        alias: String,
        #[command(flatten)]
        fields: TenantFields,
    },
    /// List saved tenants.
    List,
    /// Show every field of a tenant.
    Show { alias: String },
    /// Change some fields of a tenant.
    Edit {
        alias: String,
        /// New alias.
        #[arg(long)]
        rename: Option<String>,
        #[command(flatten)]
        fields: TenantFields,
    },
    /// Delete a tenant. Their issued receipts are kept.
    Remove { alias: String },
}

/// Tenant profile fields. For `edit`, an empty `--property` resets it to the
/// configured default.
#[derive(Debug, Args)]
pub struct TenantFields {
    /// Full name printed on receipts. Required for `add`.
    #[arg(long)]
    pub name: Option<String>,
    /// e.g. `Monsieur` or `Madame`.
    #[arg(long)]
    pub civility: Option<String>,
    /// Tenant postal address.
    #[arg(long)]
    pub address: Option<String>,
    /// Rented property, if different from the configured one.
    #[arg(long)]
    pub property: Option<String>,
    /// Monthly rent, if different from the configured default.
    #[arg(long, value_parser = amount)]
    pub rent: Option<Cents>,
    /// Monthly charges, if different from the configured default.
    #[arg(long, value_parser = amount)]
    pub charges: Option<Cents>,
    /// Contribution to energy savings.
    #[arg(long, value_parser = amount)]
    pub energy: Option<Cents>,
    /// e.g. `Espèces` or `Virement`.
    #[arg(long)]
    pub payment_method: Option<String>,
    /// Day of the month the rental period starts (1–28).
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=28))]
    pub start_day: Option<u32>,
}

#[derive(Debug, Args)]
#[command(group(ArgGroup::new("who").required(true).args(["tenant", "lessee"])))]
pub struct NewArgs {
    /// Billing period, e.g. `2026-11` or `Novembre 2026`.
    #[arg(long, short)]
    pub period: String,
    /// Saved tenant alias (see `rent-receip tenant list`).
    #[arg(long, short)]
    pub tenant: Option<String>,
    /// Tenant full name, for a tenant that is not saved.
    #[arg(long)]
    pub lessee: Option<String>,
    /// Save the `--lessee` details as a new tenant under this alias.
    #[arg(long, requires = "lessee")]
    pub save_tenant: Option<String>,
    /// Tenant postal address.
    #[arg(long)]
    pub lessee_address: Option<String>,
    /// Tenant civility, e.g. `Monsieur` or `Madame`.
    #[arg(long)]
    pub civility: Option<String>,
    /// Rent (loyer), e.g. `650` or `650,50`.
    #[arg(long, alias = "amount", value_parser = amount)]
    pub rent: Option<Cents>,
    /// Provision for charges, e.g. `45,30`.
    #[arg(long, value_parser = amount)]
    pub charges: Option<Cents>,
    /// Contribution to energy savings.
    #[arg(long, value_parser = amount)]
    pub energy: Option<Cents>,
    /// Property address.
    #[arg(long)]
    pub property: Option<String>,
    /// First day of the rental period (`dd/mm/yyyy`). Derived from `--period` when possible.
    #[arg(long)]
    pub period_start: Option<String>,
    /// Last day of the rental period (`dd/mm/yyyy`). Derived from `--period` when possible.
    #[arg(long)]
    pub period_end: Option<String>,
    /// Date of issue (`dd/mm/yyyy`), used in “Fait à …, le …”. Defaults to today.
    #[arg(long)]
    pub date: Option<String>,
    /// Payment date (`dd/mm/yyyy`). Defaults to today.
    #[arg(long)]
    pub payment_date: Option<String>,
    /// Receipt number. Defaults to the next auto-incremented value.
    #[arg(long)]
    pub number: Option<String>,
    /// Payment method, e.g. `Espèces` or `Virement`.
    #[arg(long)]
    pub payment_method: Option<String>,
    /// Issue even if this tenant already has a receipt for the period.
    #[arg(long)]
    pub force: bool,
    /// Output PDF path.
    #[arg(long, short)]
    pub out: Option<PathBuf>,
}

/// `650`, `650,50` or `650.50`.
fn amount(raw: &str) -> Result<Cents, String> {
    Cents::parse(raw).ok_or_else(|| format!("`{raw}` is not an amount like 650 or 650,50"))
}

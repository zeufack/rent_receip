mod cli;

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use chrono::Local;
use clap::Parser;
use rent_receip::api::{self, AppState};
use rent_receip::issue::{self, IssueRequest, Overrides};
use rent_receip::money::{Cents, currency_symbol};
use rent_receip::render::TypstRenderer;
use rent_receip::settings::{self, Settings};
use rent_receip::store::{self, Store, Tenant, TenantData};

use cli::{Cli, Command, NewArgs, TenantCommand, TenantFields};

/// `println!` that ends the program quietly when stdout is closed, e.g. in
/// `rent-receip show | head -1`, instead of panicking on a broken pipe.
macro_rules! out {
    ($($arg:tt)*) => {
        emit(format_args!($($arg)*))
    };
}

fn emit(args: std::fmt::Arguments<'_>) {
    use std::io::Write as _;
    let mut stdout = std::io::stdout().lock();
    if let Err(err) = stdout
        .write_fmt(args)
        .and_then(|()| stdout.write_all(b"\n"))
    {
        if err.kind() == std::io::ErrorKind::BrokenPipe {
            std::process::exit(0);
        }
        eprintln!("error: cannot write output: {err}");
        std::process::exit(1);
    }
}

fn main() {
    if let Err(err) = run() {
        eprintln!("error: {err:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let command = Cli::parse().command;
    let mut store = open_store()?;
    match command {
        Command::Init { force } => init(&store, force),
        Command::New(args) => new_receipt(&mut store, *args),
        Command::Tenant(command) => tenant(&store, command),
        Command::History { tenant } => history(&store, tenant.as_deref()),
        Command::Reprint { number, out } => reprint(&store, &number, out),
        Command::Show => show(&store),
        Command::Backup { out } => backup(&store, out),
        Command::Serve { port, bind, open } => serve(store, bind, port, open),
    }
}

fn today() -> String {
    Local::now().format("%d/%m/%Y").to_string()
}

fn serve(store: Store, bind: std::net::IpAddr, port: u16, open: bool) -> Result<()> {
    if !bind.is_loopback() {
        eprintln!(
            "warning: listening on {bind}, not just this machine. The API has no \
             authentication; only do this inside a container whose port is \
             published on 127.0.0.1."
        );
    }
    let state = AppState::new(store, TypstRenderer::new());
    let addr = std::net::SocketAddr::from((bind, port));
    tokio::runtime::Runtime::new()
        .context("cannot start the async runtime")?
        .block_on(api::serve(state, addr, open))
}

/// Opens the database, importing a pre-0.2 `config.toml` the first time.
fn open_store() -> Result<Store> {
    let path = settings::database_path()?;
    let store = Store::open(&path)?;
    if let Some(upgrade) = store.upgrade() {
        eprintln!(
            "Upgraded the database from schema v{} to v{}. \
             The previous version was saved to {}",
            upgrade.from,
            upgrade.to,
            upgrade.backup.display()
        );
    }
    if store.settings()?.is_none() {
        let legacy = settings::legacy_config_path()?;
        if let Some(imported) = Settings::from_legacy_file(&legacy)? {
            store.save_settings(&imported)?;
            eprintln!(
                "Imported settings from {} into {}.\n\
                 That file is no longer used; edit settings with `rent-receip init --force`.",
                legacy.display(),
                path.display()
            );
        }
    }
    Ok(store)
}

fn require_settings(store: &Store) -> Result<Settings> {
    store
        .settings()?
        .context("no settings found — run `rent-receip init` first")
}

fn find_tenant(store: &Store, alias: &str) -> Result<Tenant> {
    store
        .tenant_by_alias(alias)?
        .with_context(|| format!("no tenant `{alias}` — see `rent-receip tenant list`"))
}

fn init(store: &Store, force: bool) -> Result<()> {
    let current = store.settings()?;
    if current.is_some() && !force {
        bail!("settings already exist — pass --force to change them");
    }
    let settings = Settings::prompt(current.as_ref())?;
    store.save_settings(&settings)?;
    out!(
        "\nSaved settings to {}",
        settings::database_path()?.display()
    );
    Ok(())
}

fn new_receipt(store: &mut Store, args: NewArgs) -> Result<()> {
    require_settings(store)?;
    let mut tenant = args
        .tenant
        .as_deref()
        .map(|alias| find_tenant(store, alias))
        .transpose()?;

    let overrides = Overrides {
        lessee: args.lessee,
        civility: args.civility,
        lessee_address: args.lessee_address,
        property: args.property,
        rent: args.rent,
        charges: args.charges,
        energy: args.energy,
        period_start: args.period_start,
        period_end: args.period_end,
        date: args.date,
        payment_date: args.payment_date,
        payment_method: args.payment_method,
    };

    if let Some(alias) = args.save_tenant {
        let data = TenantData {
            alias,
            name: overrides.lessee.clone().unwrap_or_default(),
            civility: overrides.civility.clone().unwrap_or_default(),
            address: overrides.lessee_address.clone().unwrap_or_default(),
            property_address: overrides.property.clone(),
            rent: overrides.rent,
            charges: overrides.charges,
            energy: overrides.energy,
            payment_method: overrides.payment_method.clone().unwrap_or_default(),
            period_start_day: 1,
        };
        let created = store.create_tenant(&data)?;
        out!("Saved tenant `{}`", created.data.alias);
        tenant = Some(created);
    }

    let request = IssueRequest {
        tenant_id: tenant.map(|t| t.id),
        period: args.period,
        number: args.number,
        force: args.force,
        overrides,
    };
    let stored = issue::issue(store, &TypstRenderer::new(), &request, &today())?;
    let number = &stored.receipt.number;

    let out = args
        .out
        .unwrap_or_else(|| PathBuf::from(stored.receipt.default_file_name()));
    let pdf = store
        .receipt_pdf(stored.id)?
        .context("the receipt just issued is missing")?;
    write_pdf(&out, &pdf).with_context(|| {
        format!("{number} was recorded; run `rent-receip reprint {number}` to try again")
    })?;

    out!("Issued {number} → {}", out.display());
    Ok(())
}

fn write_pdf(out: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = out.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("cannot create {}", parent.display()))?;
    }
    fs::write(out, bytes).with_context(|| format!("cannot write {}", out.display()))
}

/// `650,00 €`, or `350 000 FCFA`.
fn money(amount: Cents, currency: &str) -> String {
    format!("{} {}", amount.format(currency), currency_symbol(currency))
}

/// `650,00 €`, or `default (650,00 €)` when the tenant uses the settings.
fn money_or_default(amount: Option<Cents>, fallback: Cents, currency: &str) -> String {
    match amount {
        Some(amount) => money(amount, currency),
        None => format!("default ({})", money(fallback, currency)),
    }
}

fn print_fields(fields: &[(&str, String)]) {
    let width = fields.iter().map(|(k, _)| k.len()).max().unwrap_or(0);
    for (key, value) in fields {
        out!("{key:<width$}  {value}");
    }
}

fn tenant(store: &Store, command: TenantCommand) -> Result<()> {
    match command {
        TenantCommand::Add { alias, fields } => {
            let mut data = TenantData {
                alias,
                period_start_day: 1,
                ..TenantData::default()
            };
            if fields.name.is_none() {
                bail!("--name is required when adding a tenant");
            }
            apply_fields(&mut data, fields);
            let tenant = store.create_tenant(&data)?;
            out!("Saved tenant `{}`", tenant.data.alias);
        }
        TenantCommand::List => {
            let settings = require_settings(store)?;
            let tenants = store.tenants()?;
            if tenants.is_empty() {
                out!("No tenants yet. Add one with `rent-receip tenant add <alias> --name …`.");
                return Ok(());
            }
            let rows: Vec<[String; 4]> = tenants
                .iter()
                .map(|t| {
                    [
                        t.data.alias.clone(),
                        display_name(&t.data),
                        money_or_default(t.data.rent, settings.default_rent, &settings.currency),
                        t.data.period_start_day.to_string(),
                    ]
                })
                .collect();
            print_table(&["ALIAS", "NAME", "RENT", "START DAY"], &rows);
        }
        TenantCommand::Show { alias } => {
            let settings = require_settings(store)?;
            let tenant = find_tenant(store, &alias)?;
            let t = &tenant.data;
            let currency = &settings.currency;
            print_fields(&[
                ("alias", t.alias.clone()),
                ("name", display_name(t)),
                ("address", t.address.clone()),
                (
                    "property",
                    t.property_address
                        .clone()
                        .unwrap_or_else(|| format!("default ({})", settings.property_address)),
                ),
                (
                    "rent",
                    money_or_default(t.rent, settings.default_rent, currency),
                ),
                (
                    "charges",
                    money_or_default(t.charges, settings.default_charges, currency),
                ),
                ("energy", money_or_default(t.energy, Cents::ZERO, currency)),
                ("payment method", t.payment_method.clone()),
                ("period start day", t.period_start_day.to_string()),
            ]);
        }
        TenantCommand::Edit {
            alias,
            rename,
            fields,
        } => {
            let tenant = find_tenant(store, &alias)?;
            let mut data = tenant.data;
            if let Some(new_alias) = rename {
                data.alias = new_alias;
            }
            apply_fields(&mut data, fields);
            store.update_tenant(tenant.id, &data)?;
            out!("Updated tenant `{}`", data.alias);
        }
        TenantCommand::Remove { alias } => {
            let tenant = find_tenant(store, &alias)?;
            store.delete_tenant(tenant.id)?;
            out!(
                "Removed tenant `{}` (issued receipts are kept)",
                tenant.data.alias
            );
        }
    }
    Ok(())
}

fn apply_fields(data: &mut TenantData, fields: TenantFields) {
    if let Some(name) = fields.name {
        data.name = name;
    }
    if let Some(civility) = fields.civility {
        data.civility = civility;
    }
    if let Some(address) = fields.address {
        data.address = address;
    }
    if let Some(property) = fields.property {
        data.property_address = Some(property).filter(|p| !p.trim().is_empty());
    }
    if let Some(rent) = fields.rent {
        data.rent = Some(rent);
    }
    if let Some(charges) = fields.charges {
        data.charges = Some(charges);
    }
    if let Some(energy) = fields.energy {
        data.energy = Some(energy);
    }
    if let Some(method) = fields.payment_method {
        data.payment_method = method;
    }
    if let Some(day) = fields.start_day {
        data.period_start_day = day;
    }
}

fn display_name(data: &TenantData) -> String {
    format!("{} {}", data.civility, data.name)
        .trim()
        .to_string()
}

fn history(store: &Store, alias: Option<&str>) -> Result<()> {
    let tenant_id = alias
        .map(|alias| find_tenant(store, alias))
        .transpose()?
        .map(|t| t.id);
    let receipts = store.receipts(tenant_id)?;
    if receipts.is_empty() {
        out!("No receipts issued yet.");
        return Ok(());
    }
    let rows: Vec<[String; 5]> = receipts
        .iter()
        .map(|s| {
            let r = &s.receipt;
            [
                r.number.clone(),
                r.date.clone(),
                r.period.clone(),
                r.lessee_name.clone(),
                money(r.total, &r.currency),
            ]
        })
        .collect();
    print_table(&["NUMBER", "ISSUED", "PERIOD", "LESSEE", "TOTAL"], &rows);
    Ok(())
}

fn reprint(store: &Store, number: &str, out: Option<PathBuf>) -> Result<()> {
    let stored = store
        .receipt_by_number(number)?
        .with_context(|| format!("no receipt `{number}` — see `rent-receip history`"))?;
    let pdf = store
        .receipt_pdf(stored.id)?
        .context("the receipt PDF is missing")?;
    let out = out.unwrap_or_else(|| PathBuf::from(stored.receipt.default_file_name()));
    write_pdf(&out, &pdf)?;
    out!("Wrote {}", out.display());
    Ok(())
}

fn backup(store: &Store, out: Option<PathBuf>) -> Result<()> {
    let database = settings::database_path()?;
    let dest = out.unwrap_or_else(|| store::backup::manual_backup_path(&database));
    store.backup_to(&dest)?;
    out!("Saved a backup to {}", dest.display());
    Ok(())
}

fn show(store: &Store) -> Result<()> {
    let database = settings::database_path()?;
    // First line stays the bare path, for scripts.
    out!("{}", database.display());
    out!(
        "schema v{} · backups in {}",
        store::SCHEMA_VERSION,
        store::backup::backup_dir(&database).display()
    );
    out!("");
    match store.settings()? {
        Some(s) => print_fields(&[
            ("lessor", s.lessor_name.clone()),
            ("lessor address", s.lessor_address.clone()),
            ("property", s.property_address.clone()),
            ("city", s.city.clone()),
            ("currency", s.currency.clone()),
            ("default rent", money(s.default_rent, &s.currency)),
            ("default charges", money(s.default_charges, &s.currency)),
            ("next receipt", s.format_number(s.next_receipt_number)),
        ]),
        None => out!("No settings yet — run `rent-receip init`."),
    }
    Ok(())
}

fn print_table<const N: usize>(headers: &[&str; N], rows: &[[String; N]]) {
    let mut widths = headers.map(|h| h.chars().count());
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }
    let line = |cells: Vec<&str>| {
        let padded: Vec<String> = cells
            .iter()
            .zip(widths)
            .map(|(cell, width)| format!("{cell:<width$}"))
            .collect();
        out!("{}", padded.join("  ").trim_end());
    };
    line(headers.to_vec());
    for row in rows {
        line(row.iter().map(String::as_str).collect());
    }
}

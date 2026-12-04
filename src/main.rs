mod cli;

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use chrono::Local;
use clap::Parser;
use rent_receip::issue::{Overrides, build_receipt};
use rent_receip::render::{Renderer, TypstRenderer};
use rent_receip::settings::{self, Settings};
use rent_receip::store::{Store, Tenant, TenantData};

use cli::{Cli, Command, NewArgs, TenantCommand, TenantFields};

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
    }
}

/// Opens the database, importing a pre-0.2 `config.toml` the first time.
fn open_store() -> Result<Store> {
    let path = settings::database_path()?;
    let store = Store::open(&path)?;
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
    println!(
        "\nSaved settings to {}",
        settings::database_path()?.display()
    );
    Ok(())
}

fn new_receipt(store: &mut Store, args: NewArgs) -> Result<()> {
    let settings = require_settings(store)?;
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
        println!("Saved tenant `{}`", created.data.alias);
        tenant = Some(created);
    }

    let today = Local::now().format("%d/%m/%Y").to_string();
    let draft = build_receipt(&settings, tenant.as_ref(), &args.period, overrides, &today)?;

    if let Some(tenant) = &tenant
        && !args.force
        && let Some(existing) = store.receipt_for_period(tenant.id, &draft.period)?
    {
        bail!(
            "{} already issued to `{}` for {} — pass --force to issue another, \
             or `rent-receip reprint {}` to get the PDF again",
            existing.receipt.number,
            tenant.data.alias,
            draft.period,
            existing.receipt.number,
        );
    }

    let renderer = TypstRenderer::new();
    let stored = store.issue_receipt(
        draft,
        tenant.as_ref().map(|t| t.id),
        args.number.as_deref(),
        |receipt| renderer.render(receipt),
    )?;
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

    println!("Issued {number} → {}", out.display());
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
            println!("Saved tenant `{}`", tenant.data.alias);
        }
        TenantCommand::List => {
            let tenants = store.tenants()?;
            if tenants.is_empty() {
                println!("No tenants yet. Add one with `rent-receip tenant add <alias> --name …`.");
                return Ok(());
            }
            let rows: Vec<[String; 4]> = tenants
                .iter()
                .map(|t| {
                    [
                        t.data.alias.clone(),
                        display_name(&t.data),
                        t.data.rent.map_or("default".into(), |r| r.to_string()),
                        t.data.period_start_day.to_string(),
                    ]
                })
                .collect();
            print_table(&["ALIAS", "NAME", "RENT", "START DAY"], &rows);
        }
        TenantCommand::Show { alias } => {
            let tenant = find_tenant(store, &alias)?;
            print!("{}", toml::to_string_pretty(&tenant.data)?);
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
            println!("Updated tenant `{}`", data.alias);
        }
        TenantCommand::Remove { alias } => {
            let tenant = find_tenant(store, &alias)?;
            store.delete_tenant(tenant.id)?;
            println!(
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
        println!("No receipts issued yet.");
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
                format!("{} {}", r.total, r.currency),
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
    println!("Wrote {}", out.display());
    Ok(())
}

fn show(store: &Store) -> Result<()> {
    println!("{}", settings::database_path()?.display());
    println!();
    match store.settings()? {
        Some(settings) => print!("{}", toml::to_string_pretty(&settings)?),
        None => println!("No settings yet — run `rent-receip init`."),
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
        println!("{}", padded.join("  ").trim_end());
    };
    line(headers.to_vec());
    for row in rows {
        line(row.iter().map(String::as_str).collect());
    }
}

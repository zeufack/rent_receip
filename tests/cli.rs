//! End-to-end tests of the binary, isolated with `RENT_RECEIP_HOME`.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use tempfile::TempDir;

fn run(home: &Path, args: &[&str], stdin: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rent-receip"))
        .args(args)
        .env("RENT_RECEIP_HOME", home)
        .current_dir(home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("binary should start");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn ok(home: &Path, args: &[&str]) -> String {
    let output = run(home, args, "");
    assert!(
        output.status.success(),
        "{args:?} failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn fails(home: &Path, args: &[&str]) -> String {
    let output = run(home, args, "");
    assert!(!output.status.success(), "{args:?} should fail");
    String::from_utf8(output.stderr).unwrap()
}

/// A home with settings answered through `init`'s prompts.
fn initialized_home() -> TempDir {
    let home = tempfile::tempdir().unwrap();
    let answers = "Jean Dupont\n12 rue des Lilas, 69003 Lyon\n12 rue des Lilas, 69003 Lyon\nLyon\nEUR\n650\n45,30\nQ\n";
    let output = run(home.path(), &["init"], answers);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    home
}

#[test]
fn tenant_lifecycle_and_receipts() {
    let home = initialized_home();
    let home = home.path();

    ok(
        home,
        &[
            "tenant",
            "add",
            "marie",
            "--name",
            "Marie Dubois",
            "--civility",
            "Madame",
            "--rent",
            "620,50",
            "--start-day",
            "5",
        ],
    );
    let list = ok(home, &["tenant", "list"]);
    assert!(
        list.contains("marie") && list.contains("Madame Marie Dubois") && list.contains("620,50 €")
    );

    let issued = ok(home, &["new", "--tenant", "marie", "--period", "2026-11"]);
    assert!(issued.contains("Q-0001"), "{issued}");
    let pdf = home.join("quittance-novembre-2026-marie-dubois.pdf");
    assert!(fs::read(&pdf).unwrap().starts_with(b"%PDF-"));

    // Same tenant and period again is refused unless forced.
    let err = fails(home, &["new", "--tenant", "marie", "--period", "2026-11"]);
    assert!(err.contains("Q-0001 already issued"), "{err}");
    let forced = ok(
        home,
        &[
            "new",
            "-t",
            "marie",
            "-p",
            "2026-11",
            "--force",
            "-o",
            "out/forced.pdf",
        ],
    );
    assert!(forced.contains("Q-0002"), "{forced}");
    assert!(home.join("out/forced.pdf").exists());

    // Ad-hoc receipt, saved as a tenant on the way.
    ok(
        home,
        &[
            "new",
            "--lessee",
            "Paul Martin",
            "--save-tenant",
            "paul",
            "-p",
            "2026-11",
        ],
    );
    assert!(ok(home, &["tenant", "show", "paul"]).contains("Paul Martin"));

    let history = ok(home, &["history"]);
    assert!(history.contains("Q-0003") && history.contains("Q-0001"));
    let only_marie = ok(home, &["history", "--tenant", "marie"]);
    assert!(only_marie.contains("Q-0002") && !only_marie.contains("Q-0003"));

    // Reprint returns the exact stored bytes.
    let original = fs::read(&pdf).unwrap();
    ok(home, &["reprint", "Q-0001", "-o", "again.pdf"]);
    assert_eq!(fs::read(home.join("again.pdf")).unwrap(), original);

    ok(
        home,
        &["tenant", "edit", "marie", "--rename", "mk", "--rent", "640"],
    );
    assert!(ok(home, &["tenant", "show", "mk"]).contains("640,00 €"));

    ok(home, &["tenant", "remove", "mk"]);
    assert!(fails(home, &["tenant", "show", "mk"]).contains("no tenant"));
    assert!(
        ok(home, &["history"]).contains("Q-0001"),
        "receipts survive removal"
    );
}

#[test]
fn new_requires_a_tenant_or_lessee() {
    let home = initialized_home();
    let err = fails(home.path(), &["new", "--period", "2026-11"]);
    assert!(
        err.contains("--tenant") || err.contains("--lessee"),
        "{err}"
    );
    let err = fails(home.path(), &["new", "-t", "nobody", "-p", "2026-11"]);
    assert!(err.contains("no tenant `nobody`"), "{err}");
}

#[test]
fn imports_a_legacy_config_file_once() {
    let home = tempfile::tempdir().unwrap();
    fs::write(
        home.path().join("config.toml"),
        "lessor_name = \"Jean Dupont\"\ndefault_amount = 350000\nnext_receipt_number = 42\n",
    )
    .unwrap();

    let output = run(home.path(), &["show"], "");
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Imported settings"));
    assert!(String::from_utf8_lossy(&output.stdout).contains("Q-0042"));

    let again = run(home.path(), &["show"], "");
    assert!(!String::from_utf8_lossy(&again.stderr).contains("Imported"));

    let issued = ok(
        home.path(),
        &["new", "--lessee", "Paul Martin", "-p", "2026-11"],
    );
    assert!(issued.contains("Q-0042"), "{issued}");
}

#[test]
fn commands_need_settings_first() {
    let home = tempfile::tempdir().unwrap();
    let err = fails(home.path(), &["new", "--lessee", "Paul", "-p", "2026-11"]);
    assert!(err.contains("rent-receip init"), "{err}");
    assert!(fails(home.path(), &["init"]).contains("end of input"));
}

#[test]
fn backup_writes_a_usable_copy() {
    let home = initialized_home();
    let home = home.path();
    ok(home, &["tenant", "add", "marie", "--name", "Marie Dubois"]);

    let out = ok(home, &["backup"]);
    assert!(out.contains("backups"), "{out}");
    let copies: Vec<_> = fs::read_dir(home.join("backups"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(copies.len(), 1);

    // The copy opens as a normal data directory.
    let restored = tempfile::tempdir().unwrap();
    fs::copy(&copies[0], restored.path().join("data.db")).unwrap();
    assert!(ok(restored.path(), &["tenant", "list"]).contains("Marie Dubois"));

    let explicit = home.join("elsewhere/copy.db");
    ok(home, &["backup", "-o", explicit.to_str().unwrap()]);
    assert!(explicit.exists());
    assert!(fails(home, &["backup", "-o", explicit.to_str().unwrap()]).contains("already exists"));

    assert!(ok(home, &["show"]).contains("schema v2"));
}

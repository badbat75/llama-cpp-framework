//! The MSIs `xtask package` just built, read and never installed: the scripts
//! went through a response file, WiX and the Property table, and an installation
//! runs what came out.

use super::*;
use roxmltree::Document;

const SCRIPTS: [(&str, &str); 4] = [
    ("RemoveInstancesCmd", "installer/msi-remove-instances.ps1"),
    ("StopInstancesCmd", "installer/msi-stop-instances.ps1"),
    ("StartInstancesCmd", "installer/msi-start-instances.ps1"),
    ("StopProcessesCmd", "installer/msi-stop-processes.ps1"),
];

/// Strata's own, under the same variables.
const STRATA_SCRIPTS: [(&str, &str); 4] = [
    (
        "RestartManagerCmd",
        "installer/msi-strata-restart-manager.ps1",
    ),
    (
        "RemoveInstancesCmd",
        "installer/msi-strata-remove-instances.ps1",
    ),
    (
        "StopInstancesCmd",
        "installer/msi-strata-stop-instances.ps1",
    ),
    (
        "StartInstancesCmd",
        "installer/msi-strata-start-instances.ps1",
    ),
];

/// The MSIs of `dist` to read, each with its source: llama.cpp's and the
/// framework's, which every packaging builds, and every one of Strata's (both
/// backends or one), which CI's minimal build does not.
fn built(dist: &Path) -> Vec<(PathBuf, &'static str)> {
    let name = |file: &Path| file.file_name().unwrap().to_string_lossy().into_owned();
    let is_strata = |file: &PathBuf| {
        let name = name(file);
        name.starts_with("strata-") && name.ends_with(".msi")
    };
    let mut found: Vec<(PathBuf, &str)> = msi::install_plan(dist)
        .into_iter()
        .filter(|file| !is_strata(file))
        .map(|file| {
            let (product, _) = msi::msi_product(&name(&file)).expect("an MSI of ours");
            (file, msi::wxs(product))
        })
        .collect();
    assert_eq!(found.len(), 2, "one MSI of each product: {found:?}");
    let strata = files_in(dist).into_iter().filter(is_strata);
    found.extend(strata.map(|file| (file, msi::STRATA_WXS)));
    found
}

#[test]
fn s10f8_strata_s_msis_are_read_where_they_are_built() {
    let dist = std::env::temp_dir().join(format!("xtask-built-msis-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dist);
    std::fs::create_dir_all(&dist).unwrap();
    let lay = |name: &str| std::fs::write(dist.join(name), "").unwrap();
    lay("llama.cpp-v1.2.0-minimal-x64.msi");
    lay("private-ai-framework-v2.99.9-x64.msi");
    let minimal = built(&dist).len();
    lay("strata-v0.2.44+pai1-x64.msi");
    lay("strata-hip-v0.2.44+pai1-x64.msi");
    let full = built(&dist);
    std::fs::remove_dir_all(&dist).unwrap();

    assert_eq!(minimal, 2);
    let strata = full.iter().filter(|(_, wxs)| *wxs == msi::STRATA_WXS);
    assert_eq!((full.len(), strata.count()), (4, 2), "{full:?}");
}

/// Prints a property of an MSI, decoded as powershell.exe decodes an
/// -EncodedCommand. 0 opens the file for reading only.
const READER: &str = r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object Text.UTF8Encoding $false
$installer = New-Object -ComObject WindowsInstaller.Installer
$database = $installer.OpenDatabase($env:MSI, 0)
$view = $database.OpenView("SELECT Value FROM Property WHERE Property = '$env:PROPERTY'")
$view.Execute()
$record = $view.Fetch()
if (-not $record) { throw "no property $env:PROPERTY" }
[Console]::Write([Text.Encoding]::Unicode.GetString([Convert]::FromBase64String($record.StringData(1))))
"#;

fn property(file: &Path, name: &str) -> String {
    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", READER])
        .env("MSI", file)
        .env("PROPERTY", name)
        // PowerShell 7's, when cargo runs from it, holds modules 5.1 cannot load.
        .env_remove("PSModulePath")
        .output()
        .expect("powershell.exe");
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{}: {error}", file.display());
    String::from_utf8(out.stdout).expect("UTF-8")
}

/// Writes the CustomAction table and the starter out of an MSI, into `$env:OUT`.
const EXPORTER: &str = r#"
$ErrorActionPreference = 'Stop'
$installer = New-Object -ComObject WindowsInstaller.Installer
$database = $installer.OpenDatabase($env:MSI, 0)
foreach ($table in 'CustomAction', 'Binary') { [void]$database.Export($table, $env:OUT, "$table.idt") }
"#;

/// What an installation runs: the starter alone for SYSTEM's actions, WiX's own
/// quiet start for the user's, and a starter that loads on a PC with nothing
/// installed.
#[test]
#[ignore = "reads the MSIs in dist, which xtask package builds"]
fn dg8_the_built_msis_start_what_system_runs_through_the_starter() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    for (n, (file, _)) in built(&repo.join("dist")).into_iter().enumerate() {
        let name = file.file_name().unwrap().to_string_lossy();
        let out = std::env::temp_dir().join(format!("xtask-starter-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        std::fs::create_dir_all(&out).unwrap();
        let ran = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", EXPORTER])
            .env("MSI", &file)
            .env("OUT", &out)
            .env_remove("PSModulePath")
            .output()
            .expect("powershell.exe");
        let error = String::from_utf8_lossy(&ran.stderr);
        assert!(ran.status.success(), "{name}: {error}");

        let table = std::fs::read(out.join("CustomAction.idt")).unwrap();
        let table = String::from_utf8_lossy(&table);
        let mut starts = 0;
        // Three lines of header, then Action, Type, Source, Target.
        for row in table.lines().skip(3) {
            let fields: Vec<&str> = row.split('\t').collect();
            let (id, source, target) = (fields[0], fields[2], fields[3]);
            // msidbCustomActionTypeInScript and msidbCustomActionTypeNoImpersonate.
            let as_system = fields[1].parse::<u32>().unwrap() & 0xC00 == 0xC00;
            assert!(!(as_system && target == "WixQuietExec"), "{name}: {id}");
            if source == "PaiMsi" {
                assert!(as_system && target == "RunClean", "{name}: {row}");
                starts += 1;
            }
        }
        assert!(starts > 0, "{name}: nothing goes through the starter");

        let starter = std::fs::read_dir(out.join("Binary"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| p.file_stem().is_some_and(|s| s == "PaiMsi"))
            .unwrap_or_else(|| panic!("{name}: no PaiMsi"));
        let imports = pe_imports(&starter).unwrap();
        windows_imports::check(&[(PathBuf::from(msi::STARTER_DLL), imports)])
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        std::fs::remove_dir_all(&out).unwrap();
    }
}

/// Every script a `.wxs` embeds, as `$(var.<name>Cmd)`, one this test does not
/// know included: it fails by name.
#[test]
#[ignore = "reads the MSIs in dist, which xtask package builds"]
fn dg2_the_built_msis_hold_their_scripts() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let read = |rel: &str| std::fs::read_to_string(repo.join(rel)).unwrap();
    let check = read("installer/msi-check-data-roots.ps1");
    for (file, wxs) in built(&repo.join("dist")) {
        let name = file.file_name().unwrap().to_string_lossy();
        let mut sources = msi::data_roots_vars(wxs, &check);
        let scripts = match wxs {
            msi::STRATA_WXS => &STRATA_SCRIPTS[..],
            _ => &SCRIPTS[..],
        };
        sources.extend(scripts.iter().map(|(var, script)| (*var, read(script))));

        let text = read(wxs);
        let doc = Document::parse(&text).expect("the .wxs is XML");
        let mut compared = 0;
        for holder in doc.descendants() {
            if holder.tag_name().name() != "Property" {
                continue;
            }
            let Some(var) = holder
                .attribute("Value")
                .and_then(|v| v.strip_prefix("$(var.")?.strip_suffix(')'))
                .filter(|v| v.ends_with("Cmd"))
            else {
                continue;
            };
            let (_, source) = sources
                .iter()
                .find(|(known, _)| *known == var)
                .unwrap_or_else(|| panic!("{wxs}: no source known for {var}"));
            let code: Vec<&str> = source
                .lines()
                .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
                .collect();
            let held = property(&file, holder.attribute("Id").unwrap());
            assert!(held == code.join("\n"), "{name}: {var} is not its source");
            compared += 1;
        }
        assert!(compared > 0, "{wxs} embeds no script");
    }
}

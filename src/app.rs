//! The commands: argument checks, which profile, and output.

use std::path::{Path, PathBuf};

use clap::{CommandFactory, Parser};
use pk_cli_config::profile::command::{run_without_adopt, update_in, Change, DropEntry, ProfileHost};
use pk_cli_config::profile::leftovers::{Leftover, Leftovers, LeftoversArgs};
use pk_cli_config::profile::{Profiles, StoredProfile};
use pk_cli_config::ConfigStore;
use pk_cli_core::info::{AuthInfo, CliInfo};
use pk_cli_core::{dates, output, CliError};
use pk_cli_selfupdate::Updater;
use pk_med_records::{
    create_export_file, refuse_profile, require_profile, EarlierSignIns, Finished, RecordsExport, Trailer,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::cli::*;
use crate::model::Test;
use crate::portal::{self, Env, Site};

const REPO: &str = "own-your-health/oneblood-cli";
/// `info`'s profiles.
pub const PROFILES: &[&str] = &[pk_med_records::PROFILE];

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Config {
    /// The donor-portal logins, one per account (`oneblood profiles add <NAME>`).
    #[serde(default, skip_serializing_if = "Profiles::is_empty")]
    pub profiles: Profiles,
}

pub fn main() {
    // A reader that closes the pipe early (`oneblood readings list | head`)
    // ends the process quietly, as it does any Unix tool.
    #[cfg(unix)]
    // SAFETY: called first, before any thread starts; it only resets the
    // disposition Rust's runtime set for SIGPIPE back to the default.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    let cli = Cli::parse();
    match run(&cli) {
        Ok(0) => {}
        Ok(code) => std::process::exit(code),
        Err(e) => {
            // An export that failed before its stream began: after the line
            // people read, its `--json` document as stderr's last line, for
            // medrec to read its reason (medical-common v0.6.20). One that
            // failed after the header ended its stream already.
            if let Command::Records(RecordsCmd::Export(a)) = &cli.command {
                if a.ndjson && !cli.common.json {
                    std::process::exit(pk_med_records::fail_before_header(&e));
                }
            }
            std::process::exit(output::fail(&e, cli.common.json));
        }
    }
}

/// `auth key`: the vault's key read past every cache, with a lost key naming
/// `auth reset`, as every other read does. Its report is printed here, and its
/// exit code returned for `main` to end with.
pub fn auth_key(cli: &Cli, args: &pk_cli_auth::key::KeyArgs) -> Result<i32, CliError> {
    no_profile(cli, "auth key")?;
    let store = crate::session::SessionStore::open()?;
    let check = store.vault().check_key(args)?.map_failure(crate::session::lost_key);
    Ok(check.emit(cli.common.json))
}

/// For a command that uses no one profile's sign-in: `--profile` is exit 2.
fn no_profile(cli: &Cli, command: &str) -> Result<(), CliError> {
    refuse_profile(cli.profile.profile.as_deref(), BIN, command)
}

fn store(cli: &Cli) -> ConfigStore {
    ConfigStore::new(BIN).with_override(cli.config.clone())
}

fn note(cli: &Cli, msg: &str) {
    if !cli.common.quiet {
        eprintln!("{msg}");
    }
}

/// A `YYYY-MM-DD` date, zero-padded, so it compares as a string.
pub fn iso(d: &str) -> Result<String, CliError> {
    Ok(dates::fmt_iso(dates::parse_iso(d.trim())?))
}

fn range(r: &pk_cli_core::RangeArgs) -> Result<(Option<String>, Option<String>), CliError> {
    let since = r.since.as_deref().map(iso).transpose()?;
    let until = r.until.as_deref().map(iso).transpose()?;
    if let (Some(s), Some(u)) = (&since, &until) {
        if s > u {
            return Err(CliError::Usage("--since is after --until".into()));
        }
    }
    Ok((since, until))
}

/// The process's exit code: 0, or an incomplete stream's error code.
pub fn run(cli: &Cli) -> Result<i32, CliError> {
    let profiles = || configured(&store(cli));
    // The login `--profile` names, which must be configured: exit 2 otherwise,
    // before any keychain read or request.
    let signed_in = || {
        let given = cli.profile.profile.as_deref();
        require_profile(given, &profiles()?, BIN, EarlierSignIns::Never)
    };
    match &cli.command {
        Command::Auth(cmd) => {
            let (json, quiet) = (cli.common.json, cli.common.quiet);
            match cmd {
                AuthCmd::Key(args) => return auth_key(cli, args),
                AuthCmd::Reset { force } => {
                    no_profile(cli, "auth reset")?;
                    crate::auth::reset(*force, cli.common.interactive(), json, quiet, profiles)?;
                }
                AuthCmd::Login(args) => crate::auth::login(args, &signed_in()?, json, quiet, profiles)?,
                AuthCmd::Status => crate::auth::status(&signed_in()?, json, quiet)?,
                AuthCmd::Logout => crate::auth::logout(&signed_in()?, json, quiet)?,
            }
        }
        Command::Profiles(cmd) => {
            no_profile(cli, "profiles")?;
            run_without_adopt(cmd, &Host(&store(cli)), &cli.common)?;
        }
        Command::Config(cmd) => {
            no_profile(cli, "config")?;
            config(cli, cmd)?;
        }
        Command::Records(RecordsCmd::Export(args)) => {
            // Its own checks first: they reach neither the vault nor the site.
            export_args(cli, args)?;
            let profile = signed_in()?;
            return export(cli, &Env::for_binary(store(cli))?, &profile, args);
        }
        Command::Patients(PatientsCmd::List) => {
            let profile = signed_in()?;
            let env = Env::for_binary(store(cli))?;
            let site = Site::open(&env, &profile)?;
            let v = portal::patients(&site)?;
            site.finish_quietly();
            print_patients(cli, &v);
        }
        Command::Donations(DonationsCmd::List(r)) => {
            let (since, until) = range(r)?;
            let profile = signed_in()?;
            let env = Env::for_binary(store(cli))?;
            let site = Site::open(&env, &profile)?;
            let v = portal::donations_list(&site, since.as_deref(), until.as_deref())?;
            site.finish_quietly();
            print_list(cli, &v, portal::DONATION_COLUMNS, "donations");
        }
        Command::Readings(ReadingsCmd::List(args)) => {
            let (since, until) = range(&args.range)?;
            let tests = tests_of(args.test);
            let profile = signed_in()?;
            let env = Env::for_binary(store(cli))?;
            let site = Site::open(&env, &profile)?;
            let v = portal::readings_list(&site, &tests, since.as_deref(), until.as_deref())?;
            site.finish_quietly();
            print_list(cli, &v, portal::READING_COLUMNS, "readings");
        }
        Command::Api(args) => {
            let path = crate::client::api_path(&args.path)?;
            let profile = signed_in()?;
            let env = Env::for_binary(store(cli))?;
            let site = Site::open(&env, &profile)?;
            let v = site.api(&path)?;
            site.finish_quietly();
            output::json(&v);
        }
        Command::SelfUpdate(args) => {
            no_profile(cli, "self-update")?;
            Updater {
                repo: REPO.into(),
                binary: BIN.into(),
                target: env!("BUILD_TARGET").into(),
                current: env!("CARGO_PKG_VERSION").into(),
            }
            .run(args, cli.common.json, cli.common.quiet)?;
        }
        Command::Completions { shell } => {
            no_profile(cli, "completions")?;
            clap_complete::generate(*shell, &mut Cli::command(), BIN, &mut std::io::stdout());
        }
        Command::Info => {
            no_profile(cli, "info")?;
            output::json(&serde_json::to_value(info()).expect("CliInfo serializes"));
        }
    }
    Ok(0)
}

/// `info --json` (cli-info/v1).
pub fn info() -> CliInfo {
    CliInfo::new(
        BIN,
        env!("CARGO_PKG_VERSION"),
        &format!("https://github.com/{REPO}"),
        AuthInfo {
            required: true,
            method: "browser-session".into(),
            login_hint: Some(format!("{BIN} auth login --browser --profile <NAME>")),
        },
        &[
            "profiles",
            "patients",
            "records",
            "donations",
            "readings",
            "api",
            // Every login command, records export among them, takes --profile.
            pk_med_records::LOGIN_PROFILES,
        ],
    )
    .with_profiles(PROFILES)
}

/// The tests `--test` names: blood pressure is two.
pub fn tests_of(arg: Option<TestArg>) -> Vec<Test> {
    match arg {
        None => Test::ALL.to_vec(),
        Some(TestArg::Cholesterol) => vec![Test::Cholesterol],
        Some(TestArg::BloodPressure) => vec![Test::Systolic, Test::Diastolic],
        Some(TestArg::Pulse) => vec![Test::Pulse],
        Some(TestArg::Temperature) => vec![Test::Temperature],
        Some(TestArg::Hemoglobin) => vec![Test::Hemoglobin],
    }
}

fn print_patients(cli: &Cli, v: &serde_json::Value) {
    if cli.common.json {
        output::json(v);
    } else {
        output::table(&output::table_view(
            &output::rows_of(v, "items"),
            &["id", "name", "blood_type", "relationship"],
        ));
    }
}

fn print_list(cli: &Cli, v: &serde_json::Value, columns: &[&str], what: &str) {
    if cli.common.json {
        output::json(v);
        return;
    }
    let rows = output::rows_of(v, "items");
    if rows.is_empty() {
        note(cli, &format!("no {what}"));
    } else {
        output::table(&output::table_view(&rows, columns));
    }
    if let Some(u) = v.get("unreadable").and_then(|u| u.as_object()) {
        let parts: Vec<String> = u.iter().map(|(k, n)| format!("{k} {n}")).collect();
        note(
            cli,
            &format!("note: left out what came without a date or value: {}", parts.join(", ")),
        );
    }
}

// ---------------------------------------------------------------- export

/// `records export`'s own checks, before any profile, vault or request.
pub fn export_args(cli: &Cli, args: &ExportArgs) -> Result<(), CliError> {
    if !args.ndjson && args.output.is_none() {
        return Err(CliError::Usage(
            "say where the stream goes: --ndjson for stdout (`| medrec import --from oneblood`), or -o <DIR>".into(),
        ));
    }
    if args.ndjson && cli.common.json {
        return Err(CliError::Usage(
            "--ndjson writes the records stream, which is the output; drop --json".into(),
        ));
    }
    if let Some(s) = &args.since {
        iso(s)?;
    }
    Ok(())
}

/// The exit code of a stream that ended incomplete: its error's.
pub fn incomplete_exit(trailer: &Trailer) -> i32 {
    trailer.error.as_ref().and_then(|e| e.exit_code).unwrap_or(1)
}

pub fn export(cli: &Cli, env: &Env, profile: &StoredProfile, args: &ExportArgs) -> Result<i32, CliError> {
    let since = args.since.as_deref().map(iso).transpose()?;
    if let Some(dir) = &args.output {
        // A plain file of records is for a test's server only: real records
        // go straight into medrec through a pipe.
        if env.is_real_site() {
            let name = profile.name();
            return Err(CliError::Usage(
                "-o writes records to a plain file, which is for tests against a local server only".into(),
            )
            .with_remedy(format!(
                "pipe real records into medrec: `{BIN} records export --profile {name} --ndjson | medrec import \
                 --from oneblood --from-profile {name} --patient <ID>`"
            )));
        }
        let site = Site::open(env, profile)?;
        let (path, finished) = export_to_dir(dir, &site, args.patient.as_deref(), since.as_deref())?;
        site.finish_quietly();
        let summary = RecordsExport::new(path.display().to_string(), &finished);
        if cli.common.json {
            output::json(&serde_json::to_value(&summary).unwrap_or_default());
        } else {
            note(
                cli,
                &format!("wrote {} ({} resources)", path.display(), finished.trailer.total()),
            );
        }
        return Ok(if finished.trailer.complete {
            0
        } else {
            incomplete_exit(&finished.trailer)
        });
    }
    let site = Site::open(env, profile)?;
    let stdout = std::io::stdout();
    let finished = portal::export(&site, stdout.lock(), args.patient.as_deref(), since.as_deref());
    match finished {
        Ok(f) if f.trailer.complete => {
            site.finish_quietly();
            Ok(0)
        }
        // The trailer carries the error; exit without a second document.
        Ok(f) => Ok(incomplete_exit(&f.trailer)),
        Err(e) => Err(e),
    }
}

fn export_to_dir(
    dir: &Path,
    site: &Site,
    patient: Option<&str>,
    since: Option<&str>,
) -> Result<(PathBuf, Finished), CliError> {
    let mut export = create_export_file(dir)?;
    let finished = portal::export(site, std::io::BufWriter::new(&mut export), patient, since)?;
    let path = export.commit(&finished)?;
    Ok((path, finished))
}

// -------------------------------------------------------------- profiles

/// The profiles in the config as it is now.
pub(crate) fn configured(store: &ConfigStore) -> Result<Profiles, CliError> {
    Ok(store.load::<Config>()?.profiles)
}

/// What oneblood keeps for a profile beside its config entry: the vault entry
/// and the browser profile, under its storage name.
struct Host<'a>(&'a ConfigStore);

impl ProfileHost for Host<'_> {
    type Help = Help;
    fn bin(&self) -> &str {
        BIN
    }
    fn load(&self) -> Result<Profiles, CliError> {
        configured(self.0)
    }
    fn save(&self, profiles: &Profiles) -> Result<(), CliError> {
        self.update(&mut |now| {
            *now = profiles.clone();
            Ok(())
        })
    }
    fn update(&self, change: Change<'_>) -> Result<(), CliError> {
        update_in(self.0, |cfg: &mut Config| &mut cfg.profiles, change)
    }
    fn remove_data(&self, gone: &StoredProfile, drop_entry: DropEntry<'_>) -> Result<(), CliError> {
        crate::auth::remove_login(gone, drop_entry)
    }
    fn leftovers(&self, args: &LeftoversArgs, found: &mut Leftovers) -> Result<(), CliError> {
        crate::auth::leftovers(args, found)
    }
    fn remove_leftover(&self, left: &Leftover) -> Result<(), CliError> {
        crate::auth::remove_leftover(left)
    }
}

// ---------------------------------------------------------------- config

fn config(cli: &Cli, cmd: &ConfigCmd) -> Result<(), CliError> {
    let store = store(cli);
    match cmd {
        ConfigCmd::Path => {
            let path = store.path()?;
            if cli.common.json {
                output::json(&json!({ "schema": "config-path/v1", "path": path.display().to_string() }));
            } else {
                println!("{}", path.display());
            }
        }
        ConfigCmd::Show => {
            let cfg: Config = store.load()?;
            let mut v = serde_json::to_value(&cfg).unwrap_or_default();
            if cli.common.json {
                v["schema"] = "config/v1".into();
                output::json(&v);
            } else if v.as_object().is_some_and(|o| o.is_empty()) {
                note(
                    cli,
                    &format!("no settings; profiles are added with `{BIN} profiles add <NAME>`"),
                );
            } else {
                output::render(&v);
            }
        }
    }
    Ok(())
}

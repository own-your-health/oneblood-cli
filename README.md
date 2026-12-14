# oneblood

Unofficial; not affiliated with or endorsed by OneBlood, Inc.

`oneblood` is a read-only command line for a [OneBlood](https://www.oneblood.org)
blood donor's own health readings. OneBlood records each donor's blood type,
and at every donation their total cholesterol, blood pressure, pulse,
temperature and hemoglobin (the portal's "iron count"). `oneblood` reads
them from the donor portal you already sign in to, as you, and prints them
or writes them as FHIR R4 for a personal medical-records store
(`records-stream/v1`, the `health-records/v1` profile of
[medical-common](https://github.com/own-your-health/medical-common), read by
`medrec import --from oneblood`).

## Who it is for

Anyone with a OneBlood donor-portal account: you sign in at
oneblood.org with your email address and password. OneBlood collects in
Florida and parts of Georgia, Alabama and the Carolinas. A donor who has
not given blood yet has an account but no readings.

No developer registration is needed. OneBlood publishes no API and no
developer program, so there is no app to register and no key to request:
`oneblood` signs in to the same portal pages you use and reads the same
JSON those pages read (`docs/api.md`).

## Install

```sh
cargo install --git https://github.com/own-your-health/oneblood-cli --locked
# or download a release, oneblood-<target>.tar.gz (macOS Apple Silicon or
# Intel, Linux x86_64), put `oneblood` on your PATH; later: oneblood self-update
```

It needs Google Chrome for the sign-in (`ONEBLOOD_CHROME` names another
Chromium-based browser), and the macOS keychain or, on Linux, a Secret
Service keyring such as GNOME Keyring for the stored session.

## Quick start

```sh
oneblood profiles add me                          # one profile per donor-portal login
oneblood auth login --browser --profile me        # a Chrome window opens; sign in there
oneblood patients list --profile me               # your donor id and blood type
oneblood donations list --profile me              # each donation with its readings
oneblood readings list --profile me --test blood-pressure --since 2025-01-01
oneblood records export --profile me --ndjson > readings.ndjson
```

Into [medrec](https://github.com/own-your-health/medrec-cli), the records store:

```sh
medrec profiles add records
medrec --profile records init ~/MedicalRecords
medrec --profile records people add "<your name>" --birth-date <YYYY-MM-DD>
medrec --profile records import --from oneblood --from-profile me \
  --patient <donor id from `patients list`> --person "<your name>"
```

A medrec older than 0.2.7 does not list `oneblood` among the providers it
looks for: run `medrec config set providers oneblood` once first.

Every command that reads the site or uses its sign-in takes `--profile
<NAME>`, before or after the command. Without it the command is exit 2 and
lists the configured profiles, before the keychain is read or a request made.
There is no default, no environment variable names one, and a lone profile is
never picked. `--json` on every command
prints
one schema-tagged document.

## What needs a person

`auth login --browser` opens Chrome on OneBlood's sign-in page, in a browser
profile kept for that `oneblood` profile, and waits up to 10 minutes. On
OneBlood's own pages you:

1. enter your email address and password, optionally tick "Keep me signed
   in", and click Sign In;
2. choose where the one-time code goes, email or text, and click Send
   Code. OneBlood asks for a code at every sign-in, and its page says that
   choosing a method opts the account back into OneBlood's communications;
3. enter the code.

`oneblood` never sees your password or the code. Once the portal shows you
signed in, it reads the session's cookies, checks them with one read of your
account, stores them encrypted (`SECURITY.md`) and closes the window.

How long a sign-in lasts has not been measured yet. The portal's session
cookie carries no expiry date, so it ends when OneBlood ends it. When it has,
a read exits 3 and prints the command that signs in again:
`oneblood auth login --browser --profile <NAME> --overwrite`.

## Commands

| Command | Output |
|---|---|
| `profiles list\|add\|rename\|remove\|leftovers` | `profile-list/v1`, `profile-change/v1`, `profile-leftovers/v1`, `profile-leftover-removed/v1` |
| `auth login --browser`, `auth status\|logout` | `auth-login/v1`, `auth-status/v1`, `auth-logout/v1` |
| `auth reset [--force]` | `auth-reset/v1`, the family's: `entries_removed`, and `sessions_removed`, the same count, deprecated: it goes at the next minor version; `ended_at_provider: false`, since OneBlood is not told; `remedy`, the command that signs in again. No profile |
| `auth key [--no-dialog\|--wait <SECONDS>]` | `auth-key/v1`: reads the vault's key past every cache and says whether macOS asked. No profile. Run it once at the screen after an install or an update and choose Always Allow |
| `patients list` | `patient-list/v1`: the donor, with blood type |
| `records export --ndjson` | `records-stream/v1` (`docs/fhir.md`) |
| `donations list` | `donation-list/v1`: each donation with that day's readings |
| `readings list [--test T]` | `reading-list/v1`; `T` is `cholesterol`, `blood-pressure`, `pulse`, `temperature` or `hemoglobin` (`iron`) |
| `api GET <PATH>` | the portal's answer, as it came (read paths only) |
| `info` | `cli-info/v1` |

| Exit code | When |
| --- | --- |
| 0 | ok |
| 1 | other errors. From the keychain: the vault's key is lost (`oneblood auth reset`), what is stored does not read (`oneblood auth logout`), or the key was not given at a terminal: its dialog was denied there, or the keychain is locked; nothing is lost, so run the command again and allow it. While the dialog is open the command waits |
| 2 | usage |
| 3 | signed out: sign in again. Also the vault's key not given with nobody to answer: a read without a terminal that waited 60 seconds for its dialog (`ONEBLOOD_KEYCHAIN_WAIT` sets another wait in seconds, `0` for none; do not run it again at once, since each run raises another dialog: answer it, or run `oneblood auth key` at the screen), `profiles leftovers` with `--no-dialog` or `--wait`, and `auth key` whenever it did not get the key (a denied dialog, `--no-dialog` when one is needed, `--wait` ran out) |
| 4 | not found |
| 5 | The donor portal or the network failed; the keychain is out of reach (`error.reason` is `keychain_unreachable`: the process outlived its login session, or runs with another HOME); or another oneblood held the session lock for too long. After that last one `auth logout` has deleted the session: run it again to finish |
| 6 | a destructive command (`auth reset`, `profiles remove`, `profiles leftovers --remove`) without a terminal to ask on and without `--force` |

A key that was not given has `error.reason` `key_not_read`, whatever the exit
code: exit 1 at a terminal, exit 3 without one past its wait, and exit 3 from
`auth key` always (cli-common's `auth key` contract, DESIGN.md §1.4). A script
that must tell "allow the keychain's dialog" from "sign in again" reads
`error.reason`.

`records export --ndjson` that fails before its stream begins prints the error
line, then its `--json` error document as the last line of stderr, so medrec
reads why; stdout stays empty. `--ndjson` with `--json` is refused (exit 2),
with its document on stdout as `--json` asks, since no stream begins.

## Profiles

A storage name is a profile's own and never changes: the name the profile was
added with, or for one added since `profiles rename` came, that name and 16
random hex digits (`storage_name` in the config). So a profile removed and
added again, or a config made anew, starts signed out.

`profiles leftovers` lists what is kept that no profile in this config has, and
`--remove <STORAGE_NAME>` deletes one after asking. Another `--config` of yours
may still use a listed one.

`medrec refresh` finds a source's login by the profile's name. After a rename,
bind the source again: `medrec --profile <FOLDER> refresh add --source <ID>
--provider-profile <NEW NAME>`.

`auth logout` removes the session, then the browser profile. `profiles remove`
starts with the browser profile and, while Chrome is open on it, removes
nothing. `auth reset` removes the sessions of every `--config`: they share one
vault. The donor portal is not told of a removal.

### Upgrading to 0.3.0

Nothing to do for sign-ins. Scripts change where they relied on one of these:

- `auth-reset/v1` counts what went as `entries_removed`, with
  `ended_at_provider: false` and a `remedy`. `sessions_removed`, the same count,
  is still there and deprecated: it goes at the next minor version.
- A command that nobody watches no longer waits for ever for the keychain:
  without a terminal it ends after 60 seconds with exit 3 (`key_not_read`).
  `ONEBLOOD_KEYCHAIN_WAIT` sets another wait in seconds, `0` for none. At a terminal
  nothing changes.
- A missing, unknown or malformed `--profile` has a reason in the JSON error:
  `profile_required`, `profile_unknown`, `profile_invalid`. Exit 2, as before.
- `records export --ndjson` without `--json` that fails before its stream begins
  ends stderr with its error document.
- New: `auth key`.

Going back to 0.2.0 needs nothing: the config and the vault are as 0.2.0 left
them.

### Upgrading to 0.2.0

Nothing to do for sign-ins: the profiles you have keep their names,
sessions, browser profiles and settings. Scripts change where they relied on one of these:

- `ONEBLOOD_PROFILE` is not read. Pass `--profile`.
- `profiles add` and `profiles remove` print `profile-change/v1`.
- `profiles add` of a configured profile is exit 2 (it was 0), and `profiles
  remove` of one that is not is exit 2 (it was 4). A setup step that may run
  twice checks `profiles list --json` first.
- A keychain that is out of reach (the process outlived its login session, or
  runs with another HOME) is exit 5 (it was 1), with `error.reason`
  `keychain_unreachable`. A vault key that was not given is exit 1 as before,
  now with `error.reason` `key_not_read`.

Going back to v0.1.1 works until a profile is added or renamed. After that
v0.1.1 refuses the config (exit 1, "was written by a newer version") and
changes nothing. Before going back, remove each profile added since and rename
each renamed one back, with this release. A profile removed for this is added
and signed in again there.

## OneBlood's terms and automated access

OneBlood's website Terms & Conditions (oneblood.org/terms-and-conditions.html,
last updated November 2023) do not mention scripts, bots, scraping or
automated access either way. They say you may not reach parts of the site
you are not authorized for, that the terms can change at any time without
notice, and that you use the site at your own risk. The site's `robots.txt`
asks crawlers to stay out of `/donor-portal/`; `oneblood` is not a crawler,
but it does read your own account's data behind that sign-in with a
program rather than a browser. It reads only what your own sign-in shows
you, one request at a time and spaced apart, never writes anything, and
never signs in for you. Whether that suits you under OneBlood's terms is
your call; OneBlood could change its terms or its portal at any time.

## Privacy

Readings stay on your machine: `oneblood` prints them or pipes them to your
own records store, and contacts no server but oneblood.org (and GitHub for
`self-update`). The repository holds no personal data; its fixtures are
synthetic.

## License

Copyright (C) 2026 piekstra. Licensed under the GNU Affero General Public License, version 3 only (AGPL-3.0-only); see LICENSE. Releases up to and including v0.1.1 were published under MIT OR Apache-2.0.

# Changelog

## 0.2.0

- **Breaking: every command that uses a sign-in names its profile with
  `--profile`.** `ONEBLOOD_PROFILE` is no longer read. Without the flag it is exit 2,
  listing the configured profiles, before the keychain is read or a request
  made.
- **Breaking: `profiles add` and `profiles remove` print `profile-change/v1`**
  (`action`, `name`), not `profile-add/v1` and `profile-remove/v1`. Adding a
  configured profile is exit 2 (was 0 with `added: false`), and removing one
  that is not is exit 2 (was 4).
- **Breaking: a keychain that is out of reach is exit 5 (was 1)**,
  `error.reason` `keychain_unreachable`: the process outlived its login session,
  or runs with another HOME. A vault key that was not given is exit 1 as before,
  now with `error.reason` `key_not_read`.
- `profiles rename <FROM> <TO>`: the profile stays signed in. `profiles
  leftovers` lists what is kept that no profile in the config has; `--remove
  <STORAGE_NAME>` deletes one after asking. A profile added from now on keeps
  what it has under a storage name of its own, so one removed and added again
  starts signed out.
- `auth login` reads the vault's key before the window opens or stdin is read,
  and stores nothing for a profile that was removed meanwhile.
- Cookies the site changes are written back under a lock, and not for a profile
  that was removed meanwhile.
- `auth logout` leaves the browser profile in place when the session could not
  be deleted. `profiles remove` starts with the browser profile, and removes
  nothing while Chrome is open on it or the keychain is out of reach.
- `auth reset` says that it covers every `--config` and that the donor portal is not told.
- Two oneblood commands that change the config at once both land.
- cli-common v0.56.0 and medical-common v0.6.17. Building needs Rust 1.89.

Upgrading and going back: README, "Upgrading".

## 0.1.1

- The repository moved to own-your-health/oneblood-cli. `self-update`
  and `info` name the new owner, and medical-common is fetched from
  own-your-health/medical-common (same v0.6.2 tag).
- The FHIR identifier systems are unchanged
  (`https://github.com/piekstra/oneblood-cli/fhir/tag` and `…/fhir/donor-id`):
  records already in medrec carry them, and medrec matches a Patient by its
  identifier's system and value.

## 0.1.0

- `oneblood`: a OneBlood donor's blood type and per-donation readings
  (cholesterol, blood pressure, pulse, temperature, hemoglobin) from the
  donor portal, read-only.
- `profiles list|add|remove`; every portal command takes `--profile`.
- `auth login --browser` signs in through a Chrome window in the profile's
  own browser profile; `auth status|logout|reset`.
- `patients list` (patient-list/v1), `records export --ndjson`
  (records-stream/v1, for `medrec import --from oneblood`),
  `donations list` (donation-list/v1), `readings list` (reading-list/v1),
  `api GET <PATH>`, `config path|show`, `info`, `completions`,
  `self-update`.

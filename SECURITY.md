# Security

Report a vulnerability privately through GitHub's "Report a vulnerability"
(Security tab), not in an issue.

## What oneblood touches

- Contacts no server except GitHub, for `self-update`, and
  `https://www.oneblood.org`: for `auth login`, a Chrome window the donor
  signs in through and one read that checks the session before it is
  stored; for a command run with `--profile`, the donor's own reads. Every
  request is a `GET` of the portal's own JSON under
  `/api/invita/mobileuser/resource`, one at a time and spaced apart, with a
  30-second limit and no redirect followed. Every URL is built from that
  fixed origin. `ONEBLOOD_BASE_URL` replaces it for tests only: it is
  refused unless it is a plain `http` origin on 127.0.0.1, localhost or
  `[::1]`, `ONEBLOOD_KEYCHAIN_SERVICE` names a test service
  (`piekstra.oneblood.<suffix>`) and `XDG_CONFIG_HOME` is set away from
  `~/.config`, so a session the owner stored is never sent anywhere but
  OneBlood. `oneblood api` is held to the same: a `GET` of a portal data
  path, refused before anything is sent when it names the sign-in paths or
  an action.
- A cookie the site changes is written back to the profile's session once
  the command has read what it needed, unless a newer sign-in replaced the
  stored session meanwhile. A failed write-back is a warning on stderr.
- Stores one credential per profile, its portal session: the `Cookie`
  header, the browser's user agent and the capture time, as the vault entry
  `<storage name>/session`. The vault (`pk_cli_auth::vault`) is encrypted
  owner-only files under `~/.config/oneblood/vault/`, with one key in the
  keychain (service `piekstra.oneblood`, account `vault-key`). A session
  never goes on a command line or into a log.
- Keeps one Chrome profile per oneblood profile for `auth login --browser`:
  `~/Library/Application Support/piekstra.oneblood/browser-profile-<storage name>`
  (under `$XDG_DATA_HOME` on Linux), owner-only (`0700`; a launch is refused
  otherwise). `--fresh-profile` signs in without it.
- `auth logout --profile <NAME>` removes the profile's session, then its
  Chrome profile. With Chrome open on it the session is gone, the Chrome
  profile stays, and the command is an error. `profiles remove <NAME>` starts
  with the Chrome profile and, with Chrome open on it, removes nothing. Neither
  needs the vault's key. With the keychain out of reach both stop with nothing
  removed. The donor portal is not told: the session ends there by itself.
- `profiles leftovers` lists what is kept under a storage name that no profile
  in the config has, and `--remove` deletes it after asking. `auth reset`
  removes every session and the vault key, for every `--config`, since all of
  them share the vault.
- Every write and removal of a session holds one lock,
  `~/.config/oneblood/token-refresh.lock`. Cookies are not written back for a
  profile that was removed meanwhile.
- A keychain dialog that is denied stops `auth login` before
  the window opens or stdin is read, with nothing changed.
  While it is open, the command waits at a terminal; without one, it ends after
  60 seconds with exit 3 (`key_not_read`), and `ONEBLOOD_KEYCHAIN_WAIT` sets another
  wait.
- Writes a file only for `records export -o`, and only against a test's
  loopback server: real records stream to stdout.
- The config file holds the profile names and their storage names. The first
  storage name written to it leaves a copy of the file as it was beside it,
  `config.json.before-storage-names` (owner-only), for going back to a release
  before.

## What oneblood never does

- Writes to OneBlood: no appointment, account or sign-out request.
- Signs in by itself: the donor's password and code are typed (or filled)
  on OneBlood's own page, never passed to oneblood.
- Sends readings anywhere: the output goes to stdout or a file you name.

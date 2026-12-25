# Kvittert on one server

For use by an organization, on one server with Docker. `compose.yaml` runs Caddy, which gets certificates
from Let's Encrypt and is all that can be reached from outside (ports 80 and 443), the server, PostgreSQL, and
a backup of it every night. People sign in at the organization's own provider, at Google, Microsoft or GitHub,
or with a username and password at Dex, which can run here too.

| File                        |                                                                |
| --------------------------- | -------------------------------------------------------------- |
| `.env.example`              | The settings. `up` makes `.env` of it                          |
| `up`                        | Checks the settings, starts the stack, or brings it up to date |
| `update`                    | Runs a new image from a registry, if there is one              |
| `systemd/`                  | A timer that runs `update` every five minutes                  |
| `restore`                   | Puts the database back as it was in a backup                   |
| `dex-user`                  | Adds and removes who signs in with a username and password     |
| `backup/backup`             | What makes the backups                                         |
| `caddy/Caddyfile`           | The proxy                                                      |
| `app-role.sql`              | The server's own role and database, which `up` makes           |
| `cosign.pub`                | The public key that images from a registry are signed with     |
| `../../scripts/deploy`      | Builds the image here, and deploys it and the commit by SSH    |
| `../../scripts/publish`     | Builds the image here, signs it, and pushes it to a registry   |
| `../../scripts/cosign-key`  | Makes the keys that `publish` signs with, once                 |
| `../../scripts/pin-images`  | Updates the images that are pinned, by version and digest      |
| `../../scripts/server-test` | Tests all of it on this machine                                |

## What it takes

- **A server** with Linux, Docker Engine 27 or later with its Compose plugin 2.30 or later, Git, and SSH for
  someone who may use Docker. What Docker itself offers is new enough; what comes with the system may not be.
  1 CPU, 2 GB of memory and 20 GB of disk are enough.
- **Ports** 80 and 443 (TCP) open from the internet, also for Let's Encrypt, which looks there before it gives
  a certificate. Keep the rest closed but SSH. Something else that has these ports, such as Årshjul's own Caddy,
  cannot be on the same address: use a server of its own, or a second address, and set `HTTP_PORT` and
  `HTTPS_PORT` in `.env` of each to its address and port, as `203.0.113.7:80`.
- **A DNS name**, such as `kvittert.example.com`, with an A record of the server's address. Add an AAAA
  record only if the server can be reached by IPv6: Let's Encrypt prefers it.
  [Other names](#other-names) can lead to it.
- **A client at one or more sign-in providers**: the organization's own, Google, Microsoft or GitHub. Each is
  confidential, for the web, with the redirect URI `https://kvittert.example.com/auth/callback`, and at the
  organization's own also the post-logout redirect URI `https://kvittert.example.com/signed-out`.
  [Below](#clients-at-the-providers) is how to register one at each. A provider is on only when its
  client ID and secret are set: leave the others empty to use only the organization's own. Or have
  [usernames and passwords](#usernames-and-passwords-dex) here, which needs no client.

## Clients at the providers

With `kvittert.example.com` as the name. For a parents' council, Google alone will often do, or Google and Microsoft.

- **Google**: in the Google Cloud console, under _APIs & Services_, configure the OAuth consent screen (_Google
  Auth Platform_) with the audience _External_, and publish it, as otherwise only those named as testers can sign
  in. Make an OAuth client ID of the type _Web application_, with the redirect URI.
- **Microsoft**: in the Microsoft Entra admin center, under _App registrations_, register an application for
  _Accounts in any organizational directory and personal Microsoft accounts_, with the redirect URI of the platform
  _Web_. Make a client secret under _Certificates & secrets_, and note when it expires. For a work or school account
  in `OPERATOR_EMAILS`, also add the optional claim `xms_edov` to the ID token, under _Token configuration_, _Add
  optional claim_: without it, Microsoft does not vouch for the email.
- **GitHub**: under _Settings_, _Developer settings_, _OAuth Apps_, make an OAuth app with the redirect URI as its
  _Authorization callback URL_, and generate a client secret.
- **The organization's own** (OpenID Connect): register the post-logout redirect URI too. For one tenant of
  Microsoft Entra ID, the issuer is `https://login.microsoftonline.com/<tenant>/v2.0`. An email in `OPERATOR_EMAILS` counts only
  if the provider sends `email_verified` as true, which Entra does not: make the organization with another
  provider, or have Entra by `MICROSOFT_CLIENT_ID` instead.

An invitation works with any account at any of them. An email in `OPERATOR_EMAILS` counts as
[the README](../../README.md#configuration) tells.

## The first time

1. From a clean working tree of this repository, on a machine with Docker:

   ```sh
   scripts/deploy me@kvittert.example.com
   ```

   It builds the image, sends it with the commit to `~/kvittert` on the server, and ends by telling what to
   fill in. Nothing is started yet.

2. On the server, fill in `~/kvittert/deploy/server/.env`: the DNS name, the providers, and in `OPERATOR_EMAILS`
   who is to make the organization. Put the secret of each client in its file in
   `~/kvittert/deploy/server/secrets/`, such as `google-client-secret`, which are empty.

3. Start it:

   ```sh
   ~/kvittert/deploy/server/up
   ```

   It ends with the address, and tells if the provider does not answer, if there is no certificate yet, or if
   no backup is made. Sign in as one of `OPERATOR_EMAILS`, and name the organization. You are then its
   administrator, and invite the others with links from the page _Personer_, the treasurer too. Nobody else
   has access, whatever they sign in with.

`.env` and `secrets/` are in no commit, and stay as they are when a new version is deployed. Only who owns them
can read them, and administrators of the server. `up` makes the passwords of the database in `secrets/`.

The server connects to PostgreSQL as a role of its own, `kvittert`, which owns its database and all in it, but is
no superuser: it cannot reach other databases, make roles or run programs on the server. The backups are made as
that role too. The superuser, `postgres`, is for `up` and `restore`, and never goes into the server's database,
where what the server could have put in its way would run as the superuser.

## Who gets in, and staying in

Someone is known by the account they sign in with, at its provider. The same person at another provider is
someone else, who needs an invitation of their own. **Nothing here lets anyone in if no administrator is left**,
not `OPERATOR_EMAILS` either, once someone has come to an organization. So have two administrators, best at different
providers, and make new invitations, and have them used, before you:

- turn off a provider that an administrator signs in with;
- change `APP_HOST` with `DEX=1`, which makes all who sign in at Dex someone else;
- remove someone with `dex-user remove` to add them again: use `dex-user password` for a new password.

## Moving what was tried first

What was recorded in the stack of the repository's `compose.yaml` can go on here. Do it before you make the
organization here, as it replaces all that is here, and with the same version here as there, or a newer one. Who
signs in there does not exist here, so take an invitation along:

1. There, sign in as an administrator, and on the page _Personer_ make a link for yourself, as _Kasserer_ and
   _Administrator_. Keep it, and do not open it. It can be used for 7 days.
2. Back it up: `docker compose exec -T postgres pg_dump -U kvittert -Fc kvittert >kvittert.dump`. It has all the
   accounts and receipts: treat it as a secret, and delete it afterwards.
3. Copy it to this server, once `up` has started it, and restore it: `./restore kvittert.dump`.
4. Open the link with this server's name instead of `http://kvittert.localhost:8390`, and sign in as you will from
   then on. Then remove those of the trial on the page _Personer_, and invite the others.

If the link has expired by then, nobody gets in: do all of it again, with a new one.

## Other names

Other DNS names can lead to the application, such as a shorter one, or one in another language:

1. Point each at the server, with a CNAME record of the name in `APP_HOST`, or an A record as it has.
2. List them in `.env`, separated by spaces, and run `./up`, which tells if one has no certificate yet:

   ```sh
   APP_ALIASES="accounts.example.com xn--rsregnskap-05a.example.com"
   ```

Caddy gets a certificate for each, and sends browsers on to the same page at `APP_HOST`, which is the name they
then show. Sign-in is at that name alone, so the providers need no other redirect URI.

A name with other letters than a to z is written as in DNS, both there and here: `årsregnskap.example.com` is
`xn--rsregnskap-05a.example.com`. `python3 -c 'print("årsregnskap".encode("idna").decode())'` tells how. In browsers,
people write it as it is.

## Usernames and passwords (Dex)

For the few who cannot sign in with any of the providers, [Dex](https://dexidp.io) can run here, with people
and passwords you add. Try the others first: anyone can make a Microsoft account, and a Google account, with
the email address they already have, and then nobody here has to keep their password or give them a new one.
There is no "forgot password": you set a new one for them.

Dex is then the organization's provider, on the same name, at `https://kvittert.example.com/dex`, behind
Caddy, so it needs no other DNS name or certificate, and no client to register. The server itself reaches it on
a network of the two, which has no way out: Dex reaches neither the internet nor PostgreSQL. Dex can reach the
server there too, but only as anyone can through Caddy. `OIDC_ISSUER` is to be empty: there can be one
organization's provider only, and `up` refuses both.

1. Set `DEX=1` in `.env`. Its button says _Logg inn med brukernavn og passord_ (_Sign in with username and
   password_ in English); set `DEX_NAME` to have _Logg inn med_ and that name instead, in either language.
   Run `./up`, which makes the secret of its client and starts it.
2. Add people:

   ```sh
   ./dex-user add kari@example.com "Kari Nordmann"
   ```

   It asks for the password twice, or makes one and tells it if you give none. Give it to them as safely as
   you would any other. The email is what they sign in with.

3. Send them the link of an invitation, from the page _Personer_, which they open and sign in from. Who is to make
   the organization is in `OPERATOR_EMAILS` instead: Dex vouches for the emails you give it.

- **A new password**: `./dex-user password kari@example.com`.
- **Remove someone**: `./dex-user remove kari@example.com`. They can no longer sign in, but what they have
  signed in to lasts until it ends: remove them on the page _Personer_ too.
- **Who there is**: `./dex-user list`.

Each change starts Dex again, which takes a second, and not the rest. The people are in `dex/users`, with
hashes of their passwords (bcrypt), from which `dex/config.yaml` is written: neither is to be edited by hand,
and neither is in a commit. What Dex keeps itself, sessions and keys, is in the volume `dex`, and needs no
backup: lost, those signing in at that moment start again. Dex does not limit how often a password may be
tried, so give them long ones, as `dex-user` makes. Dex comes in a new version with the commits, as
Caddy and PostgreSQL do. Its pages are in English. To stop using it, empty `DEX` and run `./up`; the people
stay in `dex/users` for another time.

## Updating itself from a registry

Instead of `scripts/deploy`, the image can come from a registry, such as a private one at ghcr.io. The server
then looks for a new image every five minutes, and all it takes to update it is to push one. Nobody has to reach
the server by SSH for that. A DigitalOcean droplet with Ubuntu LTS does well; use a Cloud Firewall for the
ports, as those that Docker publishes go past `ufw`.

Each image is signed as it is pushed, with a key that only the machine that pushes has, and the server runs
none that is not signed with it: a token that can push to the registry is not enough to run something on the
server. The signature is checked with [cosign](https://docs.sigstore.dev/cosign/), which runs in a container of
a version pinned here, and is pushed beside the image, not to Sigstore's public transparency log, which would
make it known that the image exists.

1. **The keys**, once, on the machine that pushes:

   ```sh
   scripts/cosign-key
   ```

   It asks for a password, and makes `~/.config/kvittert/cosign.key`, the private key, which is encrypted
   with it, and `deploy/server/cosign.pub`, the public key, which you commit. Keep a copy of the private key
   and of its password, apart from each other, as with other secrets. If it is lost, make new ones, commit the
   new public key and send it to the server (step 4) before you publish with the new key.

2. **Two tokens at GitHub**: ghcr.io takes only classic personal access tokens. For the machine that pushes,
   make one with `write:packages`. For the server, whose Docker keeps it in clear text in
   `~/.docker/config.json`, make one that can read this package and nothing else: a classic token can only be
   limited by scope, not by package, so it is made by an account of its own.
   1. Make a GitHub account for the server, such as `kvittert-server`, with an email of yours, and
      two-factor authentication. It has no repositories, and is in no organization.
   2. On the package's page at GitHub, under _Package settings_, _Manage access_, add that account with the
      role _Read_.
   3. Signed in as that account, make a classic token with `read:packages` alone, under _Settings_,
      _Developer settings_, _Personal access tokens_, _Tokens (classic)_.

   Note when they expire: without a valid one, the server goes on as it is, but gets no updates. Run
   `docker login ghcr.io -u <account>` on each with its token as the password. If Docker keeps logins in a
   credential store, as Docker Desktop does, cosign cannot reach it from its container: set
   `COSIGN_DOCKER_CONFIG` to a directory of its own whose `config.json` has the login, as
   `{"auths": {"ghcr.io": {"auth": "<base64 of account:token>"}}}`, in the environment of `scripts/publish`, or
   in `.env` on the server. A droplet with Docker from docker.com has no credential helper, so `docker login`
   writes the token to `~/.docker/config.json`, which is what `up` reads; if `"credsStore"` is there,
   `up` tells to set `COSIGN_DOCKER_CONFIG` and runs nothing new.

3. **Push the image**, from a clean working tree, after `scripts/check`:

   ```sh
   scripts/publish ghcr.io/owner/kvittert
   ```

   Add `linux/arm64` after the name for such a server. It asks for the password of the key, or takes it from
   `COSIGN_PASSWORD`. See at GitHub that the package is private, as new ones are.

4. **Send this directory** to the server, with `cosign.pub`, as whoever is to run it there and may use Docker:

   ```sh
   git archive HEAD deploy/server | ssh me@kvittert.example.com 'mkdir -p kvittert && tar -x -C kvittert'
   ```

5. **Start it** on the server with `~/kvittert/deploy/server/up`, which makes `.env` and tells what to fill
   in, as above. Set `APP_IMAGE=ghcr.io/owner/kvittert:stable` too, and run it again. The public key is
   `cosign.pub` in this directory, or where `COSIGN_PUBLIC_KEY` in `.env` says.

6. **Turn on the timer** on the server, with the name of that user after the `@`:

   ```sh
   sudo cp ~/kvittert/deploy/server/systemd/* /etc/systemd/system/
   sudo systemctl daemon-reload
   sudo systemctl enable --now "kvittert-update@$USER.timer"
   ```

From then on, `scripts/publish` is all it takes: **what it pushes is in use within ten minutes**, after a backup
of the database. `up` pulls the image, checks that what the tag is now is signed with the key, and runs it by its
digest, which it writes to `RUN_IMAGE` in `.env`; `update` leaves it to `up`. An image that is not signed with the
key is not run: what runs goes on, and `update` fails each time until there is one that is, or `APP_IMAGE` is
set to another. Nor is one published before the one that runs, by when it was signed: a token that can push
could otherwise push an older signed image as `stable` again, with the flaws it had. `scripts/deploy` sends its
image over SSH, and nothing of it is checked.

- **See how it went**: `journalctl -u 'kvittert-update@*'`. `systemctl --failed` lists it as long as
  something is wrong, such as a token that has expired: run `docker login` on the server with a new one. If a
  new version does not start, the application is away until someone sees to it, so have a service watch
  `https://kvittert.example.com/readyz`.
- **Update at once**: `~/kvittert/deploy/server/update`.
- **Go back, or stay at a version**: set `APP_IMAGE` to the tag of its commit, such as
  `ghcr.io/owner/kvittert:1a2b3c4`, and go on as under [Running it](#running-it) with `./up`, or
  `./up --allow-older` if it was published before the one that runs. Set it to
  `stable` again and run `./up` to follow new versions, once there is one that works. A tag that is another
  image than the one that runs, as after `update` found one that is not signed, is checked again at each `./up`.
- **Pause it**: `sudo systemctl disable --now "kvittert-update@$USER.timer"`, and `enable --now` to go on.
  An application that is stopped with `docker compose stop` is left so too.
- **What is in this directory is not in the image**: if a new version has changes in `deploy/server`, do step 4
  again and run `./up`, before pushing the image. That is also how new versions of Caddy and PostgreSQL come. If
  `systemd/` has changed, do step 6 again.

## Running it

Commands are for the server, in `~/kvittert/deploy/server`.

- **Update**: unless it [updates itself](#updating-itself-from-a-registry), check out the version to have, and
  run `scripts/deploy me@kvittert.example.com` again. The database is backed up before the new version
  starts. The application is away for some seconds.
- **Go back to an earlier version**: if the database has changed since, the earlier version will not start with
  it. Deploy that version, which then tells that it does not start, restore the backup that was
  made as it was replaced, and run `./up`. **What was entered since the update is lost**, but for in the backup
  that `restore` makes.
- **Change settings**: edit `.env` or what is in `secrets/`, and run `./up`. Who has access is on the page
  _Personer_, not here. `OPERATOR_EMAILS` says who may make organizations, and is not to be empty. Those named
  can sign in. Of an organization where they are not on that page, they see only its name, when it was made, how
  many receipts it has, and how much room those take. They can change its name.
- **Let others in**, such as the parents of another school: as one of `OPERATOR_EMAILS`, go to _Alle regnskap_,
  make one for them, and send the link to who is to run it. You have no access to it in the application, but
  who has the server can read the database and its backups: agree with them on how their data is handled,
  and tell them what you see and can change.
  Backups are of all organizations at once, and `restore` puts all of them back.
- **Let an organization back in**, if all its administrators have lost their access: make a link for a new one with
  `docker compose exec app /kvittert invite-administrator 'FAU Solbakken' 'Kari Nordmann'`, and send it to them
  alone. It works once, within 7 days, also for who is a member already. First make sure, some other way, that
  they are who the organization wants: whoever uses it gets to see and run all of its accounts. The others there
  see on the page _Personer_ that it came from you.
- **See how it is**: `docker compose ps`. All are to be `healthy`. If `backup` is not, there is no backup of the
  last day, and `docker compose logs backup` tells why. `https://kvittert.example.com/readyz` answers 200
  while the application and its database work, for a service that watches it.
- **Caddy** runs as a user of its own (10001), not root, with no capabilities, and can write only its volumes
  `caddy-data` and `caddy-config`, which `up` gives to that user.
- **Logs**: `docker compose logs -f app`, or another service. Docker keeps 50 MB of each. Requests are not
  logged, also not as they fail, as the links of invitations are secrets.
- **Update Caddy, Dex and PostgreSQL**: their versions are in `compose.yaml`, so they come with the commits. The
  first number of PostgreSQL is not to be raised without more: the new one cannot read the data of the old.

## The images of others

The images of Caddy, Dex, PostgreSQL and cosign, and those the server is built from, are pinned by version and
digest, so that nothing changes here unless a commit changes it, also if a tag is moved or a registry is
broken into. **So they get their fixes, also of security, only as you publish or deploy.** `scripts/publish` and
`scripts/deploy` first run `scripts/pin-images --release`, which pins the newest version of each line, and stop
if anything changed: look at `git diff`, run `scripts/check`, commit, and run them again.
`--skip-image-updates` goes on without, as to publish a fix of the application at once. A line is the same major
version for Caddy, Dex, PostgreSQL (whose data a new major version cannot read) and Node.js, and the same major
and minor version for the rest, which only takes their fixes; Playwright follows `ui/package.json` instead. A new
major or minor version beyond that is raised by hand. Publish at least once a month, and at once when one of them
has a fix of security that matters here.

## Backups

Every night at `BACKUP_AT`, and as soon as it runs again if it was off then, the database is written to
`~/kvittert-backups`, and kept for `BACKUP_KEEP_DAYS`. It holds all there is: the accounts,
the receipts, and who has access. Treat the backups as secrets.

**They are on the same disk as what they are backups of.** Have them somewhere else too, such as by copying them
from another machine each day:

```sh
rsync -a me@kvittert.example.com:kvittert-backups/ kvittert-backups/
```

or with the backups of the whole server that most providers offer. Keep a copy of `.env`, of the
`secrets/*-client-secret` files and, with Dex, of `dex/users` with your other secrets.

To go back to a backup:

```sh
./restore ~/kvittert-backups/kvittert-20260120T021500Z.dump
```

It asks first, stops the application meanwhile, and backs up what is there now, so that it can be undone the
same way. A file that is not whole changes nothing. Try it now and then.

**Who had access then has it again**: people removed since are back, and invitations used or withdrawn since work
again until they expire. Look at the page _Personer_ after each restore.

**Restore only backups of your own.** A backup is SQL, which `restore` runs. It runs as the server's role, not
as the superuser, but what is in a backup from someone else could still be anything in the database.

**On a new server**, if the old one is lost: deploy to it as the first time, with the same `.env` (but empty
`BACKUP_DIR`, `BACKUP_USER` and `RUN_IMAGE`), the client secrets and `dex/users` in place before the
first `up`, then copy the latest backup there, and restore it. Point the DNS
name at the new server before `up`, for the certificate. The version is to be the same or newer.

## Removing it

`docker compose down -v` removes the application and **all its data**. The backups stay. Accounts are to be kept
for five years: print them, and keep the last backup.

## Testing it

`scripts/server-test` deploys the working tree with `scripts/deploy` to a throwaway server in a container on
this machine, with Dex as the organization's provider and Caddy's own certificates instead of Let's Encrypt's.
It signs in with a browser, also with a username and password at Dex of `DEX=1`, and tries updating, also from
a registry with signed images and refusing those that are not, the server's own role in the database, backups,
restoring and new secrets. It removes everything after
(`KEEP=1` leaves it), and is part of `scripts/check`.

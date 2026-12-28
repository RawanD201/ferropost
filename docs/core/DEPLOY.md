# Images, install and update

Part of the [core's guide](../../core-rs/README.md).

`install.sh` and `update.sh` run `images.sh get`, which downloads the
images GitHub published for the checkout (`core`, `postfix`, `dovecot` and
`rspamd`), or builds them on the server when there are none
(`docker compose build <name>`).

`.github/workflows/images.yml` publishes them as
`ghcr.io/rawand201/ferropost/<name>` for amd64 and arm64 on pushes to `main`,
the core once the Rust tests pass. The tag is a hash of the committed files
the image is made from (`images.sh key <name>`), so a server only gets images
of its own code. With local changes to those files, or with
`FERROPOST_BUILD=1`, it builds instead. The workflow rebuilds every image
weekly under the same tags, for security updates in the base images; run it
by hand with `force` to do so at once.

`Dockerfiles/core/Dockerfile` has four stages:

- **console:** `pnpm install --frozen-lockfile` and `pnpm build` (Node 26,
  pnpm 12.28.0). Dependencies' install scripts stay off; the list is in
  `core/frontend/pnpm-workspace.yaml`, as pnpm stops an install on scripts
  nobody decided on.
- **dependencies:** the packages the core uses, compiled against empty crates,
  so that a code change recompiles only the workspace.
- **core:** a static musl `ferropost` (`cargo build --release --locked`).
- **runtime:** Alpine with supervisord running `ferropost`, fail2ban and
  crond.

The build context is the repository root, which on a server also holds the
mail, the databases, the keys and `.env`; `.dockerignore` is an allowlist of
the files the image copies. Compose names the images `ferropost/<name>:local`
with `pull_policy: never`: it builds one when it is missing and never
pulls it itself, so only `images.sh` can bring in a published one.
`update.sh` gets every new image (mail services and core) while the old
containers keep running, so a failed download or build stops nothing, then
restarts. Before
stopping anything it tags the images being replaced as
`ferropost/<name>:previous`, dumps the database to `backup/` (the last three
are kept) and writes what to go back to in `backup/.rollback`. After the start
it waits for the core to answer (at most five minutes) and for every container
to stay up (at most three). If one does not, it exits with an error and prints
the commands to go back. The images kept by the update before are removed only
after a successful one.

`scripts/common.sh` holds the functions `install.sh`, `update.sh` and
`ferropost.sh` share. An update takes the newest `update.sh` and this file
first, then starts; a version from before the file existed takes only
`update.sh`, which then fetches the file itself. `ferropost.sh` lists the
commands, `scripts/ferropost/` has what they do. `ferropost backup` and
`ferropost restore` are in `backup.sh` there; a new data folder has to be
added to its `BACKUP_FOLDERS`.

`checks.yml` checks formatting, clippy, the scripts and `docker-compose.yml`
on pull requests and pushes to `main`. `tests.yml` runs the Rust and console
tests, for pull requests and before `images.yml` publishes the core.
The core's packages, compiled, stay in the registry as `core-packages`, one tag
for each set of versions, so that only the core itself is compiled for a push.
`mail.yml` runs real mail through the images and `conf/` (`tests/mail/`), for
pull requests that change one of them and before `images.yml` publishes an
image.

An older core starts on a database a newer one migrated (`migrate` leaves
migrations it does not know alone). That is safe while migrations only add
tables and columns; a migration that changes or removes one breaks going
back, and its release notes must say so.

The Dockerfile uses only classic instructions (no cache mounts): without the
buildx plugin, Compose builds with Docker's classic builder.

The scripts need Docker Compose v2 (the `docker compose` plugin, or a
standalone `docker-compose` 2 or later). `install.sh` installs Docker from
Docker's package repositories only; where that fails it stops and points to
Docker's instructions. `.env`, `ferropost.conf` and the private keys are
readable by root only; `update.sh` also applies this to older installs, so
run `docker compose` as root. Roundcube's generated `config.inc.php` and
`config.docker.inc.php` hold the database password too: readable by root and
its web server's group (82).

`ferropost fix_multi_ip` removes the dedicated IP networks from the current
`docker-compose.yml`. `ferropost multi_ip` refuses a generated file made from
another version of it: apply the IPs in the console again first.

The first build compiles every dependency; later ones recompile only
Ferropost's crates (about six minutes on two desktop cores, longer on a slow
server). The largest compiler process, for `ferropost-api`, needs about
2.5 GB of memory, so `images.sh` starts a build only with 3 GB of free memory and swap
(`FERROPOST_BUILD=1` builds anyway); an update leaves the running version in
place. This is why the release profile keeps Cargo's defaults:
thin LTO with one codegen unit needed 3.8 GB.

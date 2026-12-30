# Kanri v0.1.0

Run Kanri locally with built-in SQLite storage and a temporary browser preview.
No Rust installation, database server or Docker is needed.

## Choose a package

| Tested system | CPU | Filename suffix |
| --- | --- | --- |
| macOS 15 | Apple Silicon | aarch64-apple-darwin.tar.gz |
| macOS 15 | Intel | x86_64-apple-darwin.tar.gz |
| Ubuntu 24.04 | x86-64 | x86_64-unknown-linux-gnu.tar.gz |
| Ubuntu 24.04 | ARM64 | aarch64-unknown-linux-gnu.tar.gz |
| Windows Server 2025 | x86-64 | x86_64-pc-windows-msvc.zip |

Download the matching archive and SHA256SUMS from the same release. Compare
the listed digest with the output of `shasum -a 256 FILE` on macOS,
`sha256sum FILE` on Linux or `Get-FileHash FILE -Algorithm SHA256` in PowerShell.
Replace FILE with your archive name. Stop if the values differ.
These builds are unsigned. macOS and Windows may block unrecognized apps.

## Start

Extract the archive and open a terminal in the extracted directory. Choose a
writable database location outside the package so it survives upgrades.

macOS and Linux:

```sh
export KANRI_DB_PATH="$HOME/kanri.sqlite3"
./kanri
```

Windows PowerShell:

```powershell
$env:KANRI_DB_PATH = "$HOME\kanri.sqlite3"
.\kanri.exe
```

Open http://127.0.0.1:8080 and use Ctrl+C to stop. The address is loopback-only.
Without KANRI_DB_PATH the database is created in the current working directory.
A new database allows anonymous access until you set the first password.
Keep the server private. See the [sign-in guide](https://github.com/katayama8000/kanri#local-sign-in).
The preview exposes only part of the HTTP API. Reads may briefly lag writes.

## Upgrade

Stop Kanri. Back up the database and any adjacent -wal and -shm files together.
Extract the new package into a separate directory and start it using the same
KANRI_DB_PATH. Check your projects and issues. To roll back, stop the new
version and restore the backup in a separate directory before running the old binary.

Kanri is AGPL-3.0-only. See LICENSE, THIRD-PARTY.txt and SOURCE.txt in the package.
The matching source archive includes Cargo.lock. Build with Rust 1.90.0 using
`cargo build --locked --release --bin kanri`.

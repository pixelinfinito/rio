# Install, update and remove Rio

## Outcome

Install a verifiable Rio binary, confirm which version is running, and know how to upgrade, pin, or remove it.

## Prerequisites

- Linux, macOS, or Windows on x64 or arm64 with network access to GitHub.
- Rio currently publishes **pre-releases** only: the installer selects the newest stable release once one exists, and falls back to the newest pre-release until then.
- Building from source requires the Rust toolchain pinned in `rust-toolchain.toml`.

## Steps

### Linux and macOS

```sh
curl -fsSL https://raw.githubusercontent.com/pixelinfinito/rio/main/scripts/install.sh | sh
```

The Unix installer prints the installed version and places `rio` in `~/.local/bin`. Add that directory to your `PATH` if needed.

For the `sh install.sh` examples below, save a local copy of the script. [Download install.sh](https://raw.githubusercontent.com/pixelinfinito/rio/main/scripts/install.sh)

### Windows (PowerShell 5.1 or 7)

```powershell
Invoke-RestMethod -UseBasicParsing -ErrorAction Stop https://raw.githubusercontent.com/pixelinfinito/rio/main/scripts/install.ps1 | ForEach-Object { & ([scriptblock]::Create($_)) }
```

The installer prints the installed version and adds `%LOCALAPPDATA%\Programs\rio\bin` to your user `PATH`. Open a new terminal to run `rio`.

Save a local copy to pass options such as `-NoModifyPath` or run `.\install.ps1 -Uninstall`. [Download install.ps1](https://raw.githubusercontent.com/pixelinfinito/rio/main/scripts/install.ps1)

### Pin a version, change directory, or use a mirror

- **Pin a tag or custom install directory:** pass `--version TAG --install-dir DIRECTORY` to `install.sh` (or `-Version TAG -InstallDir DIRECTORY` to `install.ps1`), substituting actual values.
- **Environment equivalents:** `RIO_VERSION` and `RIO_INSTALL_DIR` work too; CLI flags take precedence.
- **Upgrade or downgrade:** re-run the installer with the target version; it replaces the binary atomically after a smoke check.
- **Mirrors and offline bundles:** set `RIO_DOWNLOAD_BASE` to an HTTPS mirror or a local directory containing the release archives and `SHA256SUMS`; checksum verification still applies.

### Build from source

Install the pinned Rust toolchain from `rust-toolchain.toml`, then run:

```sh
cargo install --path crates/rio-cli --locked
```

Builds from source archives without Git metadata can set `RIO_BUILD_VERSION` and `RIO_BUILD_COMMIT` explicitly.

### Uninstall

- **Installer uninstall:** run `sh install.sh --uninstall` or `.\install.ps1 -Uninstall` (`RIO_UNINSTALL=1`). Personal configuration is preserved by default.
- **Remove personal configuration too:** add `--purge` / `-Purge` (`RIO_PURGE=1`) only if you want personal settings deleted as well.
- **Source uninstall:** run `cargo uninstall rio-cli`.
- Repository caches (`.rio/cache`) are not scanned or removed automatically; clean them deliberately if needed.

## Expected results

- `rio --version` prints the version, target triple, and build commit.
- Installers verify each archive's `SHA-256` checksum before installing.
- To verify cryptographic build provenance of a downloaded archive, run:

```sh
gh attestation verify ARCHIVE --repo pixelinfinito/rio
```

(Substitute the actual downloaded archive filename for `ARCHIVE`.)

## Troubleshooting

- **`rio: command not found`:** confirm your install directory (`~/.local/bin` on Unix or `%LOCALAPPDATA%\Programs\rio\bin` on Windows) is on `PATH` and open a new terminal on Windows.
- **No release found:** the installer reports when no release is published; pick an existing published tag or build from source rather than guessing version numbers from examples.
- **Checksum mismatch:** stop immediately and re-download both the archive and `SHA256SUMS` from the same release.

## Next steps

[Run your first local review](review.md).

## Screenshots

![Confirm the installed version, target and commit.](../assets/cli-version.png)

Confirm the installed version, target and commit. Demo data · actual Rio renderer · [Text transcript](../assets/cli-version.txt).

![Top-level help lists the available workflows.](../assets/cli-help.png)

Top-level help lists the available workflows. Demo data · actual Rio renderer · [Text transcript](../assets/cli-help.txt).

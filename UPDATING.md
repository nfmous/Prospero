# Installed updates

Run `pwsh -File .\tools\build_release.ps1 -GitHubRepo owner/repository` to build the single distributable `dist\Prospero.exe`. The build embeds `updater.exe` and the public GitHub repository name. With no repository name, release checks are disabled.

On first launch, the release executable opens an installer. Its default location is `%ProgramFiles%\Prospero`; it offers a folder picker, a Start menu shortcut (checked by default), and a Windows startup shortcut (off by default, with a 15 second startup delay). Program Files installation requests administrator permission. After installation, it starts the installed copy as the original user. The installed program extracts `updater.exe` beside itself. Writable `data` and `sounds` live under `%LOCALAPPDATA%\Prospero`, including any folders migrated from beside the launch file. Development builds run in place.

Publish a GitHub release with a three-part version tag such as `v0.5.0` matching `Cargo.toml`, and attach the new `Prospero.exe` as an asset named exactly `Prospero.exe`. Older installed updaters require all three numeric parts, so use that format even though the current updater also accepts two-part tags. The tag must be newer than the installed version. The updater asks before downloading, requests administrator permission if installed under Program Files, shows progress and rotating status lines, then signals Prospero to exit, waits for the process to close, and replaces the installed executable. If replacement fails, it restores the previous executable.

The repository must be public for the unauthenticated release check.

## Versioned backups and recovery

Updates made by versions with backup support save the previous executable in `<install folder>\backups\v<version>\Prospero.exe`. Manual installation over an existing version does the same. An older installation without recorded version metadata is saved under `backups\legacy`. Backups of versions with built-in recovery include their updater files; older backups use the current installation's recovery helper to check for updates.

Prospero records an active run in its data folder and removes that record after a normal exit. If the previous run ended unexpectedly, the next launch offers the newest older backup. Choosing it runs that copy for this session without replacing the installed executable. The backup uses the same user data and can still offer a later GitHub update for the installed executable.

An updater shipped before backup support cannot retroactively preserve the executable it replaces. For the first upgrade from an older version, run the new installer over the existing installation to seed `backups\legacy`; later automatic updates will create versioned backups.

# Installed updates

Run `pwsh -File .\tools\build_release.ps1 -GitHubRepo owner/repository` to build the single distributable `dist\Prospero.exe`. The build embeds `updater.exe` and the public GitHub repository name. With no repository name, release checks are disabled.

On first launch, the release executable opens an installer. Its default location is `%ProgramFiles%\Prospero`; it offers a folder picker, a Start menu shortcut (checked by default), and a Windows startup shortcut (off by default, with a 15 second startup delay). Program Files installation requests administrator permission. After installation, it starts the installed copy as the original user. The installed program extracts `updater.exe` beside itself. Writable `data` and `sounds` live under `%LOCALAPPDATA%\Prospero`, including any folders migrated from beside the launch file. Development builds run in place.

Publish a GitHub release with a three-part version tag such as `v0.4.0` and attach the new `Prospero.exe` as an asset named exactly `Prospero.exe`. Older installed updaters require all three numeric parts, so use that format even though the current updater also accepts two-part tags. The tag must be greater than the version in `Cargo.toml`. The updater asks before downloading, requests administrator permission if installed under Program Files, shows progress and rotating status lines, then signals Prospero to exit, waits for the process to close, and replaces the installed executable. If replacement fails, it restores the previous executable.

The repository must be public for the unauthenticated release check.

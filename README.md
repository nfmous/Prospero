# Prospero

**Five live searches. A fraction of the overhead.**

Prospero is a focused Windows workspace for Path of Exile trade searches. Keep multiple searches open, follow live results, compare prices, and react to listings without managing a wall of browser tabs.

In our five-live-search test, Prospero used **about 65% less CPU** and **roughly 25–70% less RAM** than Brave. When minimized to the tray, it dropped to **about 140 MB RAM and near-zero CPU**. These are measurements from our setup, not guaranteed results; usage depends on the machine, searches, and page activity.

| Five live searches | Prospero | Brave |
| --- | ---: | ---: |
| CPU | ~1.3% | ~3.8% |
| RAM | ~800 MB | ~1.1–3 GB |

## Why use Prospero?

- **One workspace for your searches.** Open up to 32 trade sessions and move between a grid and a focused view. Sessions show listing prices, live status, and unread activity. New sessions are spaced out to avoid opening every trade page at once.
- **Live-search alerts you can tune.** Choose sound and flash behavior, cooldown, pulse length, pulse color, and a sound per session. Browse the included sounds, preview them, and mark favorites.
- **Prices in context.** See the latest and lowest listing prices in the sidebar. Where exchange rates are available, Prospero adds currency conversions and displays the current divine rate. Exchange snapshots can be retained for a chosen period or kept off disk.
- **Fast hideout travel.** Ctrl-click a trade session to try traveling to the cheapest suitable hideout listing. Set a maximum price in chaos or divine and choose whether Prospero should proceed when a hideout is in demand. An optional threshold-based automatic action is hidden until its in-app key sequence is unlocked.
- **Search deeper and compare sellers.** Deep Search loads up to 10 pages of matching results through the shared fetch budget. Group loaded listings by seller, see item counts, and use **Alt+Shift+T** to travel to the seller with the most matches. That shortcut also copies a stash-search regex from supported filters in the active trade search and confirms when it has been copied. Automatic copying can be disabled in Settings under Search & travel.
- **Refresh while playing.** Use **Refresh Search** or global **Ctrl+Shift+R** for the expanded trade. Repeat a teleport to the same seller to click Travel again and highlight the listing. Trade status appears in a transparent toast over the foreground Path of Exile window.
- **Shopping lists.** Use the Import menu for PoB, PoB2, `pobb.in`, or Better Trading exports, or use Add Item for a trade link. Name a PoB import or leave the name blank for the next “PoB Import N” folder. Organize items in nested folders with drag and drop. Choose modifiers, open a base-only search with Ctrl+click, mark items acquired, and edit links. Lists and folders are saved locally by game.
- **Problem reports.** The small red Report button at the bottom right opens a 512-character form for reporting features that do not work. Reports are sent only when you choose Send report and allow reporting.
- **Optional modifier reports.** If a modifier cannot be matched, an inline Report button can send its wording and item context to the Prospero collector so it can be fixed. Prospero asks for consent on the first launch with this feature and sends nothing automatically. Reports exclude webpage content, account names, trade links, full builds, and activity outside the program. Declining can be reconsidered from the Report button.
- **Reusable loadouts.** Save all, selected, or checked searches as a named loadout. Give loadouts categories, icons, and colors; open one alongside current sessions or replace them.
- **Flexible session behavior.** Restore sessions on launch, optionally restart live searches, keep only live searches, and set a global or per-session trade view scale.
- **Tray support.** Closing sends Prospero to the tray by default. Turn off **Settings → Close to tray** if you prefer to exit. Hidden trade views are suspended while Prospero is in the tray.

Prospero uses the Microsoft Edge WebView2 runtime for trade pages. It does not require you to keep a separate Chrome, Firefox, or Brave window full of trade tabs open.

## Install

Prospero is currently built for **Windows** and requires the **Microsoft Edge WebView2 Runtime**.

1. Download the release asset named `Prospero.exe` once a release is published.
2. Run it normally. The executable doubles as the installer and the app.
3. Choose an installation folder. The default is `%ProgramFiles%\Prospero`; Windows will request administrator permission for that location.
4. Leave **Add Prospero to the Start menu** checked if you want a shortcut. **Start with Windows** is off by default; enabling it starts Prospero after a 15-second delay.

The installed directory contains `Prospero.exe` and an extracted `updater.exe`. Your writable settings, sessions, exchange data, and sounds live under `%LOCALAPPDATA%\Prospero` so Prospero does not need to run as administrator. The installer can bring existing `data` and `sounds` folders beside the launch file into that user data folder.

## Updates

When a public GitHub release source has been configured, Prospero starts its companion updater at launch. If a release tag is newer than the running version and the release contains a `Prospero.exe` asset, the updater shows the release notes for each newer version and asks before installing it. During an approved update it shows download progress, closes Prospero, waits for the process to exit, and replaces the installed executable. A Program Files update requests administrator permission. If replacement fails, the previous executable is restored.

Supported updates also keep a versioned copy of the original executable and updater in the installation's `backups` folder. If Prospero did not close normally, its next launch can offer an older backup for that run while leaving the installed version in place. The fallback can still detect a newer release. See [UPDATING.md](UPDATING.md) for backup layout and the first-upgrade limitation.

Official release builds are configured to check `nfmous/Prospero`. Local builds made without a repository name have release checks disabled. See [UPDATING.md](UPDATING.md) for release packaging and version-tag requirements.

## Build from source

Requirements: Windows, Rust with Cargo, PowerShell 7 (`pwsh`), and the dependencies in `Cargo.lock`. The release script uses Cargo's offline mode, so fetch dependencies first on a machine that has network access.

```powershell
cargo fetch
pwsh -File .\tools\build_release.ps1 -GitHubRepo owner/repository
```

The distributable is `dist\Prospero.exe`. Omit `-GitHubRepo` for a local build with release checks disabled.

### Local development build

```powershell
pwsh -File .\tools\build_dev.ps1 -Check
.\dev\Prospero.exe
```

This builds a separate `dev\Prospero.exe` and runs the Rust and embedded JavaScript checks. The dev app uses its own `dev\data` and `dev\sounds`, so testing does not change an installed copy or the release build. Omit `-Check` for a faster rebuild. Run `pwsh -File .\live.ps1` to rebuild and restart the dev app when Rust source files change.

The dev build also appends trade-result, request, and live-stream events to `dev\data\trade-trace.jsonl`. Each event includes UTC time, trade window, and live or standard source. Request events include status, duration, and available rate-limit headers; stream events show connections, errors, closes, and message sizes. To compare windows minute by minute, run `node .\tools\analyze_trade_trace.js`. This trace stays local under the Git-ignored `dev` folder and grows as searches run.

Development builds also write panic backtraces, abnormal-exit markers, and selected UI events to `dev\data\diagnostics\prospero.log`. This diagnostic code is absent from release builds. To capture an intermittent `ctfmon.exe` unhandled exception while reproducing it, run `pwsh -File .\tools\capture_ctfmon_dev.ps1` in a separate terminal. Pass `-ProcessName Prospero.exe` to capture a native Prospero exception instead. The script obtains Microsoft's signed ProcDump if needed and waits for one exception, writing a small triage dump and monitor log under `dev\data\diagnostics`. Press Ctrl+C to stop monitoring. The dump may contain process memory; keep it local and review it before sharing. This optional monitor is never started or bundled by the release app.

The workflow for changes is **build and test locally → review the diff → request consent to commit → request consent to push or publish a release**. The dev build and its data are ignored by Git.

## Project layout

| Path | Purpose |
| --- | --- |
| `src/main.rs` | Trade workspace, sessions, settings, notifications, and app lifecycle |
| `src/shopping.rs` | PoB item import and approximate trade search generation |
| `src/installer.rs` | Installer interface, folder choice, and shortcuts |
| `src/updater.rs` | Release check, update prompt, progress window, and executable replacement |
| `sounds/` | Sounds embedded into the application and extracted for users |
| `data/currency_ids.json` | Static item names and IDs used with exchange data; see [data/README.md](data/README.md) for attribution |
| `tools/build_release.ps1` | Builds a single `Prospero.exe` with the updater embedded |
| `tools/build_dev.ps1` | Builds and checks the isolated local development app |

This project is an independent Path of Exile trade companion. Path of Exile trade pages and exchange data are provided by Grinding Gear Games.

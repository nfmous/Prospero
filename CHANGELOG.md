# Changelog

## 0.7.0 — 2026-12-03

### Major CPU and memory optimization pass

- Replaced fixed two-second trade-page header and profile-bar scans with updates triggered by relevant page changes. Open searches no longer repeat those full DOM scans while idle, including views hidden behind another session.
- Kept unchanged session rows and loadout checkboxes attached to the sidebar instead of rebuilding them for every live-search ping or fetch-queue update. This reduces DOM allocation and layout work while preserving control focus.
- Added a bounded cache for notification sounds. Repeated pings reuse validated, encoded audio instead of rescanning the sound directory, reading the file, and encoding it each time; an edited sound is reloaded.
- Prepared trade modifier templates once per Shopping operation instead of normalizing every template for every modifier comparison. PoB imports and regenerated links retain the same matching behavior with less repeated CPU work.

### Startup session choice

- Added **Startup action** in Settings: **Prompt to restore** (the default), **Restore session automatically**, or **Do not restore**. The separate session-saving option still controls whether the last sessions are available at launch.
- The restore prompt previews the session icons and titles as slim tiles in a three-column, two-row grid, filling left to right before moving down. With more than six sessions, the final tile becomes **& More**; hover or focus it to see the remaining titles. Choose **Restore sessions** or **Start fresh** before any queued session opens.

### Trade regex correction

- Corrected map-tier and area-level regex labels to match the in-game stash text, with a regression check for tier filtering.

## 0.5.2 — 2026-12-02

### Bugfix: dialogs over the trade browser

- Keep Prospero's report consent, browser extension invitation, and browser chooser above the embedded trade page so their controls remain visible and clickable.
- Center the extension invitation over Prospero. Show the report consent first when both prompts are due, then give the extension invitation its full 30 seconds on screen.
- Close an unanswered extension invitation after 30 seconds. Save the choice when a browser is selected or **Don't show again** is clicked, so the invitation does not return on later launches. The browser chooser remains available from Settings.

## 0.5.1 — 2026-12-02

### Modifier matching and reports

- Improved matching for block chance, nearby enemy resistance, Strength-based damage and accuracy wording, Aspect of the Crab, flask movement speed, and reduced or less flask duration. Wrapped PoB modifier lines are joined before matching, and trade stats with different signed wording can still be found.
- Added an inline **Report** button beside a modifier that Shopping cannot match. Each click sends one report to the Prospero collector; successful buttons show **Sent**, while failures show the reason and can be retried. Reporting never retries automatically.
- Added a Cloudflare Worker and D1 report table with one row per accepted click and an administrator-protected CSV export. Reports contain the modifier text and group, item name and base, PoE game, selected modifier count, and app version. They exclude webpage content, account names, trade links, full builds, local logs, and activity outside Prospero.
- On the first launch with reporting, Prospero asks whether the user allows sending reports to the external collector. The answer is saved locally. Declining sends nothing; the prompt reappears only if the user later clicks **Report**. Allowing reports does not send anything until a Report click.

### Window placement

- A first-time main window opens centered on the primary monitor. Settings continues to restore its saved position relative to Prospero.
- Installer and updater windows open centered over Prospero when it is available, then remember their positions for later runs. They are placed before becoming visible, avoiding a flash at Windows' default location. If Prospero is unavailable, they restore their saved screen position or start centered on the primary monitor.
- Installer and updater dialogs are owned by their respective windows so they open with them. The installer folder picker is owned by the installer. The updater remains in Windows' topmost layer and raises itself when focused.

The release remains a single `Prospero.exe` with the updater embedded. The report collector is hosted separately and requires no setup by end users.

## 0.5.0 — 2026-12-02

### Shopping lists in the release build

- Enabled Shopping for all users. Import an active Path of Building or Path of Building 2 item set from a code, XML file, or `pobb.in` link, or add an official trade link manually. Shopping lists remain local and separate by game.
- Each PoB import now appears in its own raised, rounded folder. Folders start collapsed, show the item count and number needing modifier selection, and retain their open state while the list updates. The league control and item rows live inside the folder.
- Reworked item rows into compact tiles with item art, slot, name, and a short status. Items needing review have a red tile and **[Modifiers needed to be selected]**. Click a tile to choose its trade modifiers; Ctrl+click opens a search for just its base without changing the saved choices. Compact actions still open the saved search, mark the item acquired, edit its link, or remove it.
- The modifier picker shows item art and available PoB core stats, including armour, evasion, energy shield, damage, attack speed, quality, and sockets. It separates implicit, explicit, crafted, fractured, and enchantment modifiers, and hides PoB type tags from their displayed text. Item art for PoE1 bases and uniques comes from a refreshable RePoE export; an initial tile appears where art is unavailable.

### Trade modifier matching

- Match PoB modifier text against the official PoE trade stats templates. Only `#` slots are treated as values, while fixed numbers in a stat's wording stay literal. Read all returned stat groups, including enchantments, and prefer the item's recorded modifier group when several groups share the same text.
- Added a generated PoE1 alias table from RePoE translations for item wording that differs from trade filter wording. Aliases are checked against the currently returned trade stat IDs before use; ambiguous same-group aliases are excluded. PoE2 uses the official trade stats response.
- Ignore PoB item metadata such as defence values, catalyst labels, influence flags, and base percentile lines when building the modifier list. Preserve core stat lines separately for the item view.
- Automatically generated searches still start with up to four matching modifiers. Users can now select up to 20 modifiers themselves. The former four-filter limit incorrectly marked later selections, often crafted modifiers, as unmatched. Regression checks cover crafted Ignite and combined Fire and Chaos Resistance filters.
- For negative or multi-value modifiers where a single numeric threshold would be ambiguous, Shopping includes the matching trade stat without an inferred bound. Review generated filters on the official trade site before buying.

The release remains a single `Prospero.exe` with the updater embedded. Browser-extension development features remain unavailable in release builds.

## 0.4.3 — 2026-12-02

### Settings and trade toasts

- Options now opens a dedicated settings window with compact sections for launch, search, notifications, sessions, storage, and trade toasts. The settings window stays above Prospero even when Always on top is enabled.
- On first use, Settings opens centered over Prospero. After it is moved and closed, it reopens at the saved position relative to Prospero and stays on Prospero's current monitor. Prospero also restores its last normal window position, size, and maximized state after restart.
- Added an **Enable trade toasts** switch, enabled by default. Turning it off hides the native in-game toast, suppresses the trade page's status toast, and silences toast sounds. The settings preview remains available for customization.
- Added a checkbox to show a live sample toast in Settings, with examples for teleporting, unavailable items, and search status.
- Toast text can use a selected font family, size, bold, and italic style. Unavailable-item and teleport messages can each override the default font independently.
- Added separate color controls for item, action, and seller text, plus a general trade ping sound and a separate error sound. Sound choices can be previewed and are saved with the other settings.
- The native toast and settings preview now fit their width to the message text. The game toast remains horizontally centered and limits its width to the game window.

### Development diagnostics

- Debug builds now append panic backtraces, startup markers for a previous abnormal exit, and key settings and trade-status events to ignored `dev/data/diagnostics/prospero.log`. This logger is excluded from release builds.
- Added an optional development-only `ctfmon.exe` exception capture script. It downloads and verifies Microsoft's ProcDump, then records one small triage dump under ignored `dev/data/diagnostics/` when run during a reproduction. It does not change Windows Error Reporting or install a system-wide debugger, and ProcDump is not packaged with Prospero.

## 0.4.2 — 2026-12-01

### Update recovery

- Before replacing an installed executable, the updater preserves the original under `backups/v<version>/Prospero.exe` beside the installation. Manual installs over an existing copy also preserve it. If an older install lacks version metadata, the installer uses `backups/legacy/Prospero.exe`.
- Prospero records when a run starts and clears that record on normal exit. If the next launch finds an unfinished run and an older backup, it asks whether to run the backup for that session.
- A fallback session leaves the installed executable untouched and continues checking for a newer release against the installed version. For older backups, a small recovery helper handles those checks. When a new update is approved, it closes the fallback session and updates the installed executable.
- The fallback session uses the same settings and trade data as the installed app. It does not redirect the `poetrade:` handler to the backup copy.
- The first automatic upgrade from a version without backup support cannot save that older executable. To seed a backup for this first upgrade, run the 0.4.2 installer over the existing installation; later automatic updates create versioned backups.


## 0.4.1 — 2026-12-01

- Fixed a startup crash in 0.4.0 caused by the trade toast window's custom Windows paint callback. The toast now uses a layered bitmap with transparent pixels and no window subclass callback.
- The app starts normally with the trade overlay enabled. Trade messages remain centered over the foreground Path of Exile window and disappear after four seconds.


## 0.4.0 — 2026-12-01

### Update detection

- Published under the three-part tag **v0.4.0**, which existing Prospero installations recognize as newer than 0.3.0. The updater also now accepts two-part tags such as `v0.4` for future releases.

### Find more matching listings

- Added **Deep Search** to each trade window. It presses the trade site's **Load More** button as results arrive, loading up to 10 pages total, including the initial page. The page cap can be set independently for each trade and has a default in Options.
- Deep Search waits at least one second after a page has loaded before requesting the next one. Trade fetches still pass through Prospero's shared pacing and rate-limit queue across all sessions. The run stops at its page cap, when results run out, when the search changes, or when the button is pressed again.
- Added a **Sellers** view that groups currently loaded matching listings by seller and shows each seller's item count. Selecting a seller highlights their listings; the top-seller control displays the leading count.
- Seller counts use unique loaded listing IDs and omit expired and exchange rows. The panel orders sellers by the number of matching items currently visible to Prospero; it updates as new results arrive.
- Added **Alt+Shift+T** to travel to the seller with the most loaded matching listings. The usual travel price threshold and in-demand confirmation settings still apply. Counts are based on loaded results, so Deep Search can reveal more matches.
- The top-seller shortcut is reserved separately from the configurable active-trade teleport shortcut in Options, avoiding a collision between the two actions.

### Refresh and travel

- Added **Refresh Search** in each trade window and the global **Ctrl+Shift+R** shortcut for the expanded trade. Refresh reruns the site's search using its current filters, clears stale unavailable-listing state, and stops any active Deep Search run. If the site's Search button is unavailable, Prospero reloads the trade page.
- The refresh button is alongside Deep Search and Sellers in the trade window. The global shortcut works when the game has focus, so a stale trade search can be refreshed without switching to Prospero.
- A second teleport to the same seller now presses **Travel to Hideout** again, highlights that listing in the trade window, and scrolls it into view. The last seller is remembered across trade sessions. The action is no longer held behind the prior four-second status timer; a temporarily disabled travel button is watched for availability.
- A failed or expired listing clears the remembered seller, allowing the next eligible listing to be chosen. Refreshing a search also clears its local unavailable-listing and repeat-selection state.
- Travel status reports which seller is being contacted, when a repeated teleport highlights an item, when a listing expires, when no suitable listing is loaded, and when in-demand confirmation is used.

### In-game status

- Added a separate, click-through, always-on-top trade toast over the foreground Path of Exile window. It recognizes visible window titles beginning with **Path of Exile**, including Path of Exile 2, and places the toast at screen center horizontally and 20% above the game window's bottom edge.
- The toast follows the active game's window position during its display period and does not take keyboard or mouse focus away from the game. When the game is not foreground, it stays hidden instead of covering another application.
- Trade actions, search refreshes, and Deep Search progress now send short status messages to the in-game toast as well as the trade window. The overlay hides when the game is not foreground or when its four-second message expires.
- The toast is drawn natively with a transparent surrounding area, fixing the large white background seen with the earlier WebView overlay.

### Branding and development

- Replaced the app's window, taskbar, installer, and updater artwork with assets derived from the new root `prospero_logo.png`. The source logo and required generated sizes are tracked so future builds retain the branding.
- Expanded development checks for seller grouping, travel selection, and Deep Search page pacing and limits. Development trade traces remain in ignored `dev/data/` and are excluded from the release.

The release remains a single `Prospero.exe` with its updater embedded. Shopping-list and browser-extension development features remain unavailable in release builds.

## 0.3.0 — 2026-11-30

### Trade windows

- The Path of Exile account header is slimmer and stays at the top of the page. It uses the site's account, currency, message, and log-out controls, then scrolls away with the trade results.
- Language flags move into a small control at the top edge that appears on hover.
- The trade page uses a pure black outer background. Background styling is applied at document start, while listing images are marked for lazy loading and low fetch priority so listing details can appear sooner. Actual load order still depends on the browser and network.
- Horizontal scrollbars are hidden and vertical scrollbars are narrower and less prominent.

### Sessions and controls

- The sessions sidebar can slide off the right side and reopen from an edge arrow. The collapse arrow is attached to the sessions panel and appears only when its small edge area is hovered or focused.
- The resize divider is a thin line with a wider invisible drag target.
- The hideout travel shortcut can be changed in Options. The shortcut works globally when configured, so it can be used without focusing the Prospero window.

### Updates

- The updater displays release notes for versions newer than the installed version before asking to install an update.
- The updater shows progress in its own window and handles updates in Program Files with administrator permission.

Shopping-list and browser-extension development features remain unavailable in release builds.

## 0.2.4 — 2026-11-28

- Refresh trade session icons and currency conversions when search results load or change after the session opens.
- Pick the trade item's image instead of a price currency image for the session tile.

## 0.2.3 — 2026-11-27

- Restart Prospero automatically after the downloaded executable has been installed and its SHA-256 checksum matches the verified download. When GitHub provides an asset digest, verify that before installation too.
- Retry replacing the embedded updater after restart if the previous updater process is still closing.
- Add an **Always on top** option, off by default and saved with the other app settings.

## 0.2.2 — 2026-11-27

- Keep updater prompts, errors, and progress above other windows.
- After an update is approved, close Prospero, including when it is in the tray, and wait for it to exit before downloading or replacing the executable.
- Check for a newer release at startup and once every hour while Prospero runs. Network failures during a background check no longer interrupt the user.

## 0.2.1 — 2026-11-27

- Fixed the updater splash failing when Prospero is installed under Program Files. Its WebView2 data now lives in the current user's local app data folder instead of beside `updater.exe`.

## 0.2.0 — 2026-11-27

- Added a shared fetch budget and scheduler for all trade searches. Prospero spaces trade fetches and keeps its own traffic below 20 requests per rolling minute, with a five-minute safety margin.
- Added a queue that rotates between busy searches instead of dropping requests. When the trade server returns `Retry-After`, pending fetches wait for the server's pause to end.
- Added a live **Current Rate per Minute** meter at the bottom of Trade Sessions. It changes from grey to red as it approaches the budget and explains the rate limit on hover.
- Added **Prioritized** and **Slowed** labels beside searches with pending fetches, showing which search is next and which requests are waiting.
- Added detailed trade tracing to development builds for diagnosing rate limits. Release builds exclude the trace writer and its injected tracking script.

The budget applies to requests Prospero controls. Other programs sharing the same IP address can still use part of the server's allowance. Under heavy activity, queued listings can arrive later than the live notification.

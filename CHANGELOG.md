# Changelog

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

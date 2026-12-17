<p align="center">
  <img src="src/logo_128.png" width="88" alt="">
</p>

# Prospero

**A Windows trade companion for Path of Exile 1 and 2.** Follow live searches, compare prices across currencies, find sellers with several items you need, and turn a Path of Building import into a shopping list. Keep your searches in one window and use global shortcuts while you play.

**[Download Prospero.exe for Windows](https://github.com/nfmous/Prospero/releases/latest/download/Prospero.exe)** · [Release notes](https://github.com/nfmous/Prospero/releases/latest) · [Report an issue](https://github.com/nfmous/Prospero/issues)

[![Prospero’s trade workspace in a dark fantasy setting](docs/showcase/trade-overview.png)](docs/showcase/trade-overview.png)

## Start your first search

1. Run **Prospero.exe** and choose an installation folder. The installer can add a Start menu shortcut and start Prospero with Windows. Trade pages use the [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/).
2. Select **PoE1** or **PoE2** in the title bar. In **Sessions**, click **+** to open the official trade site or **+ URL** to paste an existing search.
3. Choose your league and filters. Start a live search on the trade page if you want alerts for new listings.
4. Right-click the session in the sidebar to name it, choose a sound and flash color, or adjust its notifications. Click another session to switch searches.

Already trading in Chrome, Edge, or Brave? The optional [browser extension](https://github.com/nfmous/Prospero_Chrome/blob/main/INSTALL_CHROME.md) can send trade searches to Prospero. You can also find it under **Options → Storage & integration**.

## Watch prices across searches

Keep up to **32 sessions** open. The sidebar shows live status, unread activity, and prices as listings arrive. Give high-priority searches a distinctive sound, silence others, or set a cooldown for busy searches.

Prospero uses hourly exchange data for the game and league you’re viewing. The rate above the session list shows how much one Divine is worth.

| Game | Exchange pair | Example at a hypothetical rate |
| --- | --- | --- |
| PoE1 | Divine ↔ Chaos | At 150 Chaos per Divine, 75 Chaos is 0.5 Divine. |
| PoE2 | Divine ↔ Exalted | At 300 Exalted per Divine, 1.5 Divine is 450 Exalted. |

**Lowest** compares listings using the available rates. When a rate is missing, Prospero keeps the original asking price and skips comparisons it can’t make reliably. The rates are estimates, and the seller’s listed currency still applies.

[![Prospero’s trade sessions and search results](docs/showcase/trade-sessions.png)](docs/showcase/trade-sessions.png)

## Find several items at one hideout

Looking for a batch of maps or several copies of the same item? Run **Deep Search** to load up to 10 pages, including the first. Open **Sellers** to see how many matches each seller has among the loaded results. Click a seller to highlight their listings.

Press **Alt+Shift+T** to request travel to the seller with the most matches. For supported search filters, Prospero also copies a stash search pattern. Paste it into the stash search box to highlight matching items. You can turn off copying in **Options → Search & travel**.

### Trade shortcuts

| Shortcut | Action |
| --- | --- |
| **Ctrl+Shift+R** | Refresh the active search. |
| **Ctrl+Shift+T** | Request travel to the cheapest eligible listing in the active search. Change this shortcut in **Options**. |
| **Ctrl+click a session** | Request travel for that search directly from the sidebar. |
| **Alt+Shift+T** | Travel to the top seller for the active search. |
| **Ctrl+mouse wheel** | Zoom the trade page. |

Trade shortcuts work while the game has focus. Keep Prospero open or minimized for live searches. Closing to the system tray suspends trade pages until you reopen the window. Chat macro shortcuts stay active in the tray.

## Save a build or a set of searches

**Shopping** tracks what you still need to buy. Import a PoB or PoB2 build from a code, XML file, or `pobb.in` link. You can also import PoE Better Trading searches or use **+ Add Item** to save a trade link.

- Organize gear in folders, drag items into order, and mark purchases **Acquired**. Each game has its own list.
- Choose the modifiers that matter for an upgrade. Review the generated filters on the trade site before buying.
- **Ctrl+click** an imported item to search for its base without changing your saved modifier choices.

**Loadouts** save searches you use together. Save the current search, checked sessions, or everything open. Give the loadout a name, category, icon, and color. Open it alongside your current sessions or replace them.

## Send chat messages from the game

Open **Macros**, choose **+ Add Macro**, and type a message. With in-game chat closed, click its message button or press its assigned shortcut. Prospero brings the selected game forward, sends one message, and restores the clipboard unless you’ve copied something new.

**Example** — Set **Service price** to `2` and save `Carry for {$}`. With the default **% Party** modifier, the message preview reads `%Carry for 2 Divine`. Change the price once to update every message in that category that uses `{$}`.

- **Right-click a category tab** to change its chat channel, color, name, position, or sent-message timer. Choose **As typed** for commands or messages that already include a prefix.
- Click **Set hotkey** and press F1–F11 or a combination with Ctrl, Alt, or Shift. Press Backspace to clear a binding or Esc to cancel. Only the selected category listens for shortcuts, so you can reuse keys across categories.
- Sent rows dim and glow for **10 minutes** by default. **Next** marks the next unused message. You can resend a dimmed row at any time.

Choose a startup category or disable sending entirely under **Options → Chat Macros**.

## Personalize your workspace

Open **Options** to choose what’s waiting for you at launch and how Prospero gets your attention while you play.

| Startup and sessions | In-game trade notifications |
| --- | --- |
| [![Prospero settings against a golden nebula](docs/showcase/settings.png)](docs/showcase/settings.png) | [![Prospero’s trade toast settings panel](docs/showcase/trade-toasts.png)](docs/showcase/trade-toasts.png) |
| Choose your starting game, open a saved loadout, restore your last session, or start fresh. You can also restart live searches automatically. | Preview trade messages, adjust fonts and colors, and pick separate sounds for updates and errors. |

## Updates and local data

Prospero checks GitHub for updates at launch and shows the release notes before asking to install. You can also download the latest executable above and run it over your existing installation. See [Update recovery](UPDATING.md#versioned-backups-and-recovery) for backup details.

Settings, sessions, shopping lists, macros, and sounds live under `%LOCALAPPDATA%\Prospero`. You can choose how long to keep exchange data in **Options**. In-app reports are optional and require your permission. Use **Report** for a problem or the button beside an unmatched modifier to send its wording and item details.

---

Prospero is an independent project. Grinding Gear Games provides the official trade pages and exchange data. [Data credits](data/README.md) · [MIT license](LICENSE)

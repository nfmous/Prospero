# Modifier report collector

Prospero shows a **Report** button only beside a modifier that failed to match a trade filter. On first launch with this feature, the app asks whether modifier bug reports may be sent to the external collector. The choice is stored locally. Declining sends nothing and prompts again only when the user clicks Report; accepting permits one HTTPS POST per Report click. The app does not retry automatically or report other modifiers. The payload includes the reported modifier text and group, item name and base, PoE game, selected modifier count, and app version. It does not include webpage content, account names, trade links, full builds, local logs, or activity outside Prospero.

The public Worker accepts reports into a D1 table. Only an administrator with `REPORTS_ADMIN_TOKEN` can download the complete `reports.csv` table. The CSV is generated from the table on demand, so concurrent reports cannot overwrite one another.

## Deploy

This needs a Cloudflare account. From this directory:

1. Run `npx wrangler login`.
2. Run `npx wrangler d1 create prospero-mod-reports` and note the returned database ID.
3. Copy `wrangler.example.jsonc` to `wrangler.jsonc` and replace `REPLACE_WITH_D1_DATABASE_ID` with that ID. `wrangler.jsonc` is ignored by Git.
4. Run `npx wrangler d1 migrations apply prospero-mod-reports --remote`.
5. Run `npx wrangler deploy` and note the `https://...workers.dev` URL.
6. Run `npx wrangler secret put REPORTS_ADMIN_TOKEN` and enter a long random value. Keep it out of the repository. The Worker will accept reports without this secret, but the CSV export remains unavailable until it is set.

Prospero uses `https://prospero-mod-reports.nfmous-prospero.workers.dev/report` by default. To use a different Worker, set `PROSPERO_MOD_REPORT_URL` to `<Worker URL>/report` when building Prospero or before starting a dev build. The URL is public; never put the admin token in the app.

## Download reports

Send `GET <Worker URL>/reports.csv` with `Authorization: Bearer <REPORTS_ADMIN_TOKEN>`. The response is a downloadable CSV ordered by report number. Keep the token private. The export escapes formula-leading text for spreadsheet safety while preserving the original modifier text in D1.

Run `node --test worker.test.mjs` to check one-write-per-request behavior, input validation, and CSV access control locally.

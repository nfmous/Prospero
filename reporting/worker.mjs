const columns = ["id", "received_at", "app_version", "game", "item_name", "item_base", "modifier_group", "modifier_text", "selected_count"];

function json(value, status = 200) {
  return new Response(JSON.stringify(value), {
    status,
    headers: { "content-type": "application/json; charset=utf-8", "cache-control": "no-store" },
  });
}

function validText(value, maximum, required = false) {
  return typeof value === "string" && value.length <= maximum && (!required || value.trim().length > 0);
}

function csvCell(value) {
  const raw = String(value ?? "");
  // Spreadsheet programs can execute formulas from CSV cells. Keep the raw value
  // in D1, and escape formula prefixes in the downloadable file.
  const safe = /^[=+\-@\t\r]/.test(raw) ? `'${raw}` : raw;
  return `"${safe.replaceAll('"', '""')}"`;
}

async function collect(request, env) {
  if (!request.headers.get("content-type")?.toLowerCase().startsWith("application/json")) return json({ error: "JSON required" }, 415);
  if (Number(request.headers.get("content-length")) > 4096) return json({ error: "Report too large" }, 413);
  const raw = await request.text();
  if (new TextEncoder().encode(raw).length > 4096) return json({ error: "Report too large" }, 413);
  let report;
  try { report = JSON.parse(raw); } catch { return json({ error: "Invalid JSON" }, 400); }
  const isFeedback = report?.kind === "feedback";
  if (isFeedback) {
    if (!validText(report.app_version, 30, true)
      || !["poe1", "poe2"].includes(report.game)
      || typeof report.message !== "string" || [...report.message].length > 512
      || !report.message.trim()) return json({ error: "Invalid report fields" }, 400);
    report = {
      app_version: report.app_version, game: report.game,
      item_name: "", item_base: "", modifier_group: "general",
      modifier_text: report.message.trim(), selected_count: 0,
    };
  }
  if (!report || typeof report !== "object" || Array.isArray(report)
    || !validText(report.app_version, 30, true)
    || !["poe1", "poe2"].includes(report.game)
    || !validText(report.item_name, 120)
    || !validText(report.item_base, 120)
    || !validText(report.modifier_group, 30, true)
    || !validText(report.modifier_text, isFeedback ? 1024 : 300, true)
    || !Number.isInteger(report.selected_count) || report.selected_count < 0 || report.selected_count > 30) {
    return json({ error: "Invalid report fields" }, 400);
  }
  const reportId = crypto.randomUUID();
  await env.DB.prepare(`INSERT INTO modifier_reports
    (report_id, app_version, game, item_name, item_base, modifier_group, modifier_text, selected_count)
    VALUES (?, ?, ?, ?, ?, ?, ?, ?)`)
    .bind(reportId, report.app_version, report.game, report.item_name, report.item_base,
      report.modifier_group, report.modifier_text, report.selected_count).run();
  return json({ ok: true, report_id: reportId }, 201);
}

async function downloadCsv(request, env) {
  const secret = env.REPORTS_ADMIN_TOKEN;
  if (!secret || request.headers.get("authorization") !== `Bearer ${secret}`) return json({ error: "Unauthorized" }, 401);
  const lines = [columns.map(csvCell).join(",")];
  let cursor = 0;
  for (;;) {
    const { results } = await env.DB.prepare(`SELECT ${columns.join(", ")} FROM modifier_reports WHERE id > ? ORDER BY id LIMIT 500`).bind(cursor).all();
    for (const row of results) {
      lines.push(columns.map((column) => csvCell(row[column])).join(","));
      cursor = row.id;
    }
    if (results.length < 500) break;
  }
  return new Response(lines.join("\r\n") + "\r\n", {
    headers: {
      "content-type": "text/csv; charset=utf-8",
      "content-disposition": 'attachment; filename="prospero-mod-reports.csv"',
      "cache-control": "no-store",
    },
  });
}

export default {
  async fetch(request, env) {
    const path = new URL(request.url).pathname;
    try {
      if (path === "/health" && request.method === "GET") return json({ ok: true });
      if (path === "/report" && request.method === "POST") return await collect(request, env);
      if (path === "/reports.csv" && request.method === "GET") return await downloadCsv(request, env);
      return json({ error: "Not found" }, 404);
    } catch {
      return json({ error: "Report collector unavailable" }, 503);
    }
  },
};

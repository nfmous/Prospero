import assert from "node:assert/strict";
import { test } from "node:test";
import worker from "./worker.mjs";

function fixture() {
  const rows = [];
  const env = {
    REPORTS_ADMIN_TOKEN: "test-admin-secret",
    DB: {
      prepare(sql) {
        return {
          bind(...values) {
            return {
              async run() {
                assert.match(sql, /INSERT INTO modifier_reports/);
                rows.push({ id: rows.length + 1, received_at: "2026-12-02 00:00:00", ...Object.fromEntries(
                  ["report_id", "app_version", "game", "item_name", "item_base", "modifier_group", "modifier_text", "selected_count"].map((key, index) => [key, values[index]])
                ) });
              },
              async all() {
                assert.match(sql, /SELECT .* FROM modifier_reports/);
                return { results: rows.filter((row) => row.id > values[0]).slice(0, 500) };
              },
            };
          },
        };
      },
    },
  };
  return { env, rows };
}

function post(body) {
  return new Request("https://reports.example/report", {
    method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body),
  });
}

const example = {
  app_version: "0.5.0", game: "poe1", item_name: "Test Ring", item_base: "Amethyst Ring",
  modifier_group: "crafted", modifier_text: "+15% to Fire and Chaos Resistances", selected_count: 3,
};

test("each explicit report request appends one row", async () => {
  const { env, rows } = fixture();
  const first = await worker.fetch(post(example), env);
  assert.equal(first.status, 201);
  assert.equal(rows.length, 1);
  assert.equal(rows[0].modifier_text, example.modifier_text);
  const second = await worker.fetch(post(example), env);
  assert.equal(second.status, 201);
  assert.equal(rows.length, 2);
  assert.notEqual(rows[0].report_id, rows[1].report_id);
});

test("general feedback accepts 512 characters in the same collector", async () => {
  const { env, rows } = fixture();
  const message = "x".repeat(512);
  assert.equal((await worker.fetch(post({ kind: "feedback", app_version: "0.5.2", game: "poe1", message }), env)).status, 201);
  assert.equal(rows[0].modifier_group, "general");
  assert.equal(rows[0].modifier_text, message);
  assert.equal((await worker.fetch(post({ kind: "feedback", app_version: "0.5.2", game: "poe1", message: "x".repeat(513) }), env)).status, 400);
  assert.equal((await worker.fetch(post({ kind: "feedback", app_version: "0.5.2", game: "poe1", message: "   " }), env)).status, 400);
  assert.equal(rows.length, 1);
});

test("rejects invalid or oversized reports without writing", async () => {
  const { env, rows } = fixture();
  assert.equal((await worker.fetch(post({ ...example, game: "other" }), env)).status, 400);
  assert.equal((await worker.fetch(post({ ...example, modifier_text: "x".repeat(5000) }), env)).status, 413);
  assert.equal(rows.length, 0);
});

test("CSV requires admin secret and escapes spreadsheet formulas", async () => {
  const { env } = fixture();
  await worker.fetch(post(example), env);
  const url = "https://reports.example/reports.csv";
  assert.equal((await worker.fetch(new Request(url), env)).status, 401);
  const response = await worker.fetch(new Request(url, { headers: { authorization: "Bearer test-admin-secret" } }), env);
  assert.equal(response.status, 200);
  const csv = await response.text();
  assert.match(csv, /"modifier_text"/);
  assert.match(csv, /"'\+15% to Fire and Chaos Resistances"/);
  assert.equal(csv.trimEnd().split("\r\n").length, 2);
});

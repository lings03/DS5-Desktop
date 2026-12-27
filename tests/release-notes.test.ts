import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { version } from "../package.json";
import { LANGUAGES } from "../src/i18n/languages";
import { changesSince, localizeHistory } from "../src/desktop/releaseNotes";

test("Desktop bundles the same five releases and change counts in every language", () => {
  let versions: [string, number][] | undefined;
  for (const { code } of LANGUAGES) {
    const text = readFileSync(new URL(`../docs/updates/${code}.md`, import.meta.url), "utf8");
    const entries = changesSince(text, null, null);
    expect(text.match(/^## /gm)).toHaveLength(5);
    expect(entries).toHaveLength(5);
    expect(entries[0].version).toBe(version);
    const list = entries.map<[string, number]>(({ version, items }) => [version, items.length]);
    versions ??= list;
    expect(list).toEqual(versions);
  }
});

test("firmware summaries follow the installed version, including gaps in published revisions", () => {
  const notes = [
    "<!-- lang=en -->", "## v0.8.1-lings.23", "- **New** New controller features",
    "<!-- lang=zh -->", "## v0.8.1-lings.23", "- **新增** 电量灯条",
    "## v0.8.1-lings.20", "- **修复** 扬声器音效",
    "## v0.8.1-lings.9", "- **改进** 旧版",
  ].join("\r\n");
  const zh = localizeHistory(notes, "zh");
  const latest = "v0.8.1-lings.23";
  const updates = changesSince(zh, latest, "v0.8.1-lings.9");
  expect(updates.map((r) => r.version)).toEqual([latest, "v0.8.1-lings.20"]);
  expect(updates[0].items).toEqual([{ label: "新增", text: "电量灯条" }]);
  for (const previous of [null, latest, "dev", "v0.8.1-lings.24-preview"]) {
    expect(changesSince(zh, latest, previous)).toEqual([updates[0]]);
  }
  expect(changesSince(zh, "v0.8.1-lings.25", latest)).toEqual([]);
  expect(localizeHistory(notes, "fr")).toContain("New controller features");
});

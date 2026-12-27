import { LANGUAGES, type Language } from "@/i18n/languages";

export interface ReleaseNotes {
  version: string;
  items: { label: string; text: string }[];
}

export function notesLanguage(language: string | undefined): Language {
  return LANGUAGES.find(({ code }) => language?.split("-")[0] === code)?.code ?? "en";
}

/** One small, verified firmware attachment covers all four UI languages. */
export function localizeHistory(markdown: string, language: Language): string {
  const parts = markdown.split(/^<!-- lang=(zh|en|fr|ru) -->\r?$/m);
  const index = parts.indexOf(language, 1);
  const fallback = parts.indexOf("en", 1);
  return index > 0 ? parts[index + 1] : fallback > 0 ? parts[fallback + 1] : "";
}

// Compare the numeric fork revision as well as the base version. Preview
// builds use the same order for the explicit downgrade action.
function parts(value: string) {
  return /^v?(\d+)\.(\d+)\.(\d+)(?:-lings\.(\d+))?(?:-preview)?$/.exec(value)
    ?.slice(1).map((part) => Number(part ?? 0));
}

export function olderBuild(candidate: string, installed: string) {
  const a = parts(candidate);
  const b = parts(installed);
  if (!a || !b) return false;
  const difference = a.findIndex((part, index) => part !== b[index]);
  return difference >= 0 && a[difference] < b[difference];
}

/** Only headings and short labelled bullets are displayed. No HTML or remote links. */
export function changesSince(markdown: string, target: string | null, previous: string | null): ReleaseNotes[] {
  const entries: ReleaseNotes[] = [];
  let entry: ReleaseNotes | undefined;
  for (const line of markdown.split(/\r?\n/)) {
    if (line.startsWith("## ")) {
      const version = line.slice(3).trim();
      entry = parts(version) ? { version, items: [] } : undefined;
      if (entry) entries.push(entry);
      continue;
    }
    const item = /^- \*\*([^*]{1,32})\*\* (.{1,500})$/.exec(line);
    if (item && entry && entry.items.length < 8) entry.items.push({ label: item[1], text: item[2] });
  }
  if (target === null) return entries.filter(({ items }) => items.length).slice(0, 5);
  const current = entries.find(({ version }) => version === target);
  if (!current?.items.length) return [];
  // Already current, unknown starting version, switching source or rolling back.
  if (!previous || !olderBuild(previous, target)) return [current];
  return entries.filter(({ version, items }) =>
    items.length && olderBuild(previous, version) && !olderBuild(target, version),
  ).slice(0, 5);
}

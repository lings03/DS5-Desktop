import { expect, test } from "bun:test";
import { resources } from "../src/i18n/locales";

const PLURAL = /_(zero|one|two|few|many|other)$/;

function keys(value: unknown, prefix = ""): string[] {
  if (typeof value !== "object" || value === null) {
    return [prefix];
  }
  return Object.entries(value).flatMap(([key, child]) => keys(child, prefix ? `${prefix}.${key}` : key));
}

/** Plural forms differ per language (zh has only "other", ru has four), so compare base keys. */
function baseKeys(language: keyof typeof resources): Set<string> {
  return new Set(keys(resources[language].translation).map((key) => key.replace(PLURAL, "")));
}

const english = baseKeys("en");

for (const language of ["zh", "fr", "ru"] as const) {
  test(`${language} has the same keys as en`, () => {
    const translated = baseKeys(language);
    expect([...english].filter((key) => !translated.has(key))).toEqual([]);
    expect([...translated].filter((key) => !english.has(key))).toEqual([]);
  });
}

for (const language of ["en", "zh", "fr", "ru"] as const) {
  test(`${language}: every plural key has an "other" form`, () => {
    const all = keys(resources[language].translation);
    const plurals = new Set(all.filter((key) => PLURAL.test(key)).map((key) => key.replace(PLURAL, "")));
    for (const base of plurals) {
      expect(all).toContain(`${base}_other`);
    }
  });

  test(`${language}: no empty strings`, () => {
    const translation = resources[language].translation as Record<string, unknown>;
    const empty = keys(translation).filter((key) => {
      const value = key.split(".").reduce<unknown>((node, part) => (node as Record<string, unknown>)?.[part], translation);
      return typeof value === "string" && value.trim() === "";
    });
    expect(empty).toEqual([]);
  });
}

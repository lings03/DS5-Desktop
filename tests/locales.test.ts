import { expect, test } from "bun:test";
import { resources } from "../src/i18n/locales";

function keys(value: unknown, prefix = ""): string[] {
  if (typeof value !== "object" || value === null) {
    return [prefix];
  }
  return Object.entries(value).flatMap(([key, child]) => keys(child, prefix ? `${prefix}.${key}` : key));
}

const english = new Set(keys(resources.en.translation));

for (const language of ["zh", "fr", "ru"] as const) {
  test(`${language} has the same keys as en`, () => {
    const translated = new Set(keys(resources[language].translation));
    expect([...english].filter((key) => !translated.has(key))).toEqual([]);
    expect([...translated].filter((key) => !english.has(key))).toEqual([]);
  });
}

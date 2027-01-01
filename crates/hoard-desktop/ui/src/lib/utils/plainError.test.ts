import { describe, expect, it } from "vitest";

import { FAILURES, plainError } from "./plainError";
import rust from "../../../../../hoardd/src/notify/text.rs?raw";

const strings = (code: string) => [...code.matchAll(/"((?:[^"\\]|\\.)*)"/g)].map((m) => m[1]);

describe("plainError", () => {
  it("tells failures apart as the notifications do", () => {
    const table = rust.slice(rust.indexOf("const FAILURES"), rust.indexOf("fn plain_error"));
    const entries = table.slice(0, table.indexOf("\n];")).split("|s| s.error_").slice(1);
    const theirs = entries.map((e) => [e.slice(0, e.search(/\W/)), strings(e.replace(/\/\/.*/g, ""))]);
    expect(FAILURES).toEqual(theirs);
  });

  it("says each as the notifications do, in every language", async () => {
    for (const lang of ["en", "es", "de", "fr", "it", "ja", "pt", "zh"]) {
      const { default: ours } = await import(`../i18n/locales/${lang}.json`);
      const from = rust.slice(rust.indexOf(`const ${lang.toUpperCase()}: Strings`));
      for (const key of [...FAILURES.map(([k]) => k), "other"]) {
        const theirs = strings(from.slice(from.indexOf(`error_${key}:`)))[0];
        expect(ours[`failure.${key}`], `${lang} ${key}`).toBe(theirs);
      }
    }
  });

  it("never shows a failure it does not know", () => {
    expect(plainError("cas commit: blob 3f was declared as 9 bytes")).toBe("failure.other");
    expect(plainError("Authentication failed: token rejected by server (401)")).toBe("failure.signed_out");
  });
});

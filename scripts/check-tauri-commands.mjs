#!/usr/bin/env node
/**
 * Tauri command parity checker.
 *
 * Cross-checks three sources of truth under `crates/hoard-desktop/`:
 *
 *   1. Every `#[tauri::command]` function defined in `src/**\/*.rs`.
 *   2. Every entry registered in `tauri::generate_handler![...]` in `src/lib.rs`.
 *   3. Every `invoke("...")` / `invoke<...>("...")` call in `ui/src/**\/*.{ts,svelte}`.
 *
 * A `#[tauri::command]` omitted from `generate_handler!` compiles cleanly and
 * only fails at runtime with "command not found". This catches it statically in
 * milliseconds with no external dependencies.
 */
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join, dirname, relative } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const rootArgIdx = process.argv.indexOf("--root");
const root =
  rootArgIdx !== -1 && process.argv[rootArgIdx + 1]
    ? process.argv[rootArgIdx + 1]
    : join(here, "..");

const desktopSrc = join(root, "crates", "hoard-desktop", "src");
const libRs = join(desktopSrc, "lib.rs");
const uiSrc = join(root, "crates", "hoard-desktop", "ui", "src");

function walk(dir, predicate, out = []) {
  for (const name of readdirSync(dir)) {
    const full = join(dir, name);
    const st = statSync(full);
    if (st.isDirectory()) {
      walk(full, predicate, out);
    } else if (predicate(name, full)) {
      out.push(full);
    }
  }
  return out;
}

function lineOf(text, offset) {
  let line = 1;
  for (let i = 0; i < offset; i++) {
    if (text.charCodeAt(i) === 10) line++;
  }
  return line;
}

// ---- Rust #[tauri::command] definitions
function stripRustComments(text) {
  return text
    .replace(/\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, " "))
    .replace(/\/\/[^\n]*/g, (m) => " ".repeat(m.length));
}

function collectRustCommands() {
  const files = walk(desktopSrc, (name) => name.endsWith(".rs"));
  const defined = new Map();
  const cmdAttr = /#\[\s*tauri::command(?:\([^)]*\))?\s*\]/g;
  const fnRe = /^(?:pub(?:\s*\([^)]*\))?\s+)?(?:async\s+)?fn\s+([a-zA-Z0-9_]+)/;

  for (const file of files) {
    const raw = readFileSync(file, "utf8");
    const text = stripRustComments(raw);
    const rel = relative(root, file);
    let m;
    while ((m = cmdAttr.exec(text)) !== null) {
      const rest = text.slice(m.index + m[0].length);
      // Skip whitespace and any stacked #[...] attributes between
      // #[tauri::command] and the `fn` item.
      let pos = 0;
      while (pos < rest.length) {
        const ws = rest.slice(pos).match(/^\s+/);
        if (ws) {
          pos += ws[0].length;
          continue;
        }
        if (rest.startsWith("#[", pos)) {
          let depth = 0;
          let i = pos + 1;
          while (i < rest.length) {
            if (rest[i] === "[") depth++;
            else if (rest[i] === "]") {
              depth--;
              if (depth === 0) {
                i++;
                break;
              }
            }
            i++;
          }
          pos = i;
          continue;
        }
        break;
      }
      const fm = rest.slice(pos).match(fnRe);
      if (!fm) continue;
      const name = fm[1];
      const line = lineOf(raw, m.index);
      if (!defined.has(name)) defined.set(name, []);
      defined.get(name).push({ file: rel, line });
    }
  }
  return defined;
}

// ---- generate_handler![...] entries in src/lib.rs
function collectRegisteredHandlers() {
  const text = readFileSync(libRs, "utf8");
  const marker = "tauri::generate_handler![";
  const start = text.indexOf(marker);
  if (start === -1) {
    throw new Error(`could not find ${marker} in ${relative(root, libRs)}`);
  }
  let pos = start + marker.length;
  let depth = 1;
  while (pos < text.length && depth > 0) {
    const ch = text[pos];
    if (ch === "[") depth++;
    else if (ch === "]") depth--;
    pos++;
  }
  const body = text.slice(start + marker.length, pos - 1);
  const registered = new Map();
  const duplicates = [];

  for (const rawLine of body.split("\n")) {
    const clean = rawLine.replace(/\/\/.*$/, "").trim();
    if (!clean || clean.startsWith("#[")) continue;
    for (const part of clean.split(",")) {
      const token = part.trim();
      if (!token) continue;
      const segs = token.split("::");
      const name = segs[segs.length - 1];
      if (!/^[a-zA-Z0-9_]+$/.test(name)) continue;
      if (registered.has(name)) {
        duplicates.push(name);
      } else {
        registered.set(name, token);
      }
    }
  }
  return { registered, duplicates };
}

// ---- Frontend invoke("...") / invoke<T>("...") calls
function collectFrontendInvokes() {
  const files = walk(
    uiSrc,
    (name) =>
      (name.endsWith(".ts") || name.endsWith(".svelte")) &&
      !name.endsWith(".test.ts") &&
      !name.endsWith(".spec.ts"),
  );
  const calls = new Map();

  for (const file of files) {
    const text = readFileSync(file, "utf8");
    const rel = relative(root, file);
    // Strip // and /* */ comments while preserving newlines for line numbers.
    const stripped = text
      .replace(/\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, " "))
      .replace(/(^|[^:\\])\/\/[^\n]*/g, (m, pre) => pre + " ".repeat(m.length - pre.length));

    const re = /\binvoke\b/g;
    let m;
    while ((m = re.exec(stripped)) !== null) {
      // Ignore property access like `foo.invoke(...)` or `function invoke`.
      const before = stripped.slice(Math.max(0, m.index - 16), m.index);
      if (/\.\s*$/.test(before) || /\bfunction\s+$/.test(before)) continue;

      let pos = m.index + m[0].length;
      while (pos < stripped.length && /\s/.test(stripped[pos])) pos++;

      // Skip optional TypeScript generic type arguments `<...>`.
      if (stripped[pos] === "<") {
        let depth = 0;
        while (pos < stripped.length) {
          const ch = stripped[pos];
          if (ch === "<") depth++;
          else if (ch === ">") {
            // Ignore `=>` inside arrow function types.
            if (pos > 0 && stripped[pos - 1] === "=") {
              pos++;
              continue;
            }
            depth--;
            if (depth === 0) {
              pos++;
              break;
            }
          }
          pos++;
        }
        while (pos < stripped.length && /\s/.test(stripped[pos])) pos++;
      }

      if (stripped[pos] !== "(") continue;
      pos++;
      while (pos < stripped.length && /\s/.test(stripped[pos])) pos++;

      const quote = stripped[pos];
      if (quote !== '"' && quote !== "'") continue;
      const end = stripped.indexOf(quote, pos + 1);
      if (end === -1) continue;
      const cmd = stripped.slice(pos + 1, end);
      if (!cmd || cmd.startsWith("plugin:")) continue;

      const line = lineOf(text, m.index);
      if (!calls.has(cmd)) calls.set(cmd, []);
      calls.get(cmd).push({ file: rel, line });
    }
  }
  return calls;
}

const defined = collectRustCommands();
const { registered, duplicates } = collectRegisteredHandlers();
const calls = collectFrontendInvokes();

const errors = [];

for (const dup of duplicates) {
  errors.push(`duplicate entry in generate_handler!: ${dup}`);
}

for (const [name, locs] of defined) {
  if (!registered.has(name)) {
    const where = locs.map((l) => `${l.file}:${l.line}`).join(", ");
    errors.push(`#[tauri::command] missing from generate_handler!: ${name} (${where})`);
  }
}

for (const [name, pathExpr] of registered) {
  if (!defined.has(name)) {
    errors.push(`generate_handler! entry has no #[tauri::command] definition: ${pathExpr}`);
  }
}

for (const [cmd, locs] of calls) {
  if (!registered.has(cmd)) {
    const where = locs.map((l) => `${l.file}:${l.line}`).join(", ");
    errors.push(`frontend invoke("${cmd}") is not registered in generate_handler! (${where})`);
  }
}

if (errors.length > 0) {
  console.error(`check-tauri-commands: ${errors.length} mismatch(es) found:`);
  for (const err of errors) console.error(`  - ${err}`);
  process.exit(1);
}

console.log(
  `check-tauri-commands: ok (${defined.size} Rust commands, ${registered.size} registered, ${calls.size} distinct UI calls)`,
);

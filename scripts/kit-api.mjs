#!/usr/bin/env node
/**
 * kit-api.mjs — the Rust kit's public API as text, so a change to it is seen and meant.
 *
 *   node scripts/kit-api.mjs           writes toolkit/API.txt
 *   node scripts/kit-api.mjs --check   fails when toolkit/API.txt is not what the code offers
 *
 * What it lists is what `nidara-kit` promises an app (toolkit/STABILITY.md): every name of `nk::`
 * outside `nk::shell`, with its functions, fields and variants. It reads rustdoc's JSON, which a
 * stable compiler gives only when asked as below; the JSON's own format changes between compilers,
 * the text written here does not.
 */
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const toolkit = join(dirname(fileURLToPath(import.meta.url)), "..", "toolkit");
const out = join(toolkit, "API.txt");
const target = process.env.CARGO_TARGET_DIR ?? join(toolkit, "target");
const crates = {
  nk: "nidara-kit", nk_view: "nk-view", nk_library: "nk-library", nk_files: "nk-files",
  nk_text: "nk-text", nk_wayland: "nk-wayland", nk_render: "nk-render", nk_platform: "nk-platform",
};
const loaded = {};
function load(name) {
  if (loaded[name]) return loaded[name];
  execFileSync("cargo", ["rustdoc", "--locked", "-q", "-p", crates[name], "--lib", "--",
    "-Zunstable-options", "--output-format", "json", "-A", "rustdoc::all"],
  { cwd: toolkit, env: { ...process.env, RUSTC_BOOTSTRAP: "1" }, stdio: ["ignore", "ignore", "inherit"] });
  return loaded[name] = JSON.parse(readFileSync(join(target, "doc", `${name}.json`), "utf8"));
}

const last = (path) => path.split("::").at(-1);
const list = (a, f) => (a ?? []).map(f).join(", ");
function args(a) {
  if (!a) return "";
  const b = a.angle_bracketed;
  if (b) {
    const all = [...b.args.map((x) => x.lifetime ?? (x.type ? type(x.type) : x.const?.expr ?? "_")),
      ...b.constraints.map((c) => c.binding.equality?.type
        ? `${c.name} = ${type(c.binding.equality.type)}` : `${c.name}: …`)];
    return all.length ? `<${all.join(", ")}>` : "";
  }
  const p = a.parenthesized;
  return p ? `(${list(p.inputs, type)})${p.output ? ` -> ${type(p.output)}` : ""}` : "";
}
const path = (p) => last(p.path) + args(p.args);
const bound = (b) => b.trait_bound
  ? (b.trait_bound.modifier === "maybe" ? "?" : "") + path(b.trait_bound.trait)
  : b.outlives ?? "use<…>";
function type(t) {
  const [kind, v] = Object.entries(t)[0];
  switch (kind) {
    case "resolved_path": return path(v);
    case "primitive": case "generic": return v;
    case "tuple": return `(${list(v, type)}${v.length === 1 ? "," : ""})`;
    case "slice": return `[${type(v)}]`;
    case "array": return `[${type(v.type)}; ${v.len}]`;
    case "borrowed_ref": return `&${v.lifetime ? `${v.lifetime} ` : ""}${v.is_mutable ? "mut " : ""}${type(v.type)}`;
    case "raw_pointer": return `*${v.is_mutable ? "mut" : "const"} ${type(v.type)}`;
    case "impl_trait": return `impl ${v.map(bound).join(" + ")}`;
    case "dyn_trait": return `dyn ${v.traits.map((x) => path(x.trait)).join(" + ")}`;
    case "function_pointer": return `fn${signature(v.sig)}`;
    case "qualified_path": return `${type(v.self_type)}::${v.name}`;
    default: return kind;
  }
}
function signature(sig) {
  const inputs = sig.inputs.map(([name, t]) => {
    const text = type(t);
    if (name !== "self") return name === "_" ? text : `${name.replace(/^_/, "")}: ${text}`;
    return text === "Self" ? "self" : text === "&Self" ? "&self" : text === "&mut Self" ? "&mut self" : `self: ${text}`;
  });
  return `(${inputs.join(", ")})${sig.output ? ` -> ${type(sig.output)}` : ""}`;
}
/** Named generics with their bounds; an `impl` argument is in the signature already. */
function generics(g) {
  const names = g.params.filter((p) => !p.kind.type?.is_synthetic).map((p) => {
    const bounds = p.kind.type?.bounds ?? [];
    return p.name + (bounds.length ? `: ${bounds.map(bound).join(" + ")}` : "");
  });
  return names.length ? `<${names.join(", ")}>` : "";
}
const fn = (i) => `fn ${i.name}${generics(i.inner.function.generics)}${signature(i.inner.function.sig)}`;
const hidden = (i) => JSON.stringify(i.attrs).includes("hidden");

/** An item of crate `doc`, as lines under the name an app gives it. */
function describe(doc, item, name, lines) {
  const at = (id) => doc.index[id];
  const [kind, v] = Object.entries(item.inner)[0];
  const old = item.deprecation ? " (deprecated)" : "";
  const push = (text) => lines.add(`${name}${text}${old}`);
  if (kind === "function") return push(` = ${fn(item)}`);
  if (kind === "constant") return push(`: ${type(v.type)}`);
  if (kind === "macro") return push("!");
  if (kind === "type_alias") return push(` = ${type(v.type)}`);
  if (kind === "trait") {
    push(` (trait)${generics(v.generics)}`);
    for (const m of v.items.map(at)) {
      if (!m || hidden(m)) continue;
      const f = m.inner.function;
      lines.add(`${name}::${f ? `${fn(m)}${f.has_body ? "" : " (required)"}` : m.name}`);
    }
    return;
  }
  if (kind !== "struct" && kind !== "enum") return push(` (${kind})`);
  push(` (${kind})${generics(v.generics)}`);
  if (kind === "enum") {
    for (const x of v.variants.map(at)) {
      const k = x.inner.variant.kind;
      const holds = k.tuple ? `(${k.tuple.map((id) => (id == null ? "_" : type(at(id).inner.struct_field))).join(", ")})`
        : k.struct ? ` { ${k.struct.fields.map(at).map((f) => `${f.name}: ${type(f.inner.struct_field)}`).join(", ")} }` : "";
      lines.add(`${name}::${x.name}${holds}`);
    }
  } else {
    for (const f of (v.kind.plain?.fields ?? v.kind.tuple ?? []).filter((id) => id != null).map(at)) {
      if (f) lines.add(`${name}.${f.name}: ${type(f.inner.struct_field)}`);
    }
  }
  for (const i of v.impls.map(at)) {
    const im = i?.inner.impl;
    if (!im || im.is_synthetic || im.blanket_impl) continue;
    if (im.trait) {
      if (!i.attrs.some((a) => a === "automatically_derived")) lines.add(`${name}: ${path(im.trait)}`);
      continue;
    }
    for (const m of im.items.map(at)) {
      if (!m || m.visibility !== "public" || hidden(m)) continue;
      const c = m.inner.assoc_const;
      lines.add(`${name}::${m.inner.function ? fn(m) : `${m.name}${c ? `: ${type(c.type)}` : ""}`}${m.deprecation ? " (deprecated)" : ""}`);
    }
  }
}
/** What `segments` names inside crate `name`, through its own re-exports: [doc, item]. */
function find(name, segments) {
  const doc = load(name);
  let item = doc.index[doc.root];
  for (const [n, segment] of segments.entries()) {
    let next = null;
    for (const child of item.inner.module.items.map((id) => doc.index[id]).filter(Boolean)) {
      const use = child.inner.use;
      if (!use && child.name === segment) next = child;
      else if (use && !use.is_glob && use.name === segment) next = follow(doc, name, child);
      if (next) break;
    }
    if (!next) return null;
    if (Array.isArray(next)) return n === segments.length - 1 ? next : null;
    item = next;
  }
  return [doc, item];
}
function follow(doc, name, child) {
  const use = child.inner.use;
  const own = use.id != null && doc.index[use.id];
  if (own) return own;
  const [root, ...rest] = use.source.replace(/^crate::/, `${name}::`).split("::");
  return crates[root] ? find(root, rest) : [doc, null];
}
function walk(name, doc, module, prefix, lines) {
  for (const child of module.inner.module.items.map((id) => doc.index[id]).filter(Boolean)) {
    if (hidden(child)) continue;
    const use = child.inner.use;
    if (!use) {
      if (child.visibility !== "public") continue;
      if (child.inner.module) {
        if (`${prefix}${child.name}` !== "nk::shell") walk(name, doc, child, `${prefix}${child.name}::`, lines);
      } else describe(doc, child, prefix + child.name, lines);
      continue;
    }
    const parts = use.source.split("::");
    const own = use.id != null && doc.index[use.id];
    const got = own ? [doc, own] : crates[parts[0]] ? find(parts[0], parts.slice(1)) : null;
    if (!got?.[1]) { lines.add(`${prefix}${use.is_glob ? "*" : use.name} = ${use.source}`); continue; }
    const crate = Object.keys(loaded).find((k) => loaded[k] === got[0]);
    if (got[1].inner.module) walk(crate, got[0], got[1], use.is_glob ? prefix : `${prefix}${use.name}::`, lines);
    else describe(got[0], got[1], prefix + use.name, lines);
  }
}

const lines = new Set();
const kit = load("nk");
walk("nk", kit, kit.index[kit.root], "nk::", lines);
const text = `# The public API of nidara-kit: written by scripts/kit-api.mjs (toolkit/STABILITY.md).\n${[...lines].sort().join("\n")}\n`;
if (!process.argv.includes("--check")) {
  writeFileSync(out, text);
  console.log(`kit-api: ${lines.size} lines written to toolkit/API.txt`);
} else {
  const before = new Set(readFileSync(out, "utf8").split("\n"));
  const after = new Set(text.split("\n"));
  const gone = [...before].filter((l) => !after.has(l));
  const come = [...after].filter((l) => !before.has(l));
  for (const l of gone) console.error(`- ${l}`);
  for (const l of come) console.error(`+ ${l}`);
  if (gone.length || come.length) {
    console.error(`kit-api: ${gone.length} gone, ${come.length} new. Meant? Run node scripts/kit-api.mjs and commit`
      + " toolkit/API.txt; for what is gone, follow toolkit/STABILITY.md.");
    process.exit(1);
  }
  console.log(`kit-api: ok, ${lines.size} lines, as written`);
}

# Nidara's strings

`locales/<locale>.json` holds every string the desktop shows, in its twelve languages: a flat
object, key → text, **one pair per line**. English (`en.json`) is the source; a missing key
falls back to English at runtime.

- **One pair per line is load-bearing.** `scripts/ci/i18n-check.mjs` reads the files line by
  line to catch a duplicate key, which a JSON parser would drop silently (the later one wins).
- `translation-state.json` is the ledger of which translations are current against which
  English text: machine-managed, read the header of `scripts/ci/i18n-check.mjs` before
  touching it.

**Who reads them**: `scripts/export-settings-data.mjs` → `/usr/share/nidara/settings-data/i18n/`,
which every Rust program reads through `nk-platform` (`Exports`); `session/daemon/build.rs`,
which embeds Power1's strings; the frozen TypeScript shell (`ui/shell/core/i18n/index.ts`)
until it is deleted (#1204).

## Notes for translators

These were comments in the TypeScript catalogs until 2026-12-15; JSON has no comments.

| Key | Locale | Note |
|---|---|---|
| `settings.ai.group.access` and the other group footers on the AI page | all | They answer what the titles cannot: WHO the group governs. Some permissions apply to every agent, some only to the built-in Assistant. |
| `settings.ai.brain.provider` | all | Provider names are proper nouns and stay untranslated; only the field's label and description are strings. |
| `island.agent.error.*` | all | A turn never ends without a reply or one of these. |
| `consent.*` | all | Fallback button labels only; the portal frontend normally supplies its own, already translated. |
| `settings.accessibility.title` | ru | Abbreviated on purpose: the sidebar label has 170 px, and the full «Специальные возможности» needs 200 px. Kept as the term Russian users know from GNOME, Windows and Android rather than a shorter synonym (143 px). `scripts/dev/text-budget.js` found it and keeps it honest. |

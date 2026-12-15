import GLib from "gi://GLib"

import en from "../../../../i18n/locales/en.json"
import es from "../../../../i18n/locales/es.json"
import fr from "../../../../i18n/locales/fr.json"
import de from "../../../../i18n/locales/de.json"
import ptBR from "../../../../i18n/locales/pt-BR.json"
import ptPT from "../../../../i18n/locales/pt-PT.json"
import it from "../../../../i18n/locales/it.json"
import pl from "../../../../i18n/locales/pl.json"
import nl from "../../../../i18n/locales/nl.json"
import ru from "../../../../i18n/locales/ru.json"
import zhCN from "../../../../i18n/locales/zh-CN.json"
import ja from "../../../../i18n/locales/ja.json"

type TranslationMap = Record<string, string>

const locales: Record<string, TranslationMap> = {
    en,
    es,
    fr,
    de,
    "pt-BR": ptBR,
    "pt-PT": ptPT,
    it,
    pl,
    nl,
    ru,
    "zh-CN": zhCN,
    ja
}

let activeLocale = "en"

export function detectLanguage() {
    const langEnv = GLib.getenv("LANG") || ""
    const l = langEnv.toLowerCase()
    // pt_br must match before the generic pt rule: Brazil gets pt-BR, while
    // pt_PT/pt_AO/pt_MZ/… follow the European norm (pt-PT). Same chain as the
    // greeter's detectLocale().
    if (l.startsWith("en")) activeLocale = "en"
    else if (l.startsWith("es")) activeLocale = "es"
    else if (l.startsWith("fr")) activeLocale = "fr"
    else if (l.startsWith("de")) activeLocale = "de"
    else if (l.startsWith("pt_br")) activeLocale = "pt-BR"
    else if (l.startsWith("pt")) activeLocale = "pt-PT"
    else if (l.startsWith("it")) activeLocale = "it"
    else if (l.startsWith("pl")) activeLocale = "pl"
    else if (l.startsWith("nl")) activeLocale = "nl"
    else if (l.startsWith("ru")) activeLocale = "ru"
    else if (l.startsWith("zh")) activeLocale = "zh-CN"
    else if (l.startsWith("ja")) activeLocale = "ja"
    else activeLocale = "en" // fallback default
}

// Initial detection
detectLanguage()

/** The locale currently in effect ("en", "es", …) — e.g. for dumpState/diagnostics. */
export function currentLocale(): string {
    return activeLocale
}

// Key type derives from `en` — the canonical English-first source of truth. es (and
// future locales) may lag behind; missing translations fall back to en at runtime
// (below). Deriving from `es` would break the typecheck every time an English key is
// added mid-development, which contradicts the i18n workflow (translate in bulk at
// publication, not per-key).
export function t(key: keyof typeof en): string {
    const dict = locales[activeLocale] || locales["en"]
    const text = dict[key]
    if (text !== undefined) return text
    // Fallback to english if translation is missing
    return locales["en"][key as keyof typeof en] || key
}

import Gtk from "gi://Gtk?version=4.0"
import { manifest, type PageDecl, type WhenDecl, type ItemDecl } from "./manifest"
import { listGroup, createRow, settingRow, pageBox, bindWhileRealized, setPageRefresherScope, clearPageRefresherScope, type SettingsNav } from "./SettingsHelpers"
import { getConfigEntry } from "../../core/ConfigRegistry"
import { t } from "../../core/i18n"
import { uiIcon } from "../../core/Icons"
import { build as buildBar } from "./custom/bar"
import { build as buildGaming } from "./custom/gaming"
import { build as buildPower } from "./custom/power"
import { build as buildRegion } from "./custom/region"
import { build as buildAppearance } from "./custom/appearance"
import { build as buildAi } from "./custom/ai"

export interface PageCtx {
    page: Gtk.Widget
    pageId: string
    /** For a custom group that pushes a subpage (Top bar → a widget's Configure). */
    nav?: SettingsNav
}

/** What a builder is told about the slot it fills. `title` and `subtitle` arrive
 *  ALREADY TRANSLATED: the manifest's i18n key is resolved here, once, so a builder
 *  cannot render a label the manifest did not declare — which is the whole point of
 *  declaring one. A decoration and a page header get empty strings: they have no
 *  identity to render. A custom GROUP gets its declared title and no subtitle. */
export interface SlotDecl {
    title: string
    subtitle: string
}

export type ItemBuilder = (slot: SlotDecl) => Gtk.Widget

const NO_LABEL: SlotDecl = { title: "", subtitle: "" }

const PAGE_BUILDERS = {
    bar: buildBar,
    gaming: buildGaming,
    power: buildPower,
    region: buildRegion,
    appearance: buildAppearance,
    ai: buildAi,
} as const

// The compile-time check of builders against the manifest went when the manifest
// became JSON (#1204): this TS Settings no longer ships.

function bindVisibility(widget: Gtk.Widget, page: Gtk.Widget, when: WhenDecl) {
    const entry = getConfigEntry(when.key)
    if (!entry) {
        throw new Error(`[buildPreferencePage] visibleWhen/footerWhen references unknown config key "${when.key}"`)
    }
    const sync = () => {
        const val = String(entry.get())
        widget.visible = when.in.includes(val)
    }
    sync()
    bindWhileRealized(page, () => {
        sync()
        if (entry.subscribe) {
            return entry.subscribe(() => sync())
        }
        return () => {}
    })
}

function bindSensitivity(widget: Gtk.Widget, page: Gtk.Widget, when: WhenDecl) {
    const entry = getConfigEntry(when.key)
    if (!entry) {
        throw new Error(`[buildPreferencePage] sensitiveWhen references unknown config key "${when.key}"`)
    }
    const sync = () => {
        const val = String(entry.get())
        widget.sensitive = when.in.includes(val)
    }
    sync()
    bindWhileRealized(page, () => {
        sync()
        if (entry.subscribe) {
            return entry.subscribe(() => sync())
        }
        return () => {}
    })
}

export function buildPreferencePage(pageId: string, nav?: SettingsNav): Gtk.Widget {
    const pageDecl: PageDecl | undefined = (manifest as readonly PageDecl[]).find((p) => p.id === pageId)
    if (!pageDecl) {
        throw new Error(`[buildPreferencePage] Unknown preference page id: "${pageId}" in manifest`)
    }

    setPageRefresherScope(pageId)
    try {
        const page = pageBox(`${pageId}-page`)
        const ctx: PageCtx = { page, pageId, nav }

        const builderFactory = PAGE_BUILDERS[pageId as keyof typeof PAGE_BUILDERS]
        const builders: Record<string, ItemBuilder> = builderFactory ? builderFactory(ctx) : {}

        if (pageDecl.header) {
            const headerBuilder = builders[pageDecl.header.custom]
            if (!headerBuilder) {
                throw new Error(`[buildPreferencePage] Missing header builder "${pageDecl.header.custom}" on page "${pageId}"`)
            }
            page.append(headerBuilder(NO_LABEL))
        }

        for (const group of (pageDecl.groups ?? [])) {
            if (group.custom) {
                const groupBuilder = builders[group.custom]
                if (!groupBuilder) {
                    throw new Error(`[buildPreferencePage] Missing custom group builder "${group.custom}" on page "${pageId}"`)
                }
                page.append(groupBuilder({ title: group.i18n ? t(group.i18n as any) : "", subtitle: "" }))
                continue
            }

            const title = group.i18n ? t(group.i18n as any) : ""
            const footer = group.footer ? t(group.footer as any) : ""
            const groupWidget = listGroup(title, footer)

            const appendItem = (item: ItemDecl, container: { append(w: Gtk.Widget): void }) => {
                if (typeof item === "string") {
                    if (getConfigEntry(item)?.available?.() === false) return
                    const row = settingRow(item)
                    container.append(row)
                } else if ("custom" in item) {
                    const ib = builders[item.custom]
                    if (!ib) {
                        throw new Error(`[buildPreferencePage] Missing custom item builder "${item.custom}" on page "${pageId}"`)
                    }
                    const row = ib({ title: t(item.i18n as any), subtitle: t(`${item.i18n}.desc` as any) })
                    if (item.visibleWhen) {
                        bindVisibility(row, page, item.visibleWhen)
                    }
                    if (item.sensitiveWhen) {
                        bindSensitivity(row, page, item.sensitiveWhen)
                    }
                    container.append(row)
                } else if ("decoration" in item) {
                    const db = builders[item.decoration]
                    if (!db) {
                        throw new Error(`[buildPreferencePage] Missing decoration builder "${item.decoration}" on page "${pageId}"`)
                    }
                    const row = db(NO_LABEL)
                    if (item.visibleWhen) {
                        bindVisibility(row, page, item.visibleWhen)
                    }
                    if (item.sensitiveWhen) {
                        bindSensitivity(row, page, item.sensitiveWhen)
                    }
                    container.append(row)
                } else if ("disclosure" in item) {
                    const advChevron = new Gtk.Image({ gicon: uiIcon("nd-pan-down"), pixel_size: 16, css_classes: ["nd-icon"] })
                    const advToggleRow = createRow(t(item.disclosure as any), "", advChevron)
                    container.append(advToggleRow)

                    const advInner = new Gtk.Box({ orientation: Gtk.Orientation.VERTICAL })
                    for (const subItem of item.items) {
                        appendItem(subItem, advInner)
                    }
                    const advRevealer = new Gtk.Revealer({ transition_type: Gtk.RevealerTransitionType.SLIDE_DOWN, reveal_child: true })
                    advRevealer.set_child(advInner)
                    const advRevealerRow = new Gtk.ListBoxRow({ activatable: false, selectable: false, css_classes: ["settings-adv-revealer-row"] })
                    advRevealerRow.set_child(advRevealer)
                    container.append(advRevealerRow)

                    groupWidget.listBox.connect("row-activated", (_: Gtk.ListBox, row: Gtk.ListBoxRow) => {
                        if (row !== advToggleRow) return
                        const open = !advRevealer.reveal_child
                        advRevealer.reveal_child = open
                        advChevron.gicon = open ? uiIcon("nd-pan-down") : uiIcon("nd-pan-end")
                    })
                } else if ("key" in item) {
                    // A setting the compositor in use has nothing behind: no row (`available`).
                    if (getConfigEntry(item.key)?.available?.() === false) return
                    const row = settingRow(item.key)
                    if (item.visibleWhen) {
                        bindVisibility(row, page, item.visibleWhen)
                    }
                    if (item.sensitiveWhen) {
                        bindSensitivity(row, page, item.sensitiveWhen)
                    }
                    container.append(row)
                } else {
                    throw new Error(`[buildPreferencePage] Unsupported item in page "${pageId}": ${JSON.stringify(item)}`)
                }
            }

            for (const item of (group.items ?? [])) {
                appendItem(item, groupWidget.listBox)
            }

            if (group.footerWhen) {
                const footerLabel = groupWidget.footerLabel
                if (footerLabel) {
                    bindVisibility(footerLabel, page, group.footerWhen)
                }
            }

            page.append(groupWidget.box)
        }

        return page
    } finally {
        clearPageRefresherScope()
    }
}


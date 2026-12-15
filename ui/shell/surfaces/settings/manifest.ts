// The settings pages, groups and declared items: the DATA lives in
// apps/settings/manifest.json (#1204 step 1→2); these are the frozen TS
// Settings' types over it. ⚠️ NO imports from "gi://".

import type { IconName } from "../../core/Icons"

export type ItemDecl =
    | string                                   // clave registrada → settingRow(clave)
    | { key: string; note?: string; visibleWhen?: WhenDecl; sensitiveWhen?: WhenDecl }
    | { custom: string; i18n: string; key?: string; note?: string; visibleWhen?: WhenDecl; sensitiveWhen?: WhenDecl }
    | { decoration: string; note?: string; visibleWhen?: WhenDecl; sensitiveWhen?: WhenDecl }
    | { disclosure: string; note?: string; items: readonly ItemDecl[] }

export interface WhenDecl {
    key: string
    in: readonly string[]
}

export type FooterWhenDecl = WhenDecl

export interface GroupDecl {
    i18n?: string
    note?: string
    footer?: string
    footerWhen?: WhenDecl
    items?: readonly ItemDecl[]      // exclusivo con `custom`
    custom?: string                  // el CUERPO del grupo lo construye un builder (Power)
    reaches?: readonly string[]      // claves de ajuste que el grupo `custom` dibuja en una SUBPÁGINA
                                     // («Configurar»): cuentan como declaradas aquí, se ubican en esta
                                     // página y entran en la búsqueda, que no recorre subpáginas
}

export type PageKind = "preference" | "browser" | "info"

export interface PageDecl {
    id: string
    kind: PageKind
    label: string                 // clave i18n del título
    icon?: IconName               // el NOMBRE estándar, no el icono: el manifiesto sigue sin `gi://`
    groupStart?: boolean          // divisor de la barra lateral
    parent?: string               // subpágina: no va en la barra lateral
    subtitle?: string             // subpágina: la segunda línea de la fila con que su padre la lista
    builder?: string              // browser/info: nombre del constructor
    reason?: string               // browser/info: POR QUÉ no es declarable. Obligatorio.
    note?: string
    header?: { custom: string; note?: string }   // widget antes del primer grupo (Region)
    groups?: readonly GroupDecl[] // preference
}

import data from "../../../../apps/settings/manifest.json"

export const manifest = data as unknown as readonly PageDecl[]

export default manifest

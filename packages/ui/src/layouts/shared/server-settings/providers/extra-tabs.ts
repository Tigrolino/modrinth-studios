/**
 * Sylvite addition: lets the app add its own server settings tabs,
 * and extra sections inside the built-in tabs, for example for servers
 * hosted on this PC.
 */
import { type Component, inject, provide } from 'vue'

import type { ServerSettingsTabId } from '../tabs'

export type ExtraServerSettingsTab = {
	id: string
	label: string
	icon: Component
	content: Component
	/** The built-in tab it comes after; at the end when missing. */
	after?: ServerSettingsTabId | string
	shown: (serverId: string) => boolean
}

const KEY = Symbol('extra-server-settings-tabs')

export function provideExtraServerSettingsTabs(tabs: ExtraServerSettingsTab[]) {
	provide(KEY, tabs)
}

export function injectExtraServerSettingsTabs(): ExtraServerSettingsTab[] {
	return inject<ExtraServerSettingsTab[]>(KEY, [])
}

/** A section the app adds to the end of a built-in settings tab. */
export type ExtraServerSettingsSection = {
	id: string
	tab: ServerSettingsTabId
	content: Component
	shown: (serverId: string) => boolean
}

const SECTIONS_KEY = Symbol('extra-server-settings-sections')

export function provideExtraServerSettingsSections(sections: ExtraServerSettingsSection[]) {
	provide(SECTIONS_KEY, sections)
}

export function injectExtraServerSettingsSections(
	tab: ServerSettingsTabId,
	serverId: string,
): ExtraServerSettingsSection[] {
	return inject<ExtraServerSettingsSection[]>(SECTIONS_KEY, []).filter(
		(section) => section.tab === tab && section.shown(serverId),
	)
}

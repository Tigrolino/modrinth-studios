/**
 * Modrinth Studios addition: lets the app add its own server settings tabs,
 * for example the extra sections of servers hosted on this PC.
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

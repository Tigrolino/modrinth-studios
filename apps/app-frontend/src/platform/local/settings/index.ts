/**
 * Sylvite addition: the extra settings tabs of servers on this PC.
 * Game rules like the MOTD or difficulty stay in the Properties tab.
 */
import { ServerIcon, UsersIcon } from '@modrinth/assets'
import type { ExtraServerSettingsSection, ExtraServerSettingsTab } from '@modrinth/ui'

import { isLocalServerId } from '../ids'
import BackupsLocationSection from './BackupsLocationSection.vue'
import PlayersPage from './PlayersPage.vue'
import ServerLocationSection from './ServerLocationSection.vue'
import ServerPage from './ServerPage.vue'
import StorageLimitSection from './StorageLimitSection.vue'

export const LOCAL_SERVER_TAB = 'local-server'

export const LOCAL_SETTINGS_TABS: ExtraServerSettingsTab[] = [
	{
		id: 'local-players',
		label: 'Players',
		icon: UsersIcon,
		content: PlayersPage,
		after: 'general',
	},
	{
		id: LOCAL_SERVER_TAB,
		label: 'Server',
		icon: ServerIcon,
		content: ServerPage,
		after: 'local-players',
	},
].map((tab) => ({ ...tab, shown: isLocalServerId }))

export const LOCAL_SETTINGS_SECTIONS: ExtraServerSettingsSection[] = [
	{ id: 'local-server-location', tab: 'general', content: ServerLocationSection },
	{ id: 'local-storage-limit', tab: 'general', content: StorageLimitSection },
	{ id: 'local-backups-location', tab: 'backups', content: BackupsLocationSection },
].map((section) => ({ ...section, shown: isLocalServerId }))

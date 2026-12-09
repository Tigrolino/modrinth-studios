/**
 * Modrinth Studios addition: the extra settings tabs of servers on this PC.
 * Game rules like the MOTD or difficulty stay in the Properties tab.
 */
import { ServerIcon, UsersIcon } from '@modrinth/assets'
import type { ExtraServerSettingsTab } from '@modrinth/ui'

import { isLocalServerId } from '../ids'
import PlayersPage from './PlayersPage.vue'
import ServerPage from './ServerPage.vue'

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

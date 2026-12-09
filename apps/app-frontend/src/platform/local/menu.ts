/**
 * Modrinth Studios addition: the ⋮ menu of a server on this PC, with
 * shortcuts to its folders and join address.
 */
import { BoxesIcon, CopyIcon, FileTextIcon, FolderOpenIcon } from '@modrinth/assets'
import { type ButtonMenuOption, injectNotificationManager } from '@modrinth/ui'
import { useQuery } from '@tanstack/vue-query'
import { computed, type Ref } from 'vue'

import { openPath } from '@/helpers/utils.js'

import type { LocalAddress } from './addresses'
import { localServers } from './bridge'
import { localFlavor } from './content'
import { engineId, isLocalServerId } from './ids'

function contentFolder(software: Parameters<typeof localFlavor>[0]) {
	const flavor = localFlavor(software)
	if (['fabric', 'quilt', 'forge', 'neoforge'].includes(flavor))
		return { name: 'mods', label: 'Open mods folder' }
	if (flavor === 'vanilla') return null
	return { name: 'plugins', label: 'Open plugins folder' }
}

export function useLocalServerMenu(serverId: Ref<string>, addresses: Ref<LocalAddress[]>) {
	const { addNotification } = injectNotificationManager()
	const enabled = computed(() => isLocalServerId(serverId.value))
	const { data: info } = useQuery({
		queryKey: computed(() => ['local-servers', 'info', serverId.value]),
		enabled,
		staleTime: 60_000,
		queryFn: () => localServers.get(engineId(serverId.value)),
	})

	function open(path: string) {
		openPath(path).catch(() =>
			addNotification({ type: 'error', title: 'Could not open the folder', text: path }),
		)
	}

	async function copyAddress() {
		const address =
			addresses.value.find((a) => a.key === 'home') ?? addresses.value.find((a) => a.key === 'pc')
		if (!address) return
		await navigator.clipboard.writeText(address.copy)
		addNotification({ type: 'success', title: 'Address copied', text: address.copy })
	}

	return computed<ButtonMenuOption[]>(() => {
		if (!enabled.value || !info.value) return []
		const folder = info.value.folder
		const separator = folder.includes('\\') ? '\\' : '/'
		const content = contentFolder(info.value.software)
		return [
			{
				id: 'open-folder',
				label: 'Open server folder',
				icon: FolderOpenIcon,
				action: () => open(folder),
			},
			{
				id: 'open-content',
				label: content?.label ?? '',
				icon: BoxesIcon,
				action: () => content && open(`${folder}${separator}${content.name}`),
				shown: !!content,
			},
			{
				id: 'open-logs',
				label: 'Open logs folder',
				icon: FileTextIcon,
				action: () => open(`${folder}${separator}logs`),
			},
			{ type: 'divider' },
			{ id: 'copy-address', label: 'Copy join address', icon: CopyIcon, action: copyAddress },
		]
	})
}

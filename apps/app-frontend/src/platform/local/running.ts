/** Running servers on this PC, for the pill at the top. Also warns when a server's storage is full. */
import { injectNotificationManager } from '@modrinth/ui'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { onBeforeUnmount, onMounted, ref } from 'vue'

import {
	LOCAL_SERVER_EVENT,
	type LocalServerEvent,
	type LocalServerInfo,
	localServers,
} from './bridge'
import { makeLocalServerId } from './ids'

export type RunningLocalServer = {
	id: string
	name: string
	starting: boolean
	/** The server's page, where its console is. */
	link: string
}

export function useRunningLocalServers() {
	const servers = ref<RunningLocalServer[]>([])
	const { addNotification } = injectNotificationManager()

	const toRunning = (info: LocalServerInfo): RunningLocalServer => ({
		id: info.id,
		name: info.name,
		starting: info.state !== 'running',
		link: `/hosting/manage/${makeLocalServerId(info.id)}`,
	})

	async function refresh() {
		const running = await localServers.running().catch(() => [])
		servers.value = running.filter((info) => info.state !== 'installing').map(toRunning)
	}

	async function stop(id: string) {
		await localServers.stop(id)
		await refresh()
	}

	let unlisten: UnlistenFn | undefined
	onMounted(async () => {
		await refresh()
		unlisten = await listen<LocalServerEvent>(LOCAL_SERVER_EVENT, (event) => {
			const payload = event.payload
			if (payload.event === 'state') refresh()
			if (payload.event === 'storage_full') {
				addNotification({
					type: 'warning',
					title: `${payload.name} is out of storage`,
					text: payload.stopped
						? `It used all of its ${payload.limit}, so Sylvite stopped it. Raise the limit in its General settings or delete some files.`
						: `It used all of its ${payload.limit}. It keeps running; raise the limit in its General settings or delete some files.`,
				})
			}
		})
	})
	onBeforeUnmount(() => unlisten?.())

	return { servers, stop }
}

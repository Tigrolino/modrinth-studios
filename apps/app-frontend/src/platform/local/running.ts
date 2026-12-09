/**
 * Modrinth Studios addition: the servers on this PC that are running right
 * now, for the "running" pill at the top of the app.
 */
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
			if (event.payload.event === 'state') refresh()
		})
	})
	onBeforeUnmount(() => unlisten?.())

	return { servers, stop }
}

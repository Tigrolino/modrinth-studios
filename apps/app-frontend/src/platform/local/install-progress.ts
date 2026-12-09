/**
 * Modrinth Studios addition: live install progress of servers on this PC, for
 * the Hosting list and the app's download manager.
 */
import { listen } from '@tauri-apps/api/event'
import { reactive } from 'vue'

import { LOCAL_SERVER_EVENT, type LocalServerEvent, localServers } from './bridge'

export type LocalInstall = {
	name: string
	message: string
	/** 0 to 1, or null while it's unknown. */
	fraction: number | null
	status: 'running' | 'succeeded' | 'failed'
	createdAt: string
	finishedAt?: string
}

export const localInstalls = reactive(new Map<string, LocalInstall>())

let started = false

/** Starts listening once; later calls do nothing. */
export function trackLocalInstalls() {
	if (started) return
	started = true
	void listen<LocalServerEvent>(LOCAL_SERVER_EVENT, async (event) => {
		const payload = event.payload
		if (payload.event === 'install') {
			const current = localInstalls.get(payload.id)
			if (current && current.status === 'running') {
				current.message = payload.message
				current.fraction = payload.fraction
				return
			}
			localInstalls.set(payload.id, {
				name: current?.name ?? 'New server',
				message: payload.message,
				fraction: payload.fraction,
				status: 'running',
				createdAt: new Date().toISOString(),
			})
			const info = await localServers.get(payload.id).catch(() => null)
			const entry = localInstalls.get(payload.id)
			if (info && entry) entry.name = info.name
		} else if (payload.event === 'state' && payload.state !== 'installing') {
			const entry = localInstalls.get(payload.id)
			if (!entry || entry.status !== 'running') return
			entry.finishedAt = new Date().toISOString()
			if (payload.state === 'crashed') {
				entry.status = 'failed'
				entry.message = 'Setup failed. Open the server to see why.'
			} else {
				entry.status = 'succeeded'
				entry.fraction = 1
				entry.message = 'Ready to start'
			}
		}
	})
}

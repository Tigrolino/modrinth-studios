/**
 * Modrinth Studios addition: shared loading and saving for the settings tabs
 * of a server on this PC.
 */
import { injectModrinthServerContext, injectNotificationManager } from '@modrinth/ui'
import { useQueryClient } from '@tanstack/vue-query'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { computed, inject, type InjectionKey, onBeforeUnmount, onMounted, provide, ref } from 'vue'

import {
	LOCAL_SERVER_EVENT,
	type LocalServerEvent,
	type LocalServerInfo,
	type LocalServerOptions,
	localServers,
} from '../bridge'
import { engineId } from '../ids'

type LocalSettings = ReturnType<typeof createLocalSettings>

const LOCAL_SETTINGS_KEY: InjectionKey<LocalSettings> = Symbol('local-settings')

/**
 * The settings of the open server. Sections on one page share a single copy,
 * so saving one section never writes back another section's old values.
 */
export function useLocalSettings(): LocalSettings {
	const existing = inject(LOCAL_SETTINGS_KEY, null)
	if (existing) return existing
	const settings = createLocalSettings()
	provide(LOCAL_SETTINGS_KEY, settings)
	return settings
}

function createLocalSettings() {
	const { serverId } = injectModrinthServerContext()
	const { addNotification } = injectNotificationManager()
	const queryClient = useQueryClient()
	const id = engineId(serverId)

	const info = ref<LocalServerInfo | null>(null)
	const properties = ref<Record<string, string>>({})
	const saving = ref(false)
	const busy = computed(
		() => !!info.value && info.value.state !== 'stopped' && info.value.state !== 'crashed',
	)
	const running = computed(() => info.value?.state === 'running')

	async function reload() {
		const [server, props] = await Promise.all([
			localServers.get(id),
			localServers.getProperties(id).catch(() => ({}) as Record<string, string>),
		])
		info.value = server
		properties.value = props
	}
	let unlisten: UnlistenFn | undefined
	onMounted(async () => {
		await reload()
		unlisten = await listen<LocalServerEvent>(LOCAL_SERVER_EVENT, (event) => {
			const payload = event.payload
			if (payload.event === 'state' && payload.id === id && info.value) {
				info.value = { ...info.value, state: payload.state }
			}
		})
	})
	onBeforeUnmount(() => unlisten?.())

	function fail(error: unknown) {
		addNotification({
			type: 'error',
			title: "Couldn't save that",
			text: (error as { message?: string })?.message ?? String(error),
		})
	}

	function needsStop(action: string) {
		if (!busy.value) return false
		addNotification({
			type: 'warning',
			title: 'The server is still running',
			text: `Stop the server first to ${action}.`,
		})
		return true
	}

	async function run<T>(task: () => Promise<T>): Promise<T | undefined> {
		saving.value = true
		try {
			const result = await task()
			await queryClient.invalidateQueries({ queryKey: ['local-servers'] })
			await queryClient.invalidateQueries({ queryKey: ['servers', 'detail', serverId] })
			return result
		} catch (error) {
			fail(error)
			return undefined
		} finally {
			saving.value = false
		}
	}

	async function saveOptions(patch: Partial<LocalServerOptions>) {
		if (!info.value) return
		const options = { ...info.value.options, ...patch }
		const updated = await run(() => localServers.edit(id, { options }))
		if (updated) info.value = updated
	}

	async function saveProperties(patch: Record<string, string>) {
		const done = await run(async () => {
			await localServers.setProperties(id, patch)
			return true
		})
		if (done) properties.value = { ...properties.value, ...patch }
	}

	return {
		id,
		serverId,
		info,
		properties,
		saving,
		busy,
		running,
		reload,
		run,
		saveOptions,
		saveProperties,
		fail,
		needsStop,
	}
}

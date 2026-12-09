/**
 * Modrinth Studios addition: the join addresses of a server on this PC, shown
 * next to its name (this PC, the home network and Bedrock).
 */
import { HomeIcon, MonitorIcon, SmartphoneIcon } from '@modrinth/assets'
import { useQuery, useQueryClient } from '@tanstack/vue-query'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { type Component, computed, onBeforeUnmount, onMounted, type Ref } from 'vue'

import { LOCAL_SERVER_EVENT, type LocalServerEvent, localServers } from './bridge'
import { engineId, isLocalServerId } from './ids'

export type LocalAddress = {
	key: string
	prefix?: string
	label: string
	copy: string
	tooltip: string
	icon: Component
}

const withPort = (host: string, port: number) => (port === 25565 ? host : `${host}:${port}`)

export function useLocalServerAddresses(serverId: Ref<string>) {
	const queryClient = useQueryClient()
	const enabled = computed(() => isLocalServerId(serverId.value))
	const queryKey = computed(() => ['local-servers', 'addresses', serverId.value])

	const { data } = useQuery({
		queryKey,
		enabled,
		staleTime: 30_000,
		queryFn: async () => {
			const id = engineId(serverId.value)
			const [info, properties] = await Promise.all([
				localServers.get(id),
				localServers.getProperties(id).catch(() => ({}) as Record<string, string>),
			])
			return { info, onlyThisPc: properties['server-ip'] === '127.0.0.1' }
		},
	})

	let unlisten: UnlistenFn | undefined
	onMounted(async () => {
		unlisten = await listen<LocalServerEvent>(LOCAL_SERVER_EVENT, (event) => {
			if (event.payload.event === 'state' && enabled.value)
				queryClient.invalidateQueries({ queryKey: queryKey.value })
		})
	})
	onBeforeUnmount(() => unlisten?.())

	return computed<LocalAddress[]>(() => {
		if (!enabled.value || !data.value) return []
		const { info, onlyThisPc } = data.value
		const addresses: LocalAddress[] = [
			{
				key: 'pc',
				prefix: 'This PC',
				label: withPort('localhost', info.port),
				copy: withPort('localhost', info.port),
				tooltip: 'Join from this PC. Click to copy',
				icon: MonitorIcon,
			},
		]
		if (info.lan_ip && !onlyThisPc) {
			addresses.push({
				key: 'home',
				prefix: 'Home network',
				label: withPort(info.lan_ip, info.port),
				copy: withPort(info.lan_ip, info.port),
				tooltip: 'Friends on the same Wi-Fi or network. Click to copy',
				icon: HomeIcon,
			})
		}
		if (info.bedrock_port) {
			const host = onlyThisPc ? 'localhost' : (info.lan_ip ?? 'localhost')
			addresses.push({
				key: 'bedrock',
				prefix: 'Bedrock',
				label: `${host} · port ${info.bedrock_port}`,
				copy: `${host}:${info.bedrock_port}`,
				tooltip: 'Bedrock players (phones, consoles): add a server with this address and port',
				icon: SmartphoneIcon,
			})
		}
		return addresses
	})
}

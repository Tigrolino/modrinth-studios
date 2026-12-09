/**
 * Modrinth Studios addition: maps servers on this PC onto the Archon server
 * shapes the hosting UI expects.
 */
import type { Archon } from '@modrinth/api-client'

import { type LocalServerInfo, localServers, type LocalServerSoftware } from './bridge'
import { engineId, LOCAL_FAKE_JWT, LOCAL_WORLD_ID, localNodeHost, makeLocalServerId } from './ids'

export const SOFTWARE_NAMES: Record<LocalServerSoftware, string> = {
	vanilla: 'Vanilla',
	paper: 'Paper',
	purpur: 'Purpur',
	folia: 'Folia',
	leaves: 'Leaves',
	velocity: 'Velocity',
	fabric: 'Fabric',
	quilt: 'Quilt',
	neoforge: 'NeoForge',
	forge: 'Forge',
	arclight_neoforge: 'Arclight (NeoForge)',
	arclight_forge: 'Arclight (Forge)',
	arclight_fabric: 'Arclight (Fabric)',
	youer: 'Youer',
	banner: 'Banner',
	spongevanilla: 'Sponge',
	pumpkin: 'Pumpkin',
}

/** Loader shown by Archon's v0 server object (drives the UI's labels). */
function archonLoader(software: LocalServerSoftware): Archon.Servers.v0.Loader {
	switch (software) {
		case 'purpur':
			return 'Purpur'
		case 'fabric':
		case 'arclight_fabric':
		case 'banner':
			return 'Fabric'
		case 'quilt':
			return 'Quilt'
		case 'forge':
		case 'arclight_forge':
			return 'Forge'
		case 'neoforge':
		case 'arclight_neoforge':
		case 'youer':
			return 'NeoForge'
		case 'vanilla':
		case 'spongevanilla':
			return 'Vanilla'
		default:
			return 'Paper'
	}
}

/** Pumpkin release tags look like `0.2.2+26.3-26.60`: Pumpkin, Java and Bedrock versions. */
export function pumpkinVersion(tag: string | null): string | null {
	if (!tag) return null
	return tag.includes('+') ? tag.split('+')[0] : tag
}

export function pumpkinMinecraft(tag: string | null): string | null {
	const match = tag?.match(/\+([^-]+)/)
	return match ? match[1] : ''
}

function modrinthLoader(software: LocalServerSoftware): string {
	switch (software) {
		case 'velocity':
		case 'pumpkin':
		case 'folia':
		case 'purpur':
		case 'paper':
			return software
		default:
			return archonLoader(software).toLowerCase()
	}
}

export function toArchonServerV0(info: LocalServerInfo): Archon.Servers.v0.Server & {
	studio_local: { software: LocalServerSoftware; folder: string; sandboxed: boolean }
	studio_loader_label?: string
} {
	const serverId = makeLocalServerId(info.id)
	return {
		server_id: serverId,
		name: info.name,
		owner_id: 'local',
		net: { ip: 'localhost', port: info.port, domain: '' },
		game: 'Minecraft',
		backup_quota: 0,
		used_backup_quota: 0,
		status: info.state === 'installing' ? 'installing' : 'available',
		suspension_reason: null,
		loader: archonLoader(info.software),
		loader_version: info.software === 'pumpkin' ? pumpkinVersion(info.build) : info.build,
		mc_version: info.software === 'pumpkin' ? pumpkinMinecraft(info.build) : info.game_version,
		studio_loader_label: info.software === 'pumpkin' ? 'Pumpkin' : undefined,
		upstream: null,
		sftp_username: '',
		sftp_password: '',
		sftp_host: '',
		datacenter: 'This PC',
		notices: [],
		node: { token: LOCAL_FAKE_JWT, instance: localNodeHost(serverId) },
		flows: { intro: false },
		is_medal: false,
		current_user_permissions: -1,
		locked_since: null,
		icon: null,
		studio_local: { software: info.software, folder: info.folder, sandboxed: info.sandboxed },
	}
}

export function toArchonServerV1(info: LocalServerInfo): Archon.Servers.v1.ServerFull {
	const serverId = makeLocalServerId(info.id)
	return {
		id: serverId,
		name: info.name,
		subdomain: '',
		specs: { cpu: 0, memory_mb: info.memory_mb, storage_mb: 0, swap_mb: 0 },
		sftp_username: '',
		sftp_password: '',
		tags: ['local'],
		auto_restart_on_crash: info.options.restart_on_crash,
		drop_client_mods: false,
		location: {
			status: 'assigned',
			location_metadata: {
				region: 'This PC',
				region_should_be_user_displayed: false,
				hostname: 'localhost',
				url_host: localNodeHost(serverId),
				is_decommissioned_node: false,
			},
		},
		icon: null,
		worlds: [
			{
				id: LOCAL_WORLD_ID,
				name: 'World',
				update_channel: 'release',
				created_at: info.created,
				is_active: true,
				download_method: { method_type: 'direct_node_download' },
				backups: [],
				content: {
					shared_instance_id: null,
					shared_instance_needs_update: false,
					requires_restart: false,
					modloader: modrinthLoader(info.software),
					modloader_version: info.build ?? '',
					game_version: info.game_version,
					java_version: info.java_major,
					invocation: '',
					original_invocation: '',
				},
				readiness: { data_synchronized_fetched: true },
			},
		],
	}
}

export function fetchLocalServer(serverId: string): Promise<LocalServerInfo> {
	return localServers.get(engineId(serverId))
}

export async function listLocalServers(): Promise<ReturnType<typeof toArchonServerV0>[]> {
	return (await localServers.list()).map(toArchonServerV0)
}

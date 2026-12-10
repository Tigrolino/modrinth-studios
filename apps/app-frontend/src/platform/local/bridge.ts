/**
 * Sylvite addition: calls into Sylvite's local server engine
 * (apps/app/src/api/local_servers.rs).
 */
import { invoke } from '@tauri-apps/api/core'

export type LocalServerSoftware =
	| 'vanilla'
	| 'paper'
	| 'purpur'
	| 'folia'
	| 'leaves'
	| 'velocity'
	| 'fabric'
	| 'quilt'
	| 'neoforge'
	| 'forge'
	| 'arclight_neoforge'
	| 'arclight_forge'
	| 'arclight_fabric'
	| 'youer'
	| 'banner'
	| 'spongevanilla'
	| 'pumpkin'

export type LocalServerState =
	| 'stopped'
	| 'installing'
	| 'starting'
	| 'running'
	| 'stopping'
	| 'crashed'

export type LocalServerInfo = {
	id: string
	name: string
	software: LocalServerSoftware
	game_version: string
	build: string | null
	memory_mb: number
	port: number
	launch: unknown
	java_major: number | null
	created: string
	install_error: string | null
	loader_version: string | null
	bedrock_port: number | null
	modpack: LocalModpackSource | null
	options: LocalServerOptions
	lan_ip: string | null
	state: LocalServerState
	installed: boolean
	sandboxed: boolean
	folder: string
	backups_folder: string
}

export type LocalServerEvent =
	| { event: 'console'; id: string; line: string }
	| { event: 'state'; id: string; state: LocalServerState; exit_code: number | null }
	| { event: 'install'; id: string; message: string; fraction: number | null }
	| { event: 'storage_full'; id: string; name: string; limit: string; stopped: boolean }

export type LocalServerStats = {
	memory_bytes?: number
	cpu_percent?: number
	uptime_secs?: number
	memory_limit_bytes: number
	disk_bytes: number
	disk_limit_bytes: number | null
}

export type LocalFileEntry = {
	name: string
	path: string
	is_file: boolean
	size: number
	modified: number
	created: number
}

export type AnalyticsSampleRecord = {
	t: number
	cpu: number | null
	ram: number | null
	ramTotal: number | null
	rx: number | null
	tx: number | null
	players: number | null
	maxPlayers: number | null
	ping: number | null
	up: 0 | 1
}

export type CloseBehavior = 'ask' | 'keep_running' | 'stop_servers'

export type LocalGameVersion = { id: string; stable: boolean }

export type LocalModpackSource = {
	url: string
	project_id?: string | null
	version_id?: string | null
	title?: string | null
}

export type CreateLocalServerRequest = {
	name: string
	software: LocalServerSoftware
	game_version: string
	memory_mb?: number
	port?: number
	accept_eula: boolean
	properties?: Record<string, string>
	bedrock?: boolean
	world_from?: string | null
	modpack?: LocalModpackSource | null
	instance?: LocalInstanceSource | null
	loader_version?: string | null
	location?: string | null
	backups_location?: string | null
	existing?: string | null
}

export type LocalDetectedServer = {
	folder: string
	name: string
	software: LocalServerSoftware | null
	game_version: string | null
	port: number | null
}

export type LocalDefaultLocations = {
	servers: string
	backups: string
}

export type LocalInstanceSource = {
	path: string
	files: string[]
	folders: string[]
}

export type LocalServerOptions = {
	auto_start: boolean
	boot_start: boolean
	restart_on_crash: boolean
	daily_restart: string | null
	stop_when_empty_minutes: number | null
	java_major: number | null
	performance_flags: boolean
	extra_jvm_args: string
	storage_limit_mb: number | null
	storage_enforce: boolean
}

export type LocalPlayerList = 'whitelist' | 'ops' | 'banned'
export type LocalPlayer = { name: string; uuid: string }
export type LocalPlayers = Record<LocalPlayerList, LocalPlayer[]>

export type LocalJavaInfo = { major: number | null; installed: boolean }
export type LocalBedrockSupport = { available: boolean; reason: string | null }

export type LocalBackup = {
	id: string
	name: string
	created: string
	size: number
	locked: boolean
	automated: boolean
	error: string | null
}

export type LocalBackupList = {
	backups: LocalBackup[]
	active: { backup_id: string; kind: 'create' | 'restore'; started: string }[]
	auto: { keep: number; interval_hours: number }
	limit: number
	next_auto: string | null
}

export const LOCAL_SERVER_EVENT = 'local-server-event'
export const CLOSE_REQUESTED_EVENT = 'local-servers-close-requested'

const call = <T>(command: string, args?: Record<string, unknown>) =>
	invoke<T>(`plugin:local-servers|local_servers_${command}`, args)

export const localServers = {
	list: () => call<LocalServerInfo[]>('list'),
	get: (id: string) => call<LocalServerInfo>('get', { id }),
	running: () => call<LocalServerInfo[]>('running'),
	start: (id: string) => call<void>('start', { id }),
	stop: (id: string) => call<void>('stop', { id }),
	restart: (id: string) => call<void>('restart', { id }),
	kill: (id: string) => call<void>('kill', { id }),
	sendCommand: (id: string, command: string) => call<void>('send_command', { id, command }),
	console: (id: string) => call<string[]>('console', { id }),
	stats: (id: string) => call<LocalServerStats>('stats', { id }),
	edit: (
		id: string,
		edit: { name?: string; memory_mb?: number; port?: number; options?: LocalServerOptions },
	) => call<LocalServerInfo>('edit', { id, edit }),
	setBedrock: (id: string, enabled: boolean) =>
		call<LocalServerInfo>('set_bedrock', { id, enabled }),
	prepareJavaPlugins: (id: string) => call<boolean>('prepare_java_plugins', { id }),
	repairPackContent: (id: string) => call<boolean>('repair_pack_content', { id }),
	players: (id: string) => call<LocalPlayers>('players', { id }),
	editPlayers: (id: string, list: LocalPlayerList, add: boolean, name: string) =>
		call<void>('edit_players', { id, list, add, name }),
	resetWorld: (id: string, seed: string | null) => call<void>('reset_world', { id, seed }),
	replaceWorld: (id: string, source: string) => call<void>('replace_world', { id, source }),
	getProperties: (id: string) => call<Record<string, string>>('get_properties', { id }),
	setProperties: (id: string, properties: Record<string, string>) =>
		call<void>('set_properties', { id, properties }),
	remove: (id: string) => call<void>('delete', { id }),
	reinstall: (id: string) => call<void>('reinstall', { id }),
	analytics: (id: string) => call<AnalyticsSampleRecord[]>('analytics', { id }),
	clearAnalytics: (id: string) => call<void>('clear_analytics', { id }),
	getCloseBehavior: () => call<CloseBehavior>('get_close_behavior'),
	setCloseBehavior: (behavior: CloseBehavior) => call<void>('set_close_behavior', { behavior }),
	closeChoice: (keepRunning: boolean, remember: boolean) =>
		call<void>('close_choice', { keepRunning, remember }),
	versions: (software: LocalServerSoftware) => call<LocalGameVersion[]>('versions', { software }),
	suggestPort: () => call<number>('suggest_port'),
	defaultLocations: () => call<LocalDefaultLocations>('default_locations'),
	detectExisting: (folder: string) => call<LocalDetectedServer>('detect_existing', { folder }),
	moveServerFolder: (id: string, parent: string) =>
		call<LocalServerInfo>('move_server_folder', { id, parent }),
	moveBackupsFolder: (id: string, parent: string) =>
		call<LocalServerInfo>('move_backups_folder', { id, parent }),
	create: (request: CreateLocalServerRequest) => call<LocalServerInfo>('create', { request }),
	javaInfo: (software: LocalServerSoftware, gameVersion: string) =>
		call<LocalJavaInfo>('java_info', { software, gameVersion }),
	bedrockSupport: (software: LocalServerSoftware, gameVersion: string) =>
		call<LocalBedrockSupport>('bedrock_support', { software, gameVersion }),
}

export const localBackups = {
	list: (id: string) => call<LocalBackupList>('backups', { id }),
	create: (id: string, name?: string | null) => call<string>('backup_create', { id, name }),
	remove: (id: string, backupId: string) => call<void>('backup_delete', { id, backupId }),
	edit: (id: string, backupId: string, edit: { name?: string; locked?: boolean }) =>
		call<void>('backup_edit', { id, backupId, ...edit }),
	restore: (id: string, backupId: string) => call<void>('backup_restore', { id, backupId }),
	setAuto: (id: string, keep?: number, intervalHours?: number, limit?: number) =>
		call<void>('backup_set_auto', { id, keep, intervalHours, limit }),
}

/** Saves a server file or backup to where the person picked with selectExternal. */
export function saveLocalServerFile(
	saveId: string,
	serverId: string,
	target: { backupId: string } | { path: string },
): Promise<string> {
	return invoke('plugin:files|files_save_local_server', {
		saveId,
		serverId,
		backupId: 'backupId' in target ? target.backupId : null,
		path: 'path' in target ? target.path : null,
	})
}

export const localFiles = {
	list: (id: string, path: string) => call<LocalFileEntry[]>('fs_list', { id, path }),
	stat: (id: string, path: string) => call<LocalFileEntry>('fs_stat', { id, path }),
	read: (id: string, path: string) => call<ArrayBuffer>('fs_read', { id, path }),
	write: (id: string, path: string, bytes: ArrayBuffer) =>
		invoke<void>('plugin:local-servers|local_servers_fs_write', bytes, {
			headers: {
				'x-server-id': encodeURIComponent(id),
				'x-path': encodeURIComponent(path),
			},
		}),
	copyIn: (id: string, path: string, source: string) =>
		call<void>('fs_copy_in', { id, path, source }),
	createFolder: (id: string, path: string) => call<void>('fs_create_folder', { id, path }),
	rename: (id: string, from: string, to: string) => call<void>('fs_rename', { id, from, to }),
	remove: (id: string, paths: string[]) => call<void>('fs_delete', { id, paths }),
	unzip: (id: string, path: string) => call<void>('fs_unzip', { id, path }),
	zip: (id: string, parent: string, names: string[], target: string) =>
		call<string>('fs_zip', { id, parent, names, target }),
}

/**
 * Modrinth Studios addition: answers the hosting UI's Archon/Kyros requests
 * for servers on this PC from Sylvite's local engine. Anything not handled
 * throws a clear "not available yet" error instead of reaching Modrinth.
 */
import {
	type Archon,
	isLocalFile,
	ModrinthApiError,
	type RequestContext,
} from '@modrinth/api-client'

import { listBackupsQueue, patchBackupOptions } from './backups'
import { localBackups, localFiles, localServers } from './bridge'
import {
	addAddons,
	contentDirectory,
	deleteAddons,
	getAddons,
	type LocalContentInfo,
	localFlavor,
	setAddonEnabled,
	updateAddons,
	updateManifest,
} from './content'
import { engineId, LOCAL_FAKE_JWT, LOCAL_WORLD_ID, localNodeHost } from './ids'
import { fetchLocalServer, toArchonServerV0, toArchonServerV1 } from './server'
import { createLocalSyncStream, emitLocalSyncEvent } from './socket'

export class LocalUnsupportedError extends ModrinthApiError {
	constructor(feature: string) {
		super(`${feature} isn't available yet for servers on this PC.`, { statusCode: 501 })
	}
}

function notFound(message: string) {
	return new ModrinthApiError(message, { statusCode: 404 })
}

type Route = {
	method: string
	segments: string[]
	params: Record<string, unknown>
	body: unknown
	query: URLSearchParams
	context: RequestContext
	serverId: string
	id: string
}

const KNOWN_PROPERTIES = [
	'allow-cheats',
	'allow-flight',
	'difficulty',
	'enforce-whitelist',
	'force-gamemode',
	'gamemode',
	'generate-structures',
	'generator-settings',
	'hardcore',
	'level-seed',
	'level-type',
	'max-players',
	'max-tick-time',
	'motd',
	'pause-when-empty-seconds',
	'player-idle-timeout',
	'require-resource-pack',
	'resource-pack',
	'resource-pack-id',
	'resource-pack-sha1',
	'simulation-distance',
	'spawn-protection',
	'sync-chunk-writes',
	'view-distance',
	'white-list',
]

/** Shown in the Players and Server tabs instead, so they aren't listed twice. */
const SETTINGS_TAB_PROPERTIES = ['white-list', 'enforce-whitelist', 'server-ip', 'server-port']

function splitPath(path: string): { segments: string[]; query: URLSearchParams } {
	const [pathname, search = ''] = path.split('?')
	return {
		segments: pathname.split('/').filter(Boolean).map(decodeURIComponent),
		query: new URLSearchParams(search),
	}
}

export function normalizePath(path: string | null | undefined): string {
	const parts = (path ?? '/').replace(/\\/g, '/').split('/').filter(Boolean)
	return `/${parts.join('/')}`
}

async function bodyText(body: unknown): Promise<string> {
	if (typeof body === 'string') return body
	if (body instanceof Blob) return body.text()
	if (body instanceof ArrayBuffer) return new TextDecoder().decode(body)
	return JSON.stringify(body ?? '')
}

async function getProperties(id: string): Promise<Archon.Content.v1.PropertiesFields> {
	const map = await localServers.getProperties(id)
	const known: Record<string, string | null> = {}
	const custom: Record<string, string> = {}
	for (const [key, value] of Object.entries(map)) {
		if (SETTINGS_TAB_PROPERTIES.includes(key)) continue
		if (KNOWN_PROPERTIES.includes(key)) known[key.replace(/-/g, '_')] = value
		else custom[key] = value
	}
	return { known: known as Archon.Content.v1.KnownPropertiesFields, custom }
}

async function patchProperties(id: string, patch: Archon.Content.v1.PatchPropertiesFields) {
	const changes: Record<string, string> = {}
	for (const [key, value] of Object.entries(patch.known ?? {})) {
		if (value !== undefined && value !== null) changes[key.replace(/_/g, '-')] = String(value)
	}
	for (const [key, value] of Object.entries(patch.custom ?? {})) {
		if (value !== undefined && value !== null) changes[key] = String(value)
	}
	await localServers.setProperties(id, changes)
}

async function readIcon(id: string): Promise<Blob> {
	try {
		return new Blob([await localFiles.read(id, '/server-icon.png')], { type: 'image/png' })
	} catch {
		throw notFound('No server icon')
	}
}

async function sha256Hex(blob: Blob): Promise<string> {
	const digest = await crypto.subtle.digest('SHA-256', await blob.arrayBuffer())
	return [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, '0')).join('')
}

/** Minecraft only shows 64×64 PNG server icons. */
async function toMinecraftIcon(image: Blob): Promise<Blob> {
	const bitmap = await createImageBitmap(image)
	const canvas = document.createElement('canvas')
	canvas.width = canvas.height = 64
	canvas.getContext('2d')?.drawImage(bitmap, 0, 0, 64, 64)
	return new Promise((resolve, reject) =>
		canvas.toBlob((blob) => (blob ? resolve(blob) : reject(new Error('Bad image'))), 'image/png'),
	)
}

async function startupOptions(id: string): Promise<Archon.Content.v1.RuntimeOptions> {
	const info = await localServers.get(id)
	return {
		java_version: info.java_major,
		jre_vendor: 'temurin',
		original_invocation: '',
		startup_command: '',
	}
}

async function routeArchon(route: Route): Promise<unknown> {
	const { method, id, serverId, body } = route
	const rest = route.segments.slice(2)
	const at = (i: number) => rest[i]
	const version = route.context.options.version

	if (rest.length === 0 && method === 'GET') {
		const info = await fetchLocalServer(serverId)
		return version === 1 ? toArchonServerV1(info) : toArchonServerV0(info)
	}

	switch (at(0)) {
		case 'fs':
			return { url: `https://${localNodeHost(serverId)}/modrinth/v0/fs`, token: LOCAL_FAKE_JWT }
		case 'ws':
			return { url: `local://${serverId}`, token: LOCAL_FAKE_JWT }
		case 'power': {
			const action = String((body as { action?: string })?.action ?? '').toLowerCase()
			if (action === 'start') await localServers.start(id)
			else if (action === 'stop') await localServers.stop(id)
			else if (action === 'restart') await localServers.restart(id)
			else if (action === 'kill') await localServers.kill(id)
			else throw new LocalUnsupportedError(`The "${action}" power action`)
			return undefined
		}
		case 'name': {
			const name = (body as { name: string }).name
			await localServers.edit(id, { name })
			emitLocalSyncEvent(serverId, { type: 'server.patch', name, subdomain: '' })
			return undefined
		}
		case 'notices':
		case 'flows':
			return undefined
		case 'startup':
			if (method === 'GET') {
				const options = await startupOptions(id)
				const java = options.java_version ?? 21
				return {
					invocation: '',
					original_invocation: '',
					jdk_version: java >= 21 ? 'lts21' : java >= 17 ? 'lts17' : java >= 11 ? 'lts11' : 'lts8',
					jdk_build: 'temurin',
				}
			}
			break
		case 'allocations':
			if (method === 'GET') return []
			break
		case 'users':
			if (method === 'GET' && !at(1)) return []
			break
		case 'action-log':
			if (method === 'GET')
				return { data: [], users: {}, addons: {}, versions: {}, next_offset: null }
			if (method === 'DELETE') return undefined
			break
		case 'icon': {
			if (at(1) === 'metadata') {
				const icon = await readIcon(id)
				return { hash: await sha256Hex(icon), config: null }
			}
			if (method === 'GET') return readIcon(id)
			if (method === 'DELETE') {
				await localFiles.remove(id, ['/server-icon.png'])
				emitLocalSyncEvent(serverId, { type: 'server.icon.patch', server_icon_hash: null })
				return undefined
			}
			if (method === 'PUT') {
				let image: Blob | null = null
				if (body instanceof Blob) image = body
				else if (body instanceof FormData) {
					image = ([...body.values()].find((v) => v instanceof Blob) as Blob | undefined) ?? null
				}
				if (!image) throw new LocalUnsupportedError('Generated icons')
				const icon = await toMinecraftIcon(image)
				await localFiles.write(id, '/server-icon.png', await icon.arrayBuffer())
				const hash = await sha256Hex(icon)
				emitLocalSyncEvent(serverId, { type: 'server.icon.patch', server_icon_hash: hash })
				return { hash, config: null }
			}
			break
		}
		case 'worlds':
			return routeWorld(route, rest.slice(2))
	}
	throw new LocalUnsupportedError(`${method} ${rest.join('/')}`)
}

async function contentInfo(route: Route): Promise<LocalContentInfo> {
	const info = await fetchLocalServer(route.serverId)
	return {
		ref: { serverId: route.serverId, id: route.id },
		flavor: localFlavor(info.software),
		loaderVersion: info.build,
		mcVersion: info.software === 'pumpkin' ? null : info.game_version,
		bedrock: info.bedrock_port !== null,
	}
}

async function routeWorld(route: Route, rest: string[]): Promise<unknown> {
	const { method, id, body } = route
	if (rest.length === 0 && method === 'PATCH') return undefined
	switch (rest[0]) {
		case 'select-download':
			return { method_type: 'direct_node_download' }
		case 'properties':
			if (method === 'GET') return getProperties(id)
			await patchProperties(id, body as Archon.Content.v1.PatchPropertiesFields)
			return undefined
		case 'options':
			if (rest[1] === 'startup' && method === 'GET') return startupOptions(id)
			break
		case 'addons':
			return routeAddons(route, rest[1])
		case 'content':
			if (rest[1] === 'unlink-modpack') {
				await updateManifest({ serverId: route.serverId, id }, (manifest) => {
					manifest.modpack = null
					for (const entry of Object.values(manifest.files)) delete entry.from_modpack
				})
				emitLocalSyncEvent(route.serverId, { type: 'protocol.reset' })
				return undefined
			}
			if (rest[1] === 'repair') {
				await repairPackContent(route.serverId, id)
				return undefined
			}
			if (rest[1] === 'restore-client-files') return { backup_id: null }
			break
		case 'backups-queue':
		case 'backups':
			return routeBackups(route, rest.slice(1), rest[0] === 'backups')
	}
	throw new LocalUnsupportedError(`${method} worlds/${rest.join('/')}`)
}

const repairedPacks = new Set<string>()

async function repairPackContent(serverId: string, id: string) {
	try {
		if (await localServers.repairPackContent(id))
			emitLocalSyncEvent(serverId, { type: 'protocol.reset' })
	} catch (error) {
		console.error('Could not check the modpack content', error)
	}
}

type AddonItems = { items: Archon.Content.v1.RemoveAddonRequest[] }

async function routeAddons(route: Route, action: string | undefined): Promise<unknown> {
	const { method, body, query } = route
	const info = await contentInfo(route)
	if (!action && method === 'GET') {
		if (!repairedPacks.has(route.serverId)) {
			repairedPacks.add(route.serverId)
			void repairPackContent(route.serverId, route.id)
		}
		return getAddons(info, query)
	}
	if (!action && method === 'POST') {
		await addAddons(info, [body as Archon.Content.v1.AddAddonRequest])
		return undefined
	}
	switch (action) {
		case 'install-many':
			await addAddons(info, body as Archon.Content.v1.AddAddonRequest[])
			return undefined
		case 'delete':
			await deleteAddons(info, [body as Archon.Content.v1.RemoveAddonRequest])
			return undefined
		case 'delete-many':
			await deleteAddons(info, (body as AddonItems).items)
			return undefined
		case 'disable':
		case 'enable':
			await setAddonEnabled(info, [
				{ ...(body as Archon.Content.v1.RemoveAddonRequest), enabled: action === 'enable' },
			])
			return undefined
		case 'disable-many':
		case 'enable-many':
			await setAddonEnabled(
				info,
				(body as AddonItems).items.map((item) => ({ ...item, enabled: action === 'enable-many' })),
			)
			return undefined
		case 'set-enabled-server':
			await setAddonEnabled(info, [body as Archon.Content.v1.SetAddonEnabledRequest])
			return undefined
		case 'set-enabled-player':
		case 'set-locked-side-toggle':
		case 'complete-side-type-review':
			return undefined
		case 'update': {
			if (method === 'GET') {
				const filename = query.get('filename') ?? ''
				const addons = await getAddons(info, new URLSearchParams({ updates: 'true' }))
				const addon = addons.addons?.find((a) => a.filename === filename)
				if (!addon) throw notFound(`${filename} not found`)
				return addon
			}
			await updateAddons(info, [body as Archon.Content.v1.UpdateAddonRequest])
			return undefined
		}
		case 'update-many':
			await updateAddons(info, (body as { addons: Archon.Content.v1.UpdateAddonRequest[] }).addons)
			return undefined
	}
	throw new LocalUnsupportedError(`${method} addons/${action ?? ''}`)
}

async function routeBackups(route: Route, rest: string[], legacy: boolean): Promise<unknown> {
	const { method, id, serverId, body } = route
	if (rest.length === 0 && method === 'GET') {
		const queue = await listBackupsQueue(id, false)
		if (!legacy) return queue
		return queue.backups.map((b) => ({
			id: b.id,
			physical_id: b.id,
			name: b.name,
			created_at: b.created_at,
			automated: b.automated,
			status: b.status,
			interrupted: false,
			ongoing: b.status === 'in_progress',
			locked: b.locked,
		}))
	}
	if (rest[0] === 'with-options') {
		if (method === 'GET') return listBackupsQueue(id, true)
		return patchBackupOptions(id, body as Archon.BackupsQueue.v1.PatchWorldBackupOptions)
	}
	if (rest.length === 0 && method === 'POST') {
		const backupId = await localBackups.create(id, (body as { name?: string } | null)?.name ?? null)
		emitLocalSyncEvent(serverId, { type: 'backup.new', id: backupId })
		return { id: backupId }
	}
	if (rest[0] === 'history') {
		if (rest[3] === 'ack') return undefined
		throw new LocalUnsupportedError('Cancelling backups')
	}
	if (rest[0] === 'delete-many') {
		for (const backupId of (body as { backup_ids: string[] }).backup_ids)
			await localBackups.remove(id, backupId)
		return undefined
	}
	const backupId = rest[0]
	if (backupId && !rest[1]) {
		if (method === 'DELETE') {
			await localBackups.remove(id, backupId)
			emitLocalSyncEvent(serverId, {
				type: 'backup.delete',
				world_id: LOCAL_WORLD_ID,
				backup_id: backupId,
			})
			return undefined
		}
		if (method === 'PATCH') {
			await localBackups.edit(id, backupId, body as { name?: string; locked?: boolean })
			return undefined
		}
		if (method === 'GET') {
			const queue = await listBackupsQueue(id, false)
			const backup = queue.backups.find((b) => b.id === backupId)
			if (!backup) throw notFound('Backup not found')
			return backup
		}
	}
	if (backupId && rest[1] === 'restore') {
		await localBackups.restore(id, backupId)
		emitLocalSyncEvent(serverId, { type: 'protocol.reset' })
		return undefined
	}
	throw new LocalUnsupportedError(`${method} backups/${rest.join('/')}`)
}

async function listDirectory(
	id: string,
	path: string,
	page: number,
	pageSize: number,
): Promise<{ items: unknown[]; total: number; current: number }> {
	const directory = normalizePath(path)
	const entries = await localFiles.list(id, directory)
	const items = entries.map((entry) => ({
		name: entry.name,
		type: entry.is_file ? 'file' : 'directory',
		path: entry.path,
		modified: entry.modified,
		created: entry.created,
		size: entry.is_file ? entry.size : undefined,
	}))
	const size = Math.max(1, pageSize || items.length || 1)
	const total = Math.max(1, Math.ceil(items.length / size))
	const current = Math.min(Math.max(1, page || 1), total)
	return { items: items.slice((current - 1) * size, current * size), total, current }
}

async function routeNode(route: Route): Promise<unknown> {
	const { id, params, body, context, segments } = route
	const path = `/${segments.join('/')}`

	if (path === '/fs/list') {
		return listDirectory(
			id,
			String(params.path ?? '/'),
			Number(params.page ?? 1),
			Number(params.page_size ?? 100),
		)
	}
	if (path === '/fs/create') {
		const target = normalizePath(String(params.path ?? '/'))
		const metadata = context.metadata as { isUpload?: boolean; file?: unknown } | undefined
		if (metadata?.isUpload && metadata.file) {
			const file = metadata.file
			if (isLocalFile(file)) await localFiles.copyIn(id, target, file.path)
			else await localFiles.write(id, target, await (file as Blob).arrayBuffer())
			return undefined
		}
		if (params.type === 'directory') await localFiles.createFolder(id, target)
		else await localFiles.write(id, target, new ArrayBuffer(0))
		return undefined
	}
	if (path === '/fs/download') {
		return new Blob([await localFiles.read(id, normalizePath(String(params.path ?? '/')))])
	}
	if (path === '/fs/update') {
		const target = normalizePath(String(params.path ?? '/'))
		const bytes =
			body instanceof Blob
				? await body.arrayBuffer()
				: new TextEncoder().encode(await bodyText(body)).buffer
		await localFiles.write(id, target, bytes as ArrayBuffer)
		return undefined
	}
	if (path === '/fs/move') {
		const { source, destination } = body as { source: string; destination: string }
		await localFiles.rename(id, normalizePath(source), normalizePath(destination))
		return undefined
	}
	if (path === '/fs/delete') {
		await localFiles.remove(id, [normalizePath(String(params.path))])
		return undefined
	}
	if (path === '/fs/unarchive') {
		if (params.dry === true || params.dry === 'true')
			return { modpack_name: null, conflicting_files: [] }
		await localFiles.unzip(id, normalizePath(String(params.src)))
		return { modpack_name: null, conflicting_files: [] }
	}
	if (path.startsWith('/fs/ops/')) return undefined
	if (path === '/logs/clear') return undefined

	if (segments[0] === 'worlds') {
		const sub = `/${segments.slice(2).join('/')}`
		if (sub === '/files/stat') {
			const target = normalizePath((body as { path: string }).path)
			if (target === '/') {
				const now = new Date().toISOString()
				return {
					name: '',
					full_path: '/',
					size_bytes: 0,
					type: 'directory',
					mtime: now,
					ctime: now,
				}
			}
			const entry = await localFiles.stat(id, target).catch(() => {
				throw notFound(`${target} does not exist`)
			})
			return {
				name: entry.name,
				full_path: entry.path,
				size_bytes: entry.size,
				type: entry.is_file ? 'regular' : 'directory',
				mtime: new Date(entry.modified * 1000).toISOString(),
				ctime: new Date(entry.created * 1000).toISOString(),
			}
		}
		if (segments[2] === 'content' && segments[3] === 'embedded-icon')
			throw notFound('No embedded icon')
		if (segments[3] === 'upload-session') return routeUploadSession(route, segments.slice(2))
	}
	throw new LocalUnsupportedError(`${route.method} ${path}`)
}

function uploadSession(id: string, status: 'active' | 'finalized' | 'cancelled') {
	const now = Date.now()
	return {
		upload_id: id,
		status,
		created_at: now,
		updated_at: now,
		last_upload_at: null,
		expires_at: now + 3_600_000,
		entry_count: 0,
		uploaded_byte_count: 0,
	}
}

async function uploadTarget(route: Route, scope: string, filename: string) {
	if (scope === 'files') return normalizePath(filename)
	const name = filename.split('/').pop() ?? filename
	if (name.toLowerCase().endsWith('.zip')) return normalizePath(`/world/datapacks/${name}`)
	const info = await contentInfo(route)
	return normalizePath(`${contentDirectory(info.flavor) ?? ''}/${name}`)
}

async function uploadFiles(route: Route, scope: string, formData: FormData) {
	let javaPlugin = false
	for (const entry of formData.getAll('file')) {
		if (!(entry instanceof Blob)) continue
		const filename = entry instanceof File ? entry.name : 'upload'
		const target = await uploadTarget(route, scope, filename)
		await localFiles.write(route.id, target, await entry.arrayBuffer())
		if (target.startsWith('/plugins/') && target.toLowerCase().endsWith('.jar')) javaPlugin = true
	}
	return javaPlugin
}

const pendingJavaPlugins = new Set<string>()

async function prepareJavaPlugins(serverId: string, id: string) {
	try {
		if (await localServers.prepareJavaPlugins(id))
			emitLocalSyncEvent(serverId, { type: 'protocol.reset' })
	} catch (error) {
		console.error('Could not set up PatchBukkit', error)
	}
}

async function routeUploadSession(route: Route, rest: string[]): Promise<unknown> {
	const { method, serverId, id, context } = route
	const [scope, , uploadId, action] = rest
	if (!uploadId) {
		if (method === 'GET') return { session: null }
		return uploadSession(`local-${Date.now().toString(36)}`, 'active')
	}
	if (action === 'files') {
		const metadata = context.metadata as { formData?: FormData } | undefined
		if (metadata?.formData && (await uploadFiles(route, scope, metadata.formData)))
			pendingJavaPlugins.add(serverId)
		return uploadSession(uploadId, 'active')
	}
	if (action === 'finalize') {
		if (pendingJavaPlugins.delete(serverId)) void prepareJavaPlugins(serverId, id)
		emitLocalSyncEvent(serverId, { type: 'protocol.reset' })
		return uploadSession(uploadId, 'finalized')
	}
	if (method === 'DELETE') return uploadSession(uploadId, 'cancelled')
	return uploadSession(uploadId, 'active')
}

/** Zip stream for files.createZip (application/json-seq progress records). */
async function createZipStream(id: string, body: unknown): Promise<ReadableStream<Uint8Array>> {
	const request = body as
		| { target_type: 'Directory'; path: string }
		| { target_type: 'ManyPaths'; parent: string; include: string[]; target: string }
	if (request.target_type === 'Directory') {
		const normalized = normalizePath(request.path)
		const index = normalized.lastIndexOf('/')
		const parent = normalized.slice(0, index) || '/'
		const name = normalized.slice(index + 1)
		await localFiles.zip(id, parent, [name], `${normalized}.zip`)
	} else {
		const parent = normalizePath(request.parent)
		const target = normalizePath(
			request.target.startsWith('/') ? request.target : `${parent}/${request.target}`,
		)
		await localFiles.zip(id, parent, request.include, target)
	}
	const encoder = new TextEncoder()
	return new ReadableStream({
		start(controller) {
			controller.enqueue(encoder.encode(`\u001e${JSON.stringify({ progress: 1, done: true })}\n`))
			controller.close()
		},
	})
}

export async function handleLocalRequest(
	context: RequestContext,
	serverId: string,
	kind: 'archon' | 'node' | 'sync',
): Promise<unknown> {
	const { segments, query } = splitPath(context.path)
	const params = (context.options.params ?? {}) as Record<string, unknown>
	for (const [key, value] of Object.entries(params)) {
		if (!query.has(key) && value !== undefined && value !== null) query.set(key, String(value))
	}
	const route: Route = {
		method: (context.options.method ?? 'GET').toUpperCase(),
		segments,
		params,
		body: context.options.body,
		query,
		context,
		serverId,
		id: engineId(serverId),
	}
	try {
		if (kind === 'sync') return createLocalSyncStream(serverId)
		if (kind === 'node') {
			if (segments.join('/').endsWith('files/zip')) return createZipStream(route.id, route.body)
			return await routeNode(route)
		}
		return await routeArchon(route)
	} catch (error) {
		if (error instanceof ModrinthApiError) throw error
		const message =
			error instanceof Error
				? error.message
				: ((error as { message?: string })?.message ?? String(error))
		throw new ModrinthApiError(message, {
			statusCode: (error as { statusCode?: number })?.statusCode,
		})
	}
}

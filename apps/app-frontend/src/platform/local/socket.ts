/**
 * Modrinth Studios addition: a WebSocket look-alike that speaks Archon's
 * console protocol to the hosting UI, fed by the local server engine's
 * events. Also hosts the fake Archon `/sync` stream for local servers.
 */
import type { Archon } from '@modrinth/api-client'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'

import {
	LOCAL_SERVER_EVENT,
	type LocalServerEvent,
	localServers,
	type LocalServerState,
} from './bridge'
import { engineId, LOCAL_WORLD_ID } from './ids'

const syncControllers = new Map<string, Set<ReadableStreamDefaultController<Uint8Array>>>()
const encoder = new TextEncoder()
let syncEventCounter = 0

export function emitLocalSyncEvent(serverId: string, event: Archon.Sync.v1.SyncEvent) {
	const controllers = syncControllers.get(serverId)
	if (!controllers?.size) return
	const chunk = encoder.encode(`id: ${++syncEventCounter}\ndata: ${JSON.stringify(event)}\n\n`)
	for (const controller of controllers) {
		try {
			controller.enqueue(chunk)
		} catch {
			controllers.delete(controller)
		}
	}
}

export function createLocalSyncStream(serverId: string): ReadableStream<Uint8Array> {
	let registered: ReadableStreamDefaultController<Uint8Array> | null = null
	return new ReadableStream<Uint8Array>({
		start(controller) {
			registered = controller
			const set = syncControllers.get(serverId) ?? new Set()
			set.add(controller)
			syncControllers.set(serverId, set)
			controller.enqueue(encoder.encode(': local\n\n'))
		},
		cancel() {
			if (registered) syncControllers.get(serverId)?.delete(registered)
		},
	})
}

function powerState(state: LocalServerState): Archon.Websocket.v0.PowerState {
	switch (state) {
		case 'running':
			return 'running'
		case 'starting':
		case 'installing':
			return 'starting'
		case 'stopping':
			return 'stopping'
		case 'crashed':
			return 'crashed'
		default:
			return 'stopped'
	}
}

const STATS_INTERVAL_MS = 2000

export class LocalConsoleSocket {
	static readonly CONNECTING = 0
	static readonly OPEN = 1
	static readonly CLOSING = 2
	static readonly CLOSED = 3

	readyState = 0
	readonly url: string
	onopen: ((event: Event) => void) | null = null
	onmessage: ((event: MessageEvent) => void) | null = null
	onclose: ((event: CloseEvent) => void) | null = null
	onerror: ((event: Event) => void) | null = null

	private readonly id: string
	private unlisten: UnlistenFn | null = null
	private statsTimer: ReturnType<typeof setInterval> | null = null
	private state: LocalServerState = 'stopped'
	private authed = false

	constructor(private readonly serverId: string) {
		this.url = `local://${serverId}`
		this.id = engineId(serverId)
		void this.open()
	}

	private async open() {
		try {
			this.unlisten = await listen<LocalServerEvent>(LOCAL_SERVER_EVENT, (event) =>
				this.handle(event.payload),
			)
			if (this.readyState !== LocalConsoleSocket.CONNECTING) return
			this.readyState = LocalConsoleSocket.OPEN
			this.onopen?.(new Event('open'))
		} catch (error) {
			console.error('[local servers] Console connection failed', error)
			this.finishClose(1006)
		}
	}

	send(data: string) {
		if (this.readyState !== LocalConsoleSocket.OPEN) return
		let message: Archon.Websocket.v0.WSOutgoingMessage
		try {
			message = JSON.parse(data)
		} catch {
			return
		}
		if (message.event === 'auth') {
			if (this.authed) return
			this.authed = true
			void this.sendInitialState()
		} else if (message.event === 'command') {
			localServers.sendCommand(this.id, message.cmd).catch((error) =>
				this.emit({
					event: 'log',
					stream: 'stderr',
					message: `[Sylvite] ${error instanceof Error ? error.message : (error?.message ?? error)}`,
				}),
			)
		}
	}

	close(code = 1000) {
		if (this.readyState >= LocalConsoleSocket.CLOSING) return
		this.readyState = LocalConsoleSocket.CLOSING
		this.finishClose(code)
	}

	private async sendInitialState() {
		this.emit({ event: 'auth-ok' })
		try {
			const [info, lines] = await Promise.all([
				localServers.get(this.id),
				localServers.console(this.id),
			])
			this.state = info.state
			this.emit({
				event: 'install-progress',
				items: info.state === 'installing' ? [installItem(info.game_version, 0)] : [],
			})
			this.emit({ event: 'power-state', state: powerState(info.state) })
			for (const line of lines) this.emit({ event: 'log', stream: 'stdout', message: line })
		} catch (error) {
			console.error("[local servers] Couldn't load the console", error)
		}
		void this.pollStats()
		this.statsTimer = setInterval(() => void this.pollStats(), STATS_INTERVAL_MS)
	}

	private async pollStats() {
		try {
			const stats = await localServers.stats(this.id)
			this.emit({
				event: 'stats',
				cpu_percent: stats.cpu_percent ?? 0,
				ram_usage_bytes: stats.memory_bytes ?? 0,
				ram_total_bytes: stats.memory_limit_bytes || 1,
				storage_usage_bytes: stats.disk_bytes,
				storage_total_bytes: stats.disk_bytes || 1,
				net_tx_bytes: 0,
				net_rx_bytes: 0,
			})
			if (stats.uptime_secs !== undefined && this.state === 'running') {
				this.emit({ event: 'uptime', uptime: stats.uptime_secs })
			}
		} catch {
			// The server may have been deleted; keep the socket quiet.
		}
	}

	private handle(event: LocalServerEvent) {
		if (event.id !== this.id || !this.authed) return
		switch (event.event) {
			case 'console':
				this.emit({ event: 'log', stream: 'stdout', message: event.line })
				break
			case 'state': {
				const previous = this.state
				this.state = event.state
				if (previous === 'installing' && event.state !== 'installing') {
					this.emit(
						event.state === 'crashed'
							? { event: 'installation-result', result: 'err', reason: 'The install failed' }
							: { event: 'installation-result', result: 'ok' },
					)
					this.emit({ event: 'install-progress', items: [] })
					emitLocalSyncEvent(this.serverId, { type: 'protocol.reset' })
				}
				this.emit({
					event: 'power-state',
					state: powerState(event.state),
					exit_code: event.exit_code ?? undefined,
				})
				break
			}
			case 'install':
				this.emit({
					event: 'install-progress',
					items: [installItem('', event.fraction === null ? null : event.fraction * 100)],
				})
				break
		}
	}

	private emit(event: Archon.Websocket.v0.WSEvent) {
		this.onmessage?.(new MessageEvent('message', { data: JSON.stringify(event) }))
	}

	private finishClose(code: number) {
		if (this.readyState === LocalConsoleSocket.CLOSED) return
		this.readyState = LocalConsoleSocket.CLOSED
		if (this.statsTimer) clearInterval(this.statsTimer)
		this.statsTimer = null
		this.unlisten?.()
		this.unlisten = null
		this.onclose?.(new CloseEvent('close', { code, reason: '', wasClean: code === 1000 }))
	}
}

function installItem(
	gameVersion: string,
	progress: number | null,
): Archon.Websocket.v0.InstallProgressItem {
	return {
		world_id: LOCAL_WORLD_ID,
		key: { type: 'platform', platform: 'vanilla', platform_version: '', game_version: gameVersion },
		id: 'local-install',
		progress,
		error: null,
	}
}

/**
 * Modrinth Studios addition: servers hosted on this PC get ids of the form
 * `local-<32 hex>` so the hosting UI treats them like any other server.
 * Requests that target them are answered by LocalServerFeature (feature.ts)
 * from Sylvite's own engine, never sent to Modrinth.
 */

export const LOCAL_WORLD_ID = 'default'
const HOST_SUFFIX = '.local.studio.invalid'
const ID_PATTERN = /local-[0-9a-f]{32}/i

export function isLocalServerId(id: string | null | undefined): boolean {
	return !!id && /^local-[0-9a-f]{32}$/i.test(id)
}

export function makeLocalServerId(engineId: string): string {
	return `local-${engineId}`
}

/** The id the Rust engine knows the server by. */
export function engineId(serverId: string): string {
	return serverId.replace(/^local-/, '')
}

/** Fake "node host" handed to the UI where it expects a Kyros node. */
export function localNodeHost(serverId: string): string {
	return `${serverId}${HOST_SUFFIX}`
}

export function findLocalServerId(url: string): string | null {
	if (!url.includes('local-')) return null
	const match = url.match(ID_PATTERN)
	return match ? match[0] : null
}

export function isLocalNodeUrl(url: string): boolean {
	return url.includes(HOST_SUFFIX)
}

/** A JWT-shaped token that never expires, so NodeAuthFeature won't try to refresh it. */
export const LOCAL_FAKE_JWT = [
	btoa(JSON.stringify({ alg: 'none', typ: 'JWT' })),
	btoa(JSON.stringify({ exp: 4102444800, studio: 'local' })),
	'local',
]
	.map((part) => part.replace(/=+$/, '').replace(/\+/g, '-').replace(/\//g, '_'))
	.join('.')

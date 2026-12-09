/**
 * Modrinth Studios addition: small file helpers for servers on this PC, in
 * the shape the content code (copied from the Pterodactyl connector) uses.
 */
import { localFiles } from './bridge'

export type LocalRef = {
	/** The hosting UI's id, `local-…`. */
	serverId: string
	/** The engine's id. */
	id: string
}

export type LocalFileAttributes = {
	name: string
	size: number
	is_file: boolean
	created_at: string
	modified_at: string
}

export function normalizePath(path: string | null | undefined): string {
	const parts = (path ?? '/').replace(/\\/g, '/').split('/').filter(Boolean)
	return `/${parts.join('/')}`
}

const iso = (seconds: number) => new Date(seconds * 1000).toISOString()

export async function listDirSafe(
	ref: LocalRef,
	directory: string,
): Promise<LocalFileAttributes[]> {
	try {
		const entries = await localFiles.list(ref.id, normalizePath(directory))
		return entries.map((entry) => ({
			name: entry.name,
			size: entry.size,
			is_file: entry.is_file,
			created_at: iso(entry.created),
			modified_at: iso(entry.modified),
		}))
	} catch {
		return []
	}
}

export async function readText(ref: LocalRef, path: string): Promise<string | null> {
	try {
		return new TextDecoder().decode(await localFiles.read(ref.id, normalizePath(path)))
	} catch {
		return null
	}
}

export async function readBytes(ref: LocalRef, path: string): Promise<ArrayBuffer> {
	return localFiles.read(ref.id, normalizePath(path))
}

export async function writeText(ref: LocalRef, path: string, content: string) {
	const bytes = new TextEncoder().encode(content)
	await localFiles.write(ref.id, normalizePath(path), bytes.buffer as ArrayBuffer)
}

export async function moveFile(ref: LocalRef, source: string, destination: string) {
	await localFiles.rename(ref.id, normalizePath(source), normalizePath(destination))
}

export async function deleteFiles(ref: LocalRef, paths: string[]) {
	await localFiles.remove(ref.id, paths.map(normalizePath))
}

/** Downloads a file from the internet into the server. */
export async function pullRemoteFile(
	ref: LocalRef,
	url: string,
	directory: string,
	filename: string,
): Promise<void> {
	const response = await fetch(url)
	if (!response.ok) throw new Error(`Could not download ${filename} (HTTP ${response.status})`)
	await localFiles.write(
		ref.id,
		`${normalizePath(directory)}/${filename}`,
		await response.arrayBuffer(),
	)
}

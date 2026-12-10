// Instance sizes for Settings → Storage and the optional size next to playtime.
import { invoke } from '@tauri-apps/api/core'

export interface StorageBreakdown {
	worlds_bytes: number
	resourcepacks_bytes: number
	shaderpacks_bytes: number
	mods_bytes: number
	replays_bytes: number
	other_bytes: number
}

export interface InstanceStorageUsage {
	instance_id: string
	name: string
	size_bytes: number
	breakdown: StorageBreakdown
}

export interface SystemStorageOverview {
	total_disk_bytes: number
	free_disk_bytes: number
	instances_other_bytes: number
	worlds_bytes: number
	resourcepacks_bytes: number
	shaderpacks_bytes: number
	mods_bytes: number
	replays_bytes: number
	non_modrinth_bytes: number
}

/** Every instance's size, largest first. Walks every instance folder, so cache the result. */
export async function fetchInstanceStorageUsage(): Promise<InstanceStorageUsage[]> {
	const usage = await invoke<InstanceStorageUsage[]>('plugin:studio|studio_instance_storage_usage')
	for (const entry of usage) singleUsageCache.set(entry.instance_id, entry.size_bytes)
	return [...usage].sort((a, b) => b.size_bytes - a.size_bytes)
}

// Sizes seen this session, shared by every component, so a revisited instance shows its size at once.
const singleUsageCache = new Map<string, number>()

/** A previously seen size, to show while a fresh one loads. */
export function getCachedInstanceStorageUsage(instanceId: string): number | undefined {
	return singleUsageCache.get(instanceId)
}

/** Measures one instance and updates the cache. `null` if the instance is gone. */
export async function fetchInstanceStorageUsageSingle(instanceId: string): Promise<number | null> {
	const entry = await invoke<InstanceStorageUsage | null>(
		'plugin:studio|studio_instance_storage_usage_single',
		{ instanceId },
	)
	if (entry) {
		singleUsageCache.set(instanceId, entry.size_bytes)
		return entry.size_bytes
	}
	return null
}

/** Segments of the storage overview bar (see `system_storage_overview()` in storage.rs). */
export async function fetchSystemStorageOverview(): Promise<SystemStorageOverview> {
	return await invoke<SystemStorageOverview>('plugin:studio|studio_system_storage_overview')
}

export interface DatabaseBackups {
	count: number
	total_bytes: number
	removable_count: number
	removable_bytes: number
	folder: string
}

/** Copies of the app database made before updates (see `database_backups()` in storage.rs). */
export async function fetchDatabaseBackups(): Promise<DatabaseBackups> {
	return await invoke<DatabaseBackups>('plugin:studio|studio_database_backups')
}

/** Deletes every database backup except the newest. Returns the bytes freed. */
export async function cleanDatabaseBackups(): Promise<number> {
	return await invoke<number>('plugin:studio|studio_clean_database_backups')
}

const SIZE_UNITS = ['B', 'KB', 'MB', 'GB', 'TB'] as const

/** Formats bytes in binary units, e.g. "1.4 GB". */
export function formatStorageSize(bytes: number): string {
	if (!Number.isFinite(bytes) || bytes <= 0) return '0 B'

	let value = bytes
	let unitIndex = 0
	while (value >= 1024 && unitIndex < SIZE_UNITS.length - 1) {
		value /= 1024
		unitIndex++
	}

	const decimals = unitIndex === 0 ? 0 : value < 10 ? 1 : 0
	return `${value.toFixed(decimals)} ${SIZE_UNITS[unitIndex]}`
}

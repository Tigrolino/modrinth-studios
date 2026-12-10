import { invoke } from '@tauri-apps/api/core'

import type { InstanceLoader } from '@/helpers/types'

export interface ArchivedInstanceSummary {
	/** The entry's key in the archive; the instance id unless it was archived more than once. */
	id: string
	instance_id: string
	/** Whether an instance with the same id is in the library right now. */
	in_library: boolean
	archived_at: string
	size: number
	metadata: {
		name?: string
		icon_path?: string | null
		game_version?: string
		loader?: InstanceLoader
	} | null
}

export interface ArchiveStats {
	instances: number
	original_bytes: number
	archive_bytes: number
	folder: string
}

/** Packs an instance into the archive. Returns how big it was. */
export function archiveInstance(instanceId: string): Promise<number> {
	return invoke('plugin:instance|instance_archive', { instanceId })
}

export interface RestoreReport {
	/** Shortcuts to other folders that couldn't be recreated. */
	links_not_restored: string[]
}

/** Restores an archived instance. With `swap`, a copy of it that's in the library is archived first. */
export function restoreArchivedInstance(instanceId: string, swap = false): Promise<RestoreReport> {
	return invoke('plugin:instance|instance_restore_archived', { instanceId, swap })
}

export function deleteArchivedInstance(instanceId: string): Promise<void> {
	return invoke('plugin:instance|instance_delete_archived', { instanceId })
}

export function listArchivedInstances(): Promise<ArchivedInstanceSummary[]> {
	return invoke('plugin:instance|instance_list_archived')
}

export function getArchiveStats(): Promise<ArchiveStats> {
	return invoke('plugin:instance|instance_archive_stats')
}

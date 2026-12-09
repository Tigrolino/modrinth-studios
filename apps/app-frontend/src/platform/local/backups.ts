/**
 * Modrinth Studios addition: backups of servers on this PC, in the shapes the
 * hosting UI's Backups page expects.
 */
import type { Archon } from '@modrinth/api-client'

import { type LocalBackup, localBackups } from './bridge'

export const LOCAL_BACKUP_LIMIT = 20

function status(backup: LocalBackup, creating: boolean): Archon.BackupsQueue.v1.BackupStatus {
	if (creating) return 'in_progress'
	return backup.error ? 'error' : 'done'
}

export async function listBackupsQueue(
	id: string,
	withOptions: boolean,
): Promise<
	| Archon.BackupsQueue.v1.BackupsQueueResponse
	| Archon.BackupsQueue.v1.BackupsQueueWithOptionsResponse
> {
	const list = await localBackups.list(id)
	const creating = new Set(
		list.active.filter((op) => op.kind === 'create').map((op) => op.backup_id),
	)

	const active: Archon.BackupsQueue.v1.ActiveOperation[] = list.active.map((op) => ({
		backup_id: op.backup_id,
		operation_type: op.kind,
		operation_id: null,
		has_parent: false,
		scheduled_for: op.started,
		started_at: op.started,
		synthetic_legacy: true,
		user_info: null,
	}))

	const backups: Archon.BackupsQueue.v1.BackupQueueBackup[] = [...list.backups]
		.sort((a, b) => b.created.localeCompare(a.created))
		.map((b) => {
			const ongoing = creating.has(b.id)
			return {
				id: b.id,
				name: b.name,
				created_at: b.created,
				status: status(b, ongoing),
				locked: b.locked,
				automated: b.automated,
				history: [
					{
						operation_type: 'create',
						operation_id: null,
						state: ongoing ? 'ongoing' : b.error ? 'failed' : 'completed',
						scheduled_for: b.created,
						started_at: b.created,
						completed_at: ongoing ? null : b.created,
						has_parent: false,
						error: b.error,
						should_prompt: false,
						synthetic_legacy: true,
						user_info: null,
					},
				],
			}
		})

	const base: Archon.BackupsQueue.v1.BackupsQueueResponse = { active_operations: active, backups }
	if (!withOptions) return base

	const autoCount = list.backups.filter((b) => b.automated).length
	const limit = list.limit ?? LOCAL_BACKUP_LIMIT
	const splitAutomatic = Math.min(limit, list.auto.keep)
	return {
		...base,
		options: {
			split_automatic: splitAutomatic,
			split_manual: Math.max(0, limit - splitAutomatic),
			limit,
			interval: list.auto.interval_hours,
		},
		next_auto_backup_at: list.next_auto,
		manual_count: list.backups.length - autoCount,
		auto_count: autoCount,
	}
}

export async function patchBackupOptions(
	id: string,
	patch: Archon.BackupsQueue.v1.PatchWorldBackupOptions,
): Promise<Archon.BackupsQueue.v1.PatchWorldBackupOptionsResponse> {
	const limit =
		patch.split_automatic !== undefined && patch.split_manual !== undefined
			? patch.split_automatic + patch.split_manual
			: undefined
	await localBackups.setAuto(id, patch.split_automatic, patch.interval, limit)
	return { applied: true }
}

/** Archiving and restoring instances, shown as tasks in the download manager. */
import { reactive, ref } from 'vue'

import type { AppEvents } from '@/providers/app-events'

export interface ArchiveTask {
	id: string
	instanceId: string
	action: 'archive' | 'restore'
	title: string
	iconPath: string | null
	status: 'running' | 'succeeded' | 'failed'
	progress: number
	size: number | null
	createdAt: string
	finishedAt?: string
	error?: string
}

export const archiveTasks = ref(new Map<string, ArchiveTask>())

/** Runs an archive or restore, tracked as a task in the download manager. */
export async function trackArchiveTask<T>(
	events: AppEvents,
	action: ArchiveTask['action'],
	instance: { id: string; name: string; icon_path?: string | null },
	run: () => Promise<T>,
): Promise<T> {
	const task = reactive<ArchiveTask>({
		id: `instance-archive-${crypto.randomUUID()}`,
		instanceId: instance.id,
		action,
		title: instance.name,
		iconPath: instance.icon_path ?? null,
		status: 'running',
		progress: 0,
		size: null,
		createdAt: new Date().toISOString(),
	})
	archiveTasks.value.set(task.id, task)

	const barType = action === 'archive' ? 'instance_archive' : 'instance_restore'
	const unlisten = events.on('loading', (payload) => {
		const event = payload.event as { type?: string; instance_id?: string }
		if (event.type !== barType || event.instance_id !== instance.id) return
		if (payload.fraction != null) task.progress = Math.min(0.99, payload.fraction)
	})

	try {
		const result = await run()
		task.status = 'succeeded'
		task.progress = 1
		if (typeof result === 'number') task.size = result
		return result
	} catch (e) {
		task.status = 'failed'
		task.error = (e as { message?: string })?.message ?? String(e)
		throw e
	} finally {
		task.finishedAt = new Date().toISOString()
		unlisten()
	}
}

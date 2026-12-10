import { injectNotificationManager, useVIntl } from '@modrinth/ui'
import { useQuery, useQueryClient } from '@tanstack/vue-query'
import { computed, ref } from 'vue'

import { trackArchiveTask } from '@/components/ui/download-manager/archive-tasks'
import { toError } from '@/helpers/errors'
import {
	archiveInstance,
	deleteArchivedInstance,
	restoreArchivedInstance,
} from '@/platform/app-lib/archived-instances/commands'
import { injectAppEvents } from '@/providers/app-events'

import { archiveMessages } from '../messages'
import { archivedInstanceKeys, archivedInstancesQueryOptions } from './queries'

type ArchiveTarget = { id: string; name: string; icon_path?: string | null }
type RestoreTarget = ArchiveTarget & { in_library?: boolean }

/** Asks whether to swap an archived instance with the copy of it in the library. */
type SwapConfirm = (instance: RestoreTarget) => Promise<boolean>
let confirmSwap: SwapConfirm | null = null

/** Registers the dialog that asks before swapping (see instance-action-modals.vue). */
export function setRestoreSwapConfirm(confirm: SwapConfirm | null) {
	confirmSwap = confirm
}

const busyIds = ref(new Set<string>())

/** Whether an instance is being archived or restored from this window right
 * now. Usable outside components. */
export function isInstanceArchiveBusy(instanceId: string) {
	return busyIds.value.has(instanceId)
}

function setBusy(ids: string[], busy: boolean) {
	const next = new Set(busyIds.value)
	for (const id of ids) {
		if (busy) next.add(id)
		else next.delete(id)
	}
	busyIds.value = next
}

/** Archiving and restoring instances, shared by the library, the instance menu and settings. */
export function useArchivedInstances() {
	const queryClient = useQueryClient()
	const { addNotification, handleError } = injectNotificationManager()
	const { formatMessage } = useVIntl()
	const events = injectAppEvents()
	const query = useQuery(archivedInstancesQueryOptions())

	const archivedInstances = computed(() => query.data.value ?? [])

	const refresh = () => queryClient.invalidateQueries({ queryKey: archivedInstanceKeys.all })

	const isBusy = (instanceId: string) => busyIds.value.has(instanceId)

	/** Archives the instances one at a time, since they all share one archive
	 * file. Returns the ids that were archived. */
	const archive = async (instances: ArchiveTarget[]) => {
		const pending = instances.filter((instance) => !isBusy(instance.id))
		if (pending.length === 0) return []
		setBusy(
			pending.map((instance) => instance.id),
			true,
		)
		const done: string[] = []
		try {
			for (const instance of pending) {
				try {
					await trackArchiveTask(events, 'archive', instance, () => archiveInstance(instance.id))
					done.push(instance.id)
				} catch (error) {
					handleError(toError(error))
				} finally {
					setBusy([instance.id], false)
				}
			}
		} finally {
			setBusy(
				pending.map((instance) => instance.id),
				false,
			)
			await refresh()
		}
		return done
	}

	const restore = async (instance: RestoreTarget) => {
		if (isBusy(instance.id)) return false
		const swap = !!instance.in_library
		if (swap && !(await confirmSwap?.(instance))) return false
		setBusy([instance.id], true)
		try {
			const report = await trackArchiveTask(events, 'restore', instance, () =>
				restoreArchivedInstance(instance.id, swap),
			)
			const links = report?.links_not_restored ?? []
			if (links.length > 0) {
				addNotification({
					type: 'warning',
					title: formatMessage(archiveMessages.linksNotRestoredTitle, { name: instance.name }),
					text: formatMessage(archiveMessages.linksNotRestoredText, {
						count: links.length,
						links: links.join(', '),
					}),
				})
			}
			return true
		} catch (error) {
			handleError(toError(error))
			return false
		} finally {
			setBusy([instance.id], false)
			await refresh()
		}
	}

	const removeArchived = async (instanceIds: string[]) => {
		setBusy(instanceIds, true)
		try {
			for (const id of instanceIds) {
				await deleteArchivedInstance(id).catch((error) => handleError(toError(error)))
			}
		} finally {
			setBusy(instanceIds, false)
			await refresh()
		}
	}

	return {
		archivedInstances,
		archivedLoaded: computed(() => query.isSuccess.value),
		isBusy,
		archive,
		restore,
		removeArchived,
		refresh,
	}
}

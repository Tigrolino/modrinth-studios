import { HistoryIcon, TrashIcon } from '@modrinth/assets'
import { type ButtonMenuOption, useVIntl } from '@modrinth/ui'

import { injectInstanceActions } from '@/features/instances/instance-actions/context'
import { archiveMessages } from '@/features/library/messages'

import type { ArchivedLibraryInstance } from './types'
import { useArchivedInstances } from './use-archived-instances'

export function useArchivedInstanceMenu() {
	const { formatMessage } = useVIntl()
	const { restore, isBusy } = useArchivedInstances()
	const { confirmDeleteArchived } = injectInstanceActions()

	const getArchivedInstanceOptions = (instance: ArchivedLibraryInstance): ButtonMenuOption[] => [
		{
			id: 'restore',
			label: formatMessage(archiveMessages.restore),
			icon: HistoryIcon,
			tone: 'brand',
			disabled: isBusy(instance.id),
			action: () => void restore(instance),
		},
		{ type: 'divider' },
		{
			id: 'delete_archived',
			label: formatMessage(archiveMessages.deleteForGood),
			icon: TrashIcon,
			tone: 'red',
			hoverFilledOnly: true,
			disabled: isBusy(instance.id),
			action: () => confirmDeleteArchived([instance]),
		},
	]

	return { getArchivedInstanceOptions }
}

import { createContext } from '@modrinth/ui'
import { useTemplateRef } from 'vue'

import type { ArchivedLibraryInstance } from '@/features/library/archived-instances/types'
import type { GameInstance } from '@/helpers/types'

import type InstanceActionModals from './instance-action-modals.vue'

export interface InstanceActionsContext {
	confirmDelete: (instance: GameInstance) => void
	editIcon: (instance: GameInstance) => void
	confirmDeleteArchived: (instances: ArchivedLibraryInstance[]) => void
}

export const [injectInstanceActions, provideInstanceActions] =
	createContext<InstanceActionsContext>('InstanceActionModals', 'instanceActions')

export function setupInstanceActionsProvider() {
	const modals = useTemplateRef<InstanceType<typeof InstanceActionModals>>('instanceActionModals')

	provideInstanceActions({
		confirmDelete: (instance) => modals.value?.confirmDelete(instance),
		editIcon: (instance) => void modals.value?.editIcon(instance),
		confirmDeleteArchived: (instances) => modals.value?.confirmDeleteArchived(instances),
	})
}

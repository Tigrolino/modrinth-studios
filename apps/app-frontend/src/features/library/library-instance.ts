import type { GameInstance } from '@/helpers/types'

import type { ArchivedLibraryInstance } from './archived-instances/types'
import type { UninstalledSharedInstance } from './shared-instances/types'

export type LibraryInstance = GameInstance | UninstalledSharedInstance | ArchivedLibraryInstance

export const isArchivedInstance = (
	instance: LibraryInstance,
): instance is ArchivedLibraryInstance =>
	'type' in instance && instance.type === 'archived_instance'

/** Whether the card stands for an instance that isn't installed right now. */
export const isPlaceholderInstance = (
	instance: LibraryInstance,
): instance is UninstalledSharedInstance | ArchivedLibraryInstance =>
	isUninstalledSharedInstance(instance) || isArchivedInstance(instance)

export type SharedInstanceOwner = {
	type: 'user' | 'server'
	name: string
	avatarUrl: string | null
}

export const isUninstalledSharedInstance = (
	instance: LibraryInstance,
): instance is UninstalledSharedInstance =>
	'type' in instance && instance.type === 'uninstalled_shared_instance'

export const OWNED_SHARED_INSTANCES_FILTER = 'owned-shared'

export const isSharedLibraryInstance = (instance: LibraryInstance) =>
	isUninstalledSharedInstance(instance) ||
	(!isArchivedInstance(instance) && !!instance.shared_instance)

export const isOwnedByOthers = (instance: LibraryInstance) =>
	isUninstalledSharedInstance(instance)
		? instance.role !== 'owner'
		: !isArchivedInstance(instance) && instance.shared_instance?.role === 'member'

export const getSharedInstanceManagerId = (instance: LibraryInstance) => {
	if (isUninstalledSharedInstance(instance)) return instance.manager_id
	if (isArchivedInstance(instance)) return null
	if (instance.shared_instance?.server_manager_name) return null
	return instance.shared_instance?.manager_id ?? null
}

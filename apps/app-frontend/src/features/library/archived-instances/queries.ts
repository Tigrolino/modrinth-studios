import type { ArchivedInstanceSummary } from '@/platform/app-lib/archived-instances/commands'
import { listArchivedInstances } from '@/platform/app-lib/archived-instances/commands'

import type { ArchivedLibraryInstance } from './types'

export const archivedInstanceKeys = {
	all: ['archived-instances'] as const,
	list: () => [...archivedInstanceKeys.all, 'list'] as const,
	stats: () => [...archivedInstanceKeys.all, 'stats'] as const,
}

export function toArchivedLibraryInstance(
	summary: ArchivedInstanceSummary,
): ArchivedLibraryInstance {
	const metadata = summary.metadata ?? {}
	return {
		type: 'archived_instance',
		id: summary.id,
		instance_id: summary.instance_id ?? summary.id,
		in_library: summary.in_library ?? false,
		name: metadata.name ?? summary.id,
		icon_path: metadata.icon_path ?? undefined,
		icon_config: null,
		game_version: metadata.game_version ?? '',
		loader: metadata.loader ?? 'vanilla',
		archived_at: summary.archived_at,
		size: summary.size,
	}
}

export const archivedInstancesQueryOptions = () => ({
	networkMode: 'always' as const,
	queryKey: archivedInstanceKeys.list(),
	queryFn: async () => (await listArchivedInstances()).map(toArchivedLibraryInstance),
	staleTime: Infinity,
})

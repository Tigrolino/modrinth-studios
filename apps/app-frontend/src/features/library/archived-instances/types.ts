import type { IconConfig } from '@modrinth/api-client'

import type { InstanceLoader } from '@/helpers/types'

/** An instance packed into Sylvite's archive, shown in the library. */
export type ArchivedLibraryInstance = {
	type: 'archived_instance'
	id: string
	instance_id: string
	in_library: boolean
	name: string
	icon_path?: string
	icon_config?: IconConfig | null
	game_version: string
	loader: InstanceLoader
	archived_at: string
	size: number
}

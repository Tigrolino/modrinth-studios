/** Hands a modpack picked on Browse (`?localSetup=1`) back to the "New server on this PC" setup. */
import { ref } from 'vue'

export const LOCAL_SETUP_QUERY = 'localSetup'
export const LOCAL_SETUP_BROWSE = `/browse/modpack?${LOCAL_SETUP_QUERY}=1`
export const LOCAL_SETUP_RESUME = `/hosting/manage/?${LOCAL_SETUP_QUERY}=resume`

export type PickedModpack = {
	project_id: string
	title: string
	description: string
	icon_url: string | null
	downloads: number
}

export const pickedModpack = ref<PickedModpack | null>(null)

export function isLocalSetupBrowse(query: Record<string, unknown>) {
	return query[LOCAL_SETUP_QUERY] === '1'
}

/**
 * Modrinth Studios addition: lets the Browse page hand a modpack back to the
 * "New server on this PC" setup. The setup sends people to
 * `/browse/modpack?localSetup=1`; "Use for server" stores the pick here and
 * returns to the Hosting page, where the setup opens again with it.
 */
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

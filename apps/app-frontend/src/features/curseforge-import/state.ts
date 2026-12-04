/**
 * Modrinth Studios: installing CurseForge modpack exports (.zip). The pack's
 * mods are found on Modrinth (see packages/app-lib/src/api/studio_clients/
 * curseforge_pack.rs); this shows what was found before installing.
 */
import { ref } from 'vue'

import { install_create_modpack_instance } from '@/helpers/install'
import { convertCurseForgePack, type CurseForgeConversion } from '@/platform/app-lib/studio-clients'

export const curseForgeImport = ref<{
	busy: boolean
	fileName: string
	result: CurseForgeConversion | null
	error: string | null
}>({ busy: false, fileName: '', result: null, error: null })

type ErrorHandler = (error: unknown) => void

/** Looks the pack's mods up on Modrinth and opens the summary dialog. */
export async function importCurseForgePack(path: string, handleError: ErrorHandler) {
	if (curseForgeImport.value.busy) return
	const fileName = path.split(/[\\/]/).pop() ?? path
	curseForgeImport.value = { busy: true, fileName, result: null, error: null }
	try {
		const result = await convertCurseForgePack(path)
		curseForgeImport.value = { busy: false, fileName, result, error: null }
	} catch (error) {
		curseForgeImport.value = { busy: false, fileName, result: null, error: null }
		handleError(error)
	}
}

/** Installs the converted pack as a new instance. */
export async function installConvertedPack(handleError: ErrorHandler) {
	const result = curseForgeImport.value.result
	if (!result) return
	curseForgeImport.value = { busy: false, fileName: '', result: null, error: null }
	await install_create_modpack_instance({ type: 'fromFile', path: result.mrpackPath }).catch(
		handleError,
	)
}

export function cancelCurseForgeImport() {
	curseForgeImport.value = { busy: false, fileName: '', result: null, error: null }
}

export function isZip(path: string) {
	return path.toLowerCase().endsWith('.zip')
}

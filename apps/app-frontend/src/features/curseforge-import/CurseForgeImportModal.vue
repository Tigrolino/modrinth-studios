<template>
	<NewModal
		ref="modal"
		:header="result ? `Install ${result.name}` : 'CurseForge modpack'"
		max-width="560px"
		@hide="onHide"
	>
		<div v-if="busy" class="flex items-center gap-3 text-secondary">
			<SpinnerIcon class="size-5 shrink-0 animate-spin" />
			<span
				>Finding the mods of <strong class="text-contrast">{{ fileName }}</strong> on
				Modrinth…</span
			>
		</div>

		<div v-else-if="result" class="flex flex-col gap-4">
			<p class="m-0 text-secondary">
				This is a CurseForge modpack for Minecraft {{ result.gameVersion }}
				<template v-if="result.loader !== 'vanilla'">({{ loaderName }})</template>. Sylvite installs
				its mods from Modrinth instead, so a few versions may differ from the original pack. Its
				settings, worlds and other files are copied as they are.
			</p>

			<div class="flex items-center gap-3 rounded-2xl bg-bg p-3">
				<CheckIcon class="size-5 shrink-0 text-brand" />
				<span>
					<strong class="text-contrast">{{ result.matched.length }}</strong> of {{ total }} mods
					found on Modrinth
				</span>
			</div>

			<div v-if="result.missing.length" class="flex flex-col gap-2">
				<div class="flex items-start gap-3 rounded-2xl bg-highlight-orange p-3 text-orange">
					<TriangleAlertIcon class="mt-0.5 size-5 shrink-0" />
					<span>
						{{ result.missing.length }}
						{{ result.missing.length === 1 ? "mod isn't" : "mods aren't" }} on Modrinth. The pack
						may not work without {{ result.missing.length === 1 ? 'it' : 'them' }}: download
						{{ result.missing.length === 1 ? 'it' : 'them' }} from CurseForge and drop the files
						into the new instance's Content tab.
					</span>
				</div>
				<ul class="m-0 flex max-h-56 list-none flex-col gap-1 overflow-y-auto p-0">
					<li
						v-for="mod in result.missing"
						:key="mod.url"
						class="flex items-center justify-between gap-3 rounded-xl px-3 py-2 hover:bg-bg"
					>
						<span class="truncate">{{ mod.name }}</span>
						<button
							class="flex shrink-0 items-center gap-1 border-none bg-transparent p-0 text-sm font-semibold text-brand"
							@click="openUrl(mod.url)"
						>
							CurseForge <ExternalIcon class="size-4" />
						</button>
					</li>
				</ul>
			</div>
		</div>

		<template #actions>
			<div class="flex justify-end gap-2">
				<Button type="outlined" @click="cancel">
					<XIcon />
					Cancel
				</Button>
				<Button type="colored" color="brand" :disabled="!result" @click="install">
					<DownloadIcon />
					Install
				</Button>
			</div>
		</template>
	</NewModal>
</template>

<script setup lang="ts">
import {
	CheckIcon,
	DownloadIcon,
	ExternalIcon,
	SpinnerIcon,
	TriangleAlertIcon,
	XIcon,
} from '@modrinth/assets'
import { Button, injectNotificationManager, NewModal } from '@modrinth/ui'
import { openUrl } from '@tauri-apps/plugin-opener'
import { computed, ref, watch } from 'vue'

import { cancelCurseForgeImport, curseForgeImport, installConvertedPack } from './state'

const { handleError } = injectNotificationManager()
const modal = ref<InstanceType<typeof NewModal>>()

const busy = computed(() => curseForgeImport.value.busy)
const fileName = computed(() => curseForgeImport.value.fileName)
const result = computed(() => curseForgeImport.value.result)
const total = computed(() =>
	result.value ? result.value.matched.length + result.value.missing.length : 0,
)
const LOADER_NAMES: Record<string, string> = {
	fabric: 'Fabric',
	forge: 'Forge',
	neoforge: 'NeoForge',
	quilt: 'Quilt',
}
const loaderName = computed(() => {
	const loader = result.value?.loader ?? ''
	return LOADER_NAMES[loader] ?? loader
})

// Open while looking mods up and when the result is in; close on cancel/failure.
watch(
	() => [busy.value, result.value] as const,
	([isBusy, res]) => {
		if (isBusy || res) modal.value?.show()
		else modal.value?.hide()
	},
)

let installing = false

function cancel() {
	modal.value?.hide()
}

function onHide() {
	if (!installing) cancelCurseForgeImport()
	installing = false
}

async function install() {
	installing = true
	modal.value?.hide()
	await installConvertedPack(handleError)
}
</script>

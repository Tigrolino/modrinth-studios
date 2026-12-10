<script setup lang="ts">
/** Where a server on this PC keeps its files or backups, and moving them. */
import { computed, onMounted, ref } from 'vue'

import { openPath } from '@/helpers/utils.js'
import { pickDirectory } from '@/platform/dialogs'

import { type LocalDefaultLocations, localServers } from '../bridge'
import DefaultFolderHint from '../DefaultFolderHint.vue'
import FolderLocationField from '../FolderLocationField.vue'
import { useLocalSettings } from './state'

const props = defineProps<{ kind: 'server' | 'backups' }>()

const { id, info, run, needsStop } = useLocalSettings()
const moving = ref(false)
const defaults = ref<LocalDefaultLocations | null>(null)

onMounted(() => {
	localServers
		.defaultLocations()
		.then((value) => (defaults.value = value))
		.catch(() => undefined)
})

const path = computed(() =>
	props.kind === 'server' ? (info.value?.folder ?? '') : (info.value?.backups_folder ?? ''),
)

const inDefault = computed(() => {
	const parent = props.kind === 'server' ? defaults.value?.servers : defaults.value?.backups
	if (!parent || !path.value) return false
	const normalize = (value: string) => value.replaceAll('\\', '/').replace(/\/+$/, '').toLowerCase()
	return normalize(path.value).startsWith(`${normalize(parent)}/`)
})

async function move() {
	if (!info.value || moving.value) return
	if (props.kind === 'server' && needsStop('move its files')) return
	const parent = await pickDirectory(
		props.kind === 'server' ? 'Move the server to' : 'Move the backups to',
	)
	if (!parent) return
	moving.value = true
	const updated = await run(() =>
		props.kind === 'server'
			? localServers.moveServerFolder(id, parent)
			: localServers.moveBackupsFolder(id, parent),
	)
	moving.value = false
	if (updated) info.value = updated
}
</script>

<template>
	<div v-if="info" class="flex flex-col gap-2.5">
		<div class="flex flex-col gap-1">
			<h3 class="m-0 flex items-center gap-1.5 text-lg font-semibold text-contrast">
				{{ kind === 'server' ? 'Server location' : 'Backup location' }}
				<DefaultFolderHint v-if="inDefault" :kind="kind" />
			</h3>
			<p class="m-0">
				{{
					kind === 'server'
						? 'Move picks a new folder and puts the server in it. Going to another disk copies everything, so a big server can take a while.'
						: 'Keep backups on another disk so they stay safe if this one fails.'
				}}
			</p>
		</div>
		<FolderLocationField
			mode="move"
			:label="kind === 'server' ? 'Server location' : 'Backup location'"
			:path="path"
			:busy="moving"
			@open="openPath(path)"
			@move="move"
		/>
	</div>
</template>

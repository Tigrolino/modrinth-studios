<script setup lang="ts">
/** Modrinth Studios addition: resetting or replacing the world of a server on this PC. */
import { RefreshCwIcon, TrashIcon, XIcon } from '@modrinth/assets'
import { Button, Combobox, type ComboboxOption, Input } from '@modrinth/ui'
import { computed, onMounted, ref } from 'vue'

import { get_full_path } from '@/helpers/instance'
import { get_recent_worlds, type WorldWithInstance } from '@/helpers/worlds'

import { localServers } from '../bridge'
import SettingGroup from './SettingGroup.vue'
import SettingRow from './SettingRow.vue'
import { useLocalSettings } from './state'

const { id, info, saving, run, needsStop } = useLocalSettings()

const newSeed = ref('')
const worlds = ref<WorldWithInstance[]>([])
const worldKey = ref<string | null>(null)
const confirmReset = ref(false)

type SingleplayerWorld = WorldWithInstance & { type: 'singleplayer'; path: string }

const singleplayerWorlds = computed(() =>
	worlds.value.filter((w): w is SingleplayerWorld => w.type === 'singleplayer'),
)

const worldOptions = computed<ComboboxOption<string>[]>(() =>
	singleplayerWorlds.value.map((w) => ({
		value: `${w.instance_id}/${w.path}`,
		label: w.name,
		subLabel: w.instance_id,
	})),
)

onMounted(async () => {
	worlds.value = await get_recent_worlds(100, ['normal', 'favorite', 'hidden']).catch(() => [])
})

function askReset() {
	if (needsStop('start a new world')) return
	confirmReset.value = true
}

async function resetWorld() {
	if (needsStop('start a new world')) return
	await run(() => localServers.resetWorld(id, newSeed.value.trim() || ''))
	confirmReset.value = false
	newSeed.value = ''
}

async function replaceWorld() {
	if (needsStop('replace the world')) return
	const world = singleplayerWorlds.value.find(
		(w) => `${w.instance_id}/${w.path}` === worldKey.value,
	)
	if (!world) return
	const instanceDir = await get_full_path(world.instance_id)
	await run(() => localServers.replaceWorld(id, `${instanceDir}/saves/${world.path}`))
	worldKey.value = null
}
</script>

<template>
	<SettingGroup v-if="info" title="World">
		<SettingRow
			stacked
			title="Start a new world"
			description="Deletes the current world. Make a backup first if you might want it back."
		>
			<Input
				v-if="confirmReset"
				v-model="newSeed"
				placeholder="Seed (random if empty)"
				wrapper-class="w-52"
			/>
			<Button v-if="!confirmReset" :disabled="saving" @click="askReset">
				<RefreshCwIcon /> Reset world…
			</Button>
			<template v-else>
				<Button type="outlined" @click="confirmReset = false"><XIcon /> Cancel</Button>
				<Button type="colored" color="red" :disabled="saving" @click="resetWorld">
					<TrashIcon /> Delete and reset
				</Button>
			</template>
		</SettingRow>
		<SettingRow
			stacked
			title="Use a singleplayer world"
			description="Replaces the current world with a copy of one of your worlds."
		>
			<div class="flex w-full items-center gap-2">
				<Combobox
					v-model="worldKey"
					class="min-w-0 flex-1"
					:options="worldOptions"
					placeholder="Pick a world"
					searchable
				/>
				<Button class="shrink-0" :disabled="saving || !worldKey" @click="replaceWorld">
					Replace
				</Button>
			</div>
		</SettingRow>
	</SettingGroup>
</template>

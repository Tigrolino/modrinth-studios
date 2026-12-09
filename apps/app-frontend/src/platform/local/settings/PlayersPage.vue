<script setup lang="ts">
/** Modrinth Studios addition: whitelist, operators and bans of a server on this PC. */
import { PlusIcon, XIcon } from '@modrinth/assets'
import { Avatar, Button, Input, Toggle } from '@modrinth/ui'
import { onMounted, ref } from 'vue'

import { type LocalPlayerList, type LocalPlayers, localServers } from '../bridge'
import SettingRow from './SettingRow.vue'
import { useLocalSettings } from './state'

const { id, info, properties, saving, run, saveProperties } = useLocalSettings()

const players = ref<LocalPlayers>({ whitelist: [], ops: [], banned: [] })
const newName = ref<Record<LocalPlayerList, string>>({ whitelist: '', ops: '', banned: '' })

const LISTS: { list: LocalPlayerList; title: string; description: string; add: string }[] = [
	{
		list: 'ops',
		title: 'Operators',
		description: 'Can use admin commands like /gamemode and /tp.',
		add: 'Make operator',
	},
	{
		list: 'banned',
		title: 'Banned players',
		description: "Can't join until you unban them.",
		add: 'Ban',
	},
]

async function loadPlayers() {
	players.value = await localServers.players(id).catch(() => players.value)
}
onMounted(loadPlayers)

async function change(list: LocalPlayerList, add: boolean, name: string) {
	if (!name.trim()) return
	const done = await run(async () => {
		await localServers.editPlayers(id, list, add, name.trim())
		return true
	})
	if (done) {
		if (add) newName.value[list] = ''
		await loadPlayers()
	}
}

const head = (uuid: string) => `https://mc-heads.net/avatar/${uuid.replace(/-/g, '')}/32`
</script>

<template>
	<div v-if="info" class="flex flex-col gap-6">
		<SettingRow title="Whitelist" description="Only the people on the list below can join.">
			<Toggle
				:model-value="properties['white-list'] === 'true'"
				:disabled="saving"
				@update:model-value="
					saveProperties({
						'white-list': $event ? 'true' : 'false',
						'enforce-whitelist': $event ? 'true' : 'false',
					})
				"
			/>
		</SettingRow>
		<div v-if="properties['white-list'] === 'true'" class="-mt-3 flex flex-wrap items-center gap-2">
			<span
				v-for="player in players.whitelist"
				:key="player.uuid || player.name"
				class="flex items-center gap-2 rounded-xl border border-solid border-surface-4 bg-surface-2 py-1 pl-1.5 pr-2 text-sm font-semibold text-contrast"
			>
				<Avatar :src="head(player.uuid)" :alt="player.name" size="20px" no-shadow />
				{{ player.name }}
				<button
					class="flex cursor-pointer border-0 bg-transparent p-0 text-secondary hover:text-red"
					:aria-label="`Remove ${player.name}`"
					@click="change('whitelist', false, player.name)"
				>
					<XIcon class="size-4" />
				</button>
			</span>
			<form
				class="flex items-center gap-2"
				@submit.prevent="change('whitelist', true, newName.whitelist)"
			>
				<Input v-model="newName.whitelist" placeholder="Player name" wrapper-class="w-40" />
				<Button native-type="submit" :disabled="saving || !newName.whitelist.trim()">
					<PlusIcon /> Add
				</Button>
			</form>
		</div>
		<template v-for="section in LISTS" :key="section.list">
			<SettingRow stacked :title="section.title" :description="section.description">
				<form
					class="flex items-center gap-2"
					@submit.prevent="change(section.list, true, newName[section.list])"
				>
					<Input v-model="newName[section.list]" placeholder="Player name" wrapper-class="w-40" />
					<Button native-type="submit" :disabled="saving || !newName[section.list].trim()">
						{{ section.add }}
					</Button>
				</form>
			</SettingRow>
			<div v-if="players[section.list].length" class="-mt-3 flex flex-wrap gap-2">
				<span
					v-for="player in players[section.list]"
					:key="player.uuid || player.name"
					class="flex items-center gap-2 rounded-xl border border-solid border-surface-4 bg-surface-2 py-1 pl-1.5 pr-2 text-sm font-semibold text-contrast"
				>
					<Avatar :src="head(player.uuid)" :alt="player.name" size="20px" no-shadow />
					{{ player.name }}
					<button
						class="flex cursor-pointer border-0 bg-transparent p-0 text-secondary hover:text-red"
						:aria-label="`Remove ${player.name}`"
						@click="change(section.list, false, player.name)"
					>
						<XIcon class="size-4" />
					</button>
				</span>
			</div>
		</template>
	</div>
</template>

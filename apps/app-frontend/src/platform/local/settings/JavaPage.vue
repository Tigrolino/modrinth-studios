<script setup lang="ts">
/** Modrinth Studios addition: memory and Java of a server on this PC. */
import { Combobox, type ComboboxOption, Input, Slider, Toggle } from '@modrinth/ui'
import { computed, onMounted, ref, watch } from 'vue'

import { getMaxMemory } from '@/platform/app-lib/jre/commands'

import { localServers } from '../bridge'
import SettingGroup from './SettingGroup.vue'
import SettingRow from './SettingRow.vue'
import { useLocalSettings } from './state'

const { id, info, saving, run, saveOptions } = useLocalSettings()

const pcMemoryMb = ref(8192)
const memoryGb = ref(4)
const extraArgs = ref('')

onMounted(() => {
	getMaxMemory()
		.then((kib) => (pcMemoryMb.value = Math.round(kib / 1024)))
		.catch(() => undefined)
})

watch(info, (value) => {
	if (!value) return
	memoryGb.value = value.memory_mb / 1024
	extraArgs.value = value.options.extra_jvm_args
})

let memoryTimer: number | undefined
watch(memoryGb, () => {
	window.clearTimeout(memoryTimer)
	memoryTimer = window.setTimeout(saveMemory, 600)
})

const maxGb = computed(() => Math.max(1, Math.floor((pcMemoryMb.value * 0.75) / 512) / 2))

async function saveMemory() {
	if (!info.value) return
	const memory_mb = Math.round(memoryGb.value * 2) * 512
	if (memory_mb === info.value.memory_mb) return
	const updated = await run(() => localServers.edit(id, { memory_mb }))
	if (updated) info.value = updated
}

const javaOptions = computed<ComboboxOption<number | null>[]>(() => {
	const needed = info.value?.java_major
	return [
		{
			value: null,
			label: needed ? `Java ${needed}` : 'Automatic',
			subLabel: needed ? 'Recommended for this version' : undefined,
		},
		...[8, 11, 17, 21, 25]
			.filter((major) => major !== needed)
			.map((major) => ({ value: major, label: `Java ${major}` })),
	]
})
</script>

<template>
	<SettingGroup v-if="info" title="Java and memory">
		<SettingRow
			stacked
			title="Memory"
			:description="`How much of your PC's ${Math.round(pcMemoryMb / 1024)} GB the server may use.`"
		>
			<div class="w-full">
				<Slider
					v-model="memoryGb"
					:min="1"
					:max="maxGb"
					:step="0.5"
					unit="GB"
					aria-label="Memory"
				/>
			</div>
		</SettingRow>
		<template v-if="info.java_major">
			<SettingRow
				stacked
				title="Java version"
				description="Sylvite picks the one Minecraft needs. Only change it if a mod asks for another."
			>
				<Combobox
					class="w-56"
					:model-value="info.options.java_major"
					:options="javaOptions"
					:display-value="
						javaOptions.find((o) => o.value === (info?.options.java_major ?? null))?.label
					"
					:disabled="saving"
					@update:model-value="saveOptions({ java_major: $event ?? null })"
				/>
			</SettingRow>
			<SettingRow
				title="Performance flags"
				description="Aikar's flags, the usual memory tuning for Minecraft servers."
			>
				<Toggle
					:model-value="info.options.performance_flags"
					:disabled="saving"
					@update:model-value="saveOptions({ performance_flags: !!$event })"
				/>
			</SettingRow>
			<SettingRow
				stacked
				title="Extra Java arguments"
				description="For experts. Leave this empty if you're not sure."
			>
				<Input
					v-model="extraArgs"
					type="text"
					placeholder="-Dexample=true"
					wrapper-class="w-full"
					@blur="
						extraArgs !== info.options.extra_jvm_args && saveOptions({ extra_jvm_args: extraArgs })
					"
				/>
			</SettingRow>
		</template>
	</SettingGroup>
</template>

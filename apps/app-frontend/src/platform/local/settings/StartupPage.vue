<script setup lang="ts">
/** Modrinth Studios addition: when a server on this PC starts and stops by itself. */
import { Input, Toggle } from '@modrinth/ui'
import { ref, watch } from 'vue'

import SettingGroup from './SettingGroup.vue'
import SettingRow from './SettingRow.vue'
import { useLocalSettings } from './state'

const { info, saving, saveOptions } = useLocalSettings()

const restartTime = ref('04:00')
const emptyMinutes = ref<string | number>('30')
const isWindows = navigator.userAgent.includes('Windows')

watch(info, (value) => {
	if (!value) return
	if (value.options.daily_restart) restartTime.value = value.options.daily_restart
	if (value.options.stop_when_empty_minutes)
		emptyMinutes.value = String(value.options.stop_when_empty_minutes)
})

function minutes() {
	return Math.max(1, Math.round(Number(emptyMinutes.value) || 30))
}
</script>

<template>
	<SettingGroup v-if="info" title="Starting and stopping">
		<SettingRow
			title="Start when Sylvite opens"
			description="The server starts by itself every time you open Sylvite."
		>
			<Toggle
				:model-value="info.options.auto_start"
				:disabled="saving"
				@update:model-value="saveOptions({ auto_start: !!$event })"
			/>
		</SettingRow>
		<SettingRow
			v-if="isWindows"
			title="Start when the PC turns on"
			description="Sylvite opens hidden in the tray when you sign in to Windows and starts this server."
		>
			<Toggle
				:model-value="info.options.boot_start"
				:disabled="saving"
				@update:model-value="saveOptions({ boot_start: !!$event })"
			/>
		</SettingRow>
		<SettingRow
			title="Restart after a crash"
			description="Tries up to 3 times in 10 minutes, then stops and leaves the error in the console."
		>
			<Toggle
				:model-value="info.options.restart_on_crash"
				:disabled="saving"
				@update:model-value="saveOptions({ restart_on_crash: !!$event })"
			/>
		</SettingRow>
		<SettingRow
			title="Daily restart"
			description="Frees memory on servers that run for days. Players get a 1-minute warning."
		>
			<Input
				v-if="info.options.daily_restart"
				v-model="restartTime"
				type="time"
				wrapper-class="w-28"
				@blur="saveOptions({ daily_restart: restartTime })"
			/>
			<Toggle
				:model-value="!!info.options.daily_restart"
				:disabled="saving"
				@update:model-value="saveOptions({ daily_restart: $event ? restartTime : null })"
			/>
		</SettingRow>
		<SettingRow
			title="Stop when nobody is on"
			description="Saves power. Press Start again when you want to play."
		>
			<template v-if="info.options.stop_when_empty_minutes">
				<Input
					v-model="emptyMinutes"
					type="number"
					wrapper-class="w-20"
					@blur="saveOptions({ stop_when_empty_minutes: minutes() })"
				/>
				<span class="text-sm text-secondary">min</span>
			</template>
			<Toggle
				:model-value="!!info.options.stop_when_empty_minutes"
				:disabled="saving"
				@update:model-value="saveOptions({ stop_when_empty_minutes: $event ? minutes() : null })"
			/>
		</SettingRow>
	</SettingGroup>
</template>

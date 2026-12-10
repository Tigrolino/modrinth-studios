<script setup lang="ts">
/**
 * Sylvite addition: the most space a server on this PC may use, in
 * the General tab. Sylvite says so when it's full, and can stop the server.
 */
import { Input, Toggle } from '@modrinth/ui'
import { ref, watch } from 'vue'

import { useLocalSettings } from './state'

const { info, saving, saveOptions } = useLocalSettings()

const limitGb = ref('20')

watch(
	info,
	(value) => {
		if (value?.options.storage_limit_mb)
			limitGb.value = String(Math.round((value.options.storage_limit_mb / 1024) * 10) / 10)
	},
	{ immediate: true },
)

function limitMb() {
	return Math.max(1024, Math.round((Number(limitGb.value) || 20) * 1024))
}

function saveLimit() {
	if (!info.value?.options.storage_limit_mb) return
	const mb = limitMb()
	if (mb !== info.value.options.storage_limit_mb) saveOptions({ storage_limit_mb: mb })
}
</script>

<template>
	<div v-if="info" class="flex flex-col gap-4">
		<div class="flex items-center justify-between gap-4">
			<div class="flex flex-col gap-1">
				<h3 class="m-0 text-lg font-semibold text-contrast">Storage limit</h3>
				<p class="m-0">
					The most space the server's folder may use. Backups don't count. You get a notification
					when it's full.
				</p>
			</div>
			<Toggle
				:model-value="!!info.options.storage_limit_mb"
				:disabled="saving"
				aria-label="Storage limit"
				@update:model-value="saveOptions({ storage_limit_mb: $event ? limitMb() : null })"
			/>
		</div>
		<template v-if="info.options.storage_limit_mb">
			<div class="flex items-center gap-2">
				<Input
					v-model="limitGb"
					type="number"
					wrapper-class="w-32"
					aria-label="Storage limit in GB"
					@blur="saveLimit"
					@keydown.enter="saveLimit"
				/>
				<span class="text-secondary">GB</span>
			</div>
			<div class="flex items-center justify-between gap-4">
				<div class="flex flex-col gap-1">
					<span class="font-semibold text-contrast">Stop the server when it's full</span>
					<span>
						Saves and stops the server so it can't grow any further, and won't start again until
						there's room.
					</span>
				</div>
				<Toggle
					:model-value="info.options.storage_enforce"
					:disabled="saving"
					aria-label="Stop the server when it's full"
					@update:model-value="saveOptions({ storage_enforce: !!$event })"
				/>
			</div>
		</template>
	</div>
</template>

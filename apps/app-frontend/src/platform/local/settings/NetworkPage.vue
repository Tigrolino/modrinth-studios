<script setup lang="ts">
/** Modrinth Studios addition: who can join a server on this PC, and Bedrock players. */
import { Chips, CopyCode, Input, Toggle } from '@modrinth/ui'
import { computed, ref, watch } from 'vue'

import { localServers } from '../bridge'
import SettingGroup from './SettingGroup.vue'
import SettingRow from './SettingRow.vue'
import { useLocalSettings } from './state'

type Who = 'pc' | 'network'
const WHO_LABELS: Record<Who, string> = { pc: 'Just this PC', network: 'My home network' }

const { id, info, properties, saving, run, saveProperties, needsStop } = useLocalSettings()

const port = ref<string | number>('25565')
watch(info, (value) => {
	if (value) port.value = String(value.port)
})

const who = computed<Who>(() => (properties.value['server-ip'] === '127.0.0.1' ? 'pc' : 'network'))

async function savePort() {
	const value = Math.round(Number(port.value))
	if (!info.value || !value || value === info.value.port) return
	if (needsStop('change the port')) {
		port.value = String(info.value.port)
		return
	}
	if (value < 1024 || value > 65535) {
		port.value = String(info.value.port)
		return
	}
	const updated = await run(() => localServers.edit(id, { port: value }))
	if (updated) info.value = updated
}

async function setBedrock(enabled: boolean) {
	if (needsStop('turn Bedrock on or off')) return
	const updated = await run(() => localServers.setBedrock(id, enabled))
	if (updated) info.value = updated
}
</script>

<template>
	<SettingGroup v-if="info" title="Network">
		<SettingRow
			stacked
			title="Who can join"
			description="My home network means phones, consoles and other PCs on your Wi-Fi. Friends outside your home also need port forwarding on your router."
		>
			<Chips
				:model-value="who"
				:items="['pc', 'network'] as Who[]"
				:format-label="(item: Who) => WHO_LABELS[item]"
				:capitalize="false"
				hide-checkmark-icon
				size="small"
				@update:model-value="saveProperties({ 'server-ip': $event === 'pc' ? '127.0.0.1' : '' })"
			/>
		</SettingRow>
		<SettingRow
			stacked
			title="Port"
			description="Java players join on this port. 25565 is the usual one."
		>
			<Input v-model="port" type="number" wrapper-class="w-28" @blur="savePort" />
		</SettingRow>
		<SettingRow
			title="Let Bedrock players join"
			description="Phones, consoles and Windows Bedrock. Adds Geyser and Floodgate; turning it off removes them again."
		>
			<Toggle
				:model-value="!!info.bedrock_port"
				:disabled="saving"
				@update:model-value="setBedrock(!!$event)"
			/>
		</SettingRow>
		<SettingRow
			v-if="info.bedrock_port"
			title="Bedrock port"
			description="Bedrock players add a server with your address and this port."
		>
			<CopyCode :text="String(info.bedrock_port)" />
		</SettingRow>
	</SettingGroup>
</template>

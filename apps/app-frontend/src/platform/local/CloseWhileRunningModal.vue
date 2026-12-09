<script setup lang="ts">
/**
 * Modrinth Studios addition: asked when Sylvite is closed while servers on
 * this PC are running. Keep them running from the tray, or stop them and close.
 */
import { MonitorIcon, StopCircleIcon } from '@modrinth/assets'
import { Button, Checkbox, NewModal } from '@modrinth/ui'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'

import { CLOSE_REQUESTED_EVENT, type LocalServerInfo, localServers } from './bridge'
import { SOFTWARE_NAMES } from './server'

const modal = ref<InstanceType<typeof NewModal>>()
const running = ref<LocalServerInfo[]>([])
const remember = ref(false)
const working = ref(false)

const title = computed(() =>
	running.value.length === 1
		? `${running.value[0].name} is still running`
		: `${running.value.length} servers are still running`,
)

async function open() {
	running.value = await localServers.running().catch(() => [])
	if (running.value.length === 0) {
		await localServers.closeChoice(false, false)
		return
	}
	remember.value = false
	working.value = false
	modal.value?.show()
}

async function choose(keepRunning: boolean) {
	working.value = true
	try {
		modal.value?.hide()
		await localServers.closeChoice(keepRunning, remember.value)
	} finally {
		working.value = false
	}
}

let unlisten: UnlistenFn | undefined
onMounted(async () => {
	unlisten = await listen(CLOSE_REQUESTED_EVENT, () => open())
})
onBeforeUnmount(() => unlisten?.())
</script>

<template>
	<NewModal ref="modal" :header="title" width="34rem" max-width="calc(100vw - 2rem)">
		<div class="flex flex-col gap-4">
			<p class="m-0 text-secondary">
				Players can keep playing if Sylvite keeps running in the background, in the tray by the
				clock.
			</p>
			<ul class="m-0 flex flex-col gap-2 p-0">
				<li
					v-for="server in running"
					:key="server.id"
					class="flex list-none items-center gap-3 rounded-xl bg-surface-2 px-3 py-2"
				>
					<span class="size-2 shrink-0 rounded-full bg-green"></span>
					<span class="truncate font-semibold text-contrast">{{ server.name }}</span>
					<span class="ml-auto shrink-0 text-sm text-secondary">
						{{ SOFTWARE_NAMES[server.software] }} · port {{ server.port }}
					</span>
				</li>
			</ul>
		</div>
		<template #actions>
			<div class="flex flex-wrap items-center justify-between gap-3">
				<Checkbox
					v-model="remember"
					v-tooltip="'You can change this later in Settings → Behavior'"
					label="Don't ask me again"
				/>
				<div class="flex gap-2">
					<Button type="outlined" :disabled="working" @click="choose(true)">
						<MonitorIcon />
						Keep running
					</Button>
					<Button type="colored" color="red" :disabled="working" @click="choose(false)">
						<StopCircleIcon />
						Stop and close
					</Button>
				</div>
			</div>
		</template>
	</NewModal>
</template>

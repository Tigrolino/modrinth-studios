<script setup lang="ts">
/**
 * Modrinth Studios addition: what closing Sylvite does while servers on this
 * PC are running (also set by "Don't ask me again" in the close pop-up).
 */
import { Chips, injectNotificationManager } from '@modrinth/ui'
import { onMounted, ref } from 'vue'

import { type CloseBehavior, localServers } from './bridge'

const { handleError } = injectNotificationManager()

const LABELS: Record<CloseBehavior, string> = {
	ask: 'Ask me',
	keep_running: 'Keep running in tray',
	stop_servers: 'Stop servers',
}
const OPTIONS: CloseBehavior[] = ['ask', 'keep_running', 'stop_servers']

const behavior = ref<CloseBehavior | null>(null)

onMounted(async () => {
	behavior.value = await localServers.getCloseBehavior().catch(() => 'ask' as const)
})

async function update(value: CloseBehavior | null | undefined) {
	if (!value) return
	behavior.value = value
	await localServers.setCloseBehavior(value).catch(handleError)
}
</script>

<template>
	<section class="mt-8 border-0 border-t border-solid border-divider pt-6">
		<h2 class="m-0 text-xl font-semibold text-contrast">Servers on this PC</h2>
		<div class="mt-4 flex flex-col gap-3">
			<div>
				<h3 class="m-0 text-lg font-semibold text-contrast">When I close Sylvite</h3>
				<p class="m-0 mt-1">
					What happens if a server on this PC is still running when you close the app. In the
					background, Sylvite sits in the tray by the clock.
				</p>
			</div>
			<Chips
				v-if="behavior"
				:model-value="behavior"
				:items="OPTIONS"
				:format-label="(item: CloseBehavior) => LABELS[item]"
				:capitalize="false"
				aria-label="When I close Sylvite"
				@update:model-value="update"
			/>
		</div>
	</section>
</template>

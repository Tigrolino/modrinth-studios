<script setup lang="ts">
/**
 * Modrinth Studios addition: everything about how a server on this PC runs, on
 * one page: who can join, Java and memory, startup, the world, and deleting it.
 */
import { SpinnerIcon, TrashIcon } from '@modrinth/assets'
import { Admonition, Button, injectServerSettings } from '@modrinth/ui'
import { useQueryClient } from '@tanstack/vue-query'
import { ref } from 'vue'
import { useRouter } from 'vue-router'

import { localServers } from '../bridge'
import ConfirmDeleteServerModal from './ConfirmDeleteServerModal.vue'
import JavaPage from './JavaPage.vue'
import NetworkPage from './NetworkPage.vue'
import StartupPage from './StartupPage.vue'
import { useLocalSettings } from './state'
import WorldPage from './WorldPage.vue'

const { id, info, busy, run, needsStop } = useLocalSettings()
const serverSettings = injectServerSettings(null)
const router = useRouter()
const queryClient = useQueryClient()

const confirmModal = ref<InstanceType<typeof ConfirmDeleteServerModal>>()
const removing = ref(false)

function askDelete() {
	if (needsStop('delete it')) return
	confirmModal.value?.show()
}

async function deleteServer() {
	if (!info.value || removing.value) return
	removing.value = true
	const done = await run(async () => {
		await localServers.remove(id)
		return true
	})
	removing.value = false
	if (!done) return
	queryClient.removeQueries({ queryKey: ['servers', 'detail', serverSettings?.serverId] })
	serverSettings?.closeModal?.()
	await router.push('/hosting/manage')
}
</script>

<template>
	<div class="flex flex-col gap-6">
		<Admonition v-if="busy" type="info" header="The server is running">
			Stop it to turn Bedrock on or off, change the world or delete the server. Java and memory
			changes apply the next time it starts.
		</Admonition>
		<div class="server-sections flex flex-col">
			<NetworkPage />
			<JavaPage />
			<StartupPage />
			<WorldPage />
			<div v-if="info" class="flex flex-col gap-2.5">
				<h2 id="delete-server-label" class="m-0 block text-lg font-semibold text-contrast">
					Delete server
				</h2>
				<Button
					type="colored"
					color="red"
					aria-labelledby="delete-server-label"
					:disabled="removing"
					class="w-fit"
					@click="askDelete"
				>
					<SpinnerIcon v-if="removing" class="animate-spin" />
					<TrashIcon v-else />
					{{ removing ? 'Deleting…' : 'Delete server' }}
				</Button>
				<p class="m-0">
					Permanently deletes the server from this PC, including its world, configs, backups and all
					installed content. Be careful, as once you delete a server there is no way to recover it.
				</p>
				<ConfirmDeleteServerModal ref="confirmModal" :name="info.name" @delete="deleteServer" />
			</div>
		</div>
	</div>
</template>

<style scoped>
.server-sections > * + * {
	margin-top: 2rem;
	padding-top: 2rem;
	border-top: 1px solid var(--color-divider);
}
</style>

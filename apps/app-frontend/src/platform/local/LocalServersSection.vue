<script setup lang="ts">
/**
 * Modrinth Studios addition: servers hosted on this PC, listed on the Hosting
 * page in their own "This PC" group with quick Start / Stop buttons.
 */
import { PlayIcon, SpinnerIcon, StopCircleIcon } from '@modrinth/assets'
import { Button, HostingSourceTag, injectNotificationManager, ServerListing } from '@modrinth/ui'
import { useQuery } from '@tanstack/vue-query'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'

import {
	LOCAL_SERVER_EVENT,
	type LocalServerEvent,
	localServers,
	type LocalServerState,
} from './bridge'
import { makeLocalServerId } from './ids'
import { localInstalls, trackLocalInstalls } from './install-progress'
import { toArchonServerV0 } from './server'

const props = withDefaults(defineProps<{ search?: string }>(), { search: '' })

const { addNotification } = injectNotificationManager()

const { data, refetch } = useQuery({
	queryKey: ['local-servers', 'list'],
	queryFn: () => localServers.list(),
	staleTime: 5_000,
	refetchInterval: 30_000,
})

const servers = computed(() => {
	const query = props.search.trim().toLowerCase()
	return (data.value ?? [])
		.filter((s) => !query || s.name.toLowerCase().includes(query))
		.map((info) => ({ info, listing: toArchonServerV0(info) }))
})

const busy = ref<Record<string, boolean>>({})
trackLocalInstalls()

const STATE_LABELS: Record<LocalServerState, string> = {
	stopped: 'Stopped',
	installing: 'Installing…',
	starting: 'Starting…',
	running: 'Running',
	stopping: 'Stopping…',
	crashed: 'Crashed',
}

function statusClass(info: { installed: boolean; state: LocalServerState }) {
	if (!info.installed || info.state === 'crashed')
		return 'bg-[color-mix(in_srgb,var(--color-red)_14%,transparent)] text-red'
	if (info.state === 'running')
		return 'bg-[color-mix(in_srgb,var(--color-green)_14%,transparent)] text-green'
	if (info.state === 'starting' || info.state === 'stopping')
		return 'bg-[color-mix(in_srgb,var(--color-orange)_14%,transparent)] text-orange'
	return 'bg-surface-4 text-secondary'
}

function isActive(state: LocalServerState) {
	return state === 'starting' || state === 'running' || state === 'stopping'
}

async function toggle(id: string, state: LocalServerState) {
	busy.value[id] = true
	try {
		if (isActive(state)) await localServers.stop(id)
		else await localServers.start(id)
	} catch (error) {
		addNotification({
			type: 'error',
			title: isActive(state) ? "Couldn't stop the server" : "Couldn't start the server",
			text: (error as { message?: string })?.message ?? String(error),
		})
	} finally {
		busy.value[id] = false
		await refetch()
	}
}

let unlisten: UnlistenFn | undefined
onMounted(async () => {
	unlisten = await listen<LocalServerEvent>(LOCAL_SERVER_EVENT, (event) => {
		if (event.payload.event === 'state') refetch()
	})
})
onBeforeUnmount(() => unlisten?.())
</script>

<template>
	<section v-if="servers.length > 0" class="flex flex-col gap-3">
		<div class="flex items-center gap-2.5">
			<h2 class="m-0 text-xl font-semibold text-primary">This PC</h2>
			<HostingSourceTag source="local" />
		</div>
		<ul class="m-0 flex flex-col gap-3 p-0">
			<li
				v-for="{ info, listing } in servers"
				:key="info.id"
				class="relative list-none"
				:data-local-server="makeLocalServerId(info.id)"
			>
				<ServerListing v-bind="listing" />
				<div
					v-if="info.state === 'installing'"
					class="absolute right-4 top-1/2 flex w-56 -translate-y-1/2 flex-col gap-1.5"
				>
					<span class="flex items-center gap-2 text-sm font-semibold text-contrast">
						<SpinnerIcon class="size-4 animate-spin" />
						Installing{{
							localInstalls.get(info.id)?.fraction != null
								? ` ${Math.round((localInstalls.get(info.id)?.fraction ?? 0) * 100)}%`
								: '…'
						}}
					</span>
					<span class="truncate text-xs text-secondary">{{
						localInstalls.get(info.id)?.message ?? 'Getting ready'
					}}</span>
					<span class="h-1.5 overflow-hidden rounded-full bg-surface-4">
						<span
							class="block h-full rounded-full bg-brand transition-[width]"
							:style="{
								width: `${Math.round((localInstalls.get(info.id)?.fraction ?? 0) * 100)}%`,
							}"
						></span>
					</span>
				</div>
				<div v-else class="absolute right-4 top-1/2 flex -translate-y-1/2 items-center gap-3">
					<span
						class="inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-sm font-semibold"
						:class="statusClass(info)"
					>
						<span
							class="size-2 rounded-full bg-current"
							:class="{ 'animate-pulse': info.state === 'starting' || info.state === 'stopping' }"
						></span>
						{{ info.installed ? STATE_LABELS[info.state] : 'Setup failed' }}
					</span>
					<Button
						v-if="isActive(info.state)"
						type="outlined"
						:disabled="busy[info.id] || info.state === 'stopping'"
						@click.stop="toggle(info.id, info.state)"
					>
						<SpinnerIcon v-if="busy[info.id]" class="animate-spin" />
						<StopCircleIcon v-else class="text-red" />
						Stop
					</Button>
					<Button
						v-else
						type="colored"
						color="green"
						:disabled="busy[info.id]"
						@click.stop="toggle(info.id, info.state)"
					>
						<SpinnerIcon v-if="busy[info.id]" class="animate-spin" />
						<PlayIcon v-else />
						{{ info.installed ? 'Start' : 'Try again' }}
					</Button>
				</div>
			</li>
		</ul>
	</section>
</template>

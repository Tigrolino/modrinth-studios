<!-- One group in the Replays tab: in normal flow with an Accordion-style collapse; only rows inside an open group are virtualized. -->
<script setup lang="ts">
import type { Replay } from '@/helpers/replays'

import ReplayGroupHeader from './ReplayGroupHeader.vue'
import ReplayItem from './ReplayItem.vue'

defineProps<{
	label: string
	replays: Replay[]
	renderedReplays: Replay[]
	rowsHeight: number
	virtualRowsTop: number
	collapsed: boolean
	hideHeader: boolean
	instanceId: string
	selectedKeys: ReadonlySet<string>
	selectionActive: boolean
}>()

const emit = defineEmits<{
	(e: 'update:collapsed', collapsed: boolean): void
	(e: 'toggle-selection' | 'open-folder' | 'rename' | 'delete', replay: Replay): void
}>()

// Keep in sync with REPLAY_ROW_HEIGHT in replays/index.vue.
const ROW_HEIGHT = 88

function selectionKey(replay: Replay): string {
	return `${replay.kind}-${replay.fileName}`
}
</script>

<template>
	<div class="flex w-full flex-col">
		<ReplayGroupHeader
			v-if="!hideHeader"
			:label="label"
			:count="replays.length"
			:is-open="!collapsed"
			@toggle="emit('update:collapsed', !collapsed)"
		/>
		<div class="group-content" :class="{ open: hideHeader || !collapsed }">
			<div>
				<div class="relative w-full" :style="{ height: `${rowsHeight}px` }">
					<div
						v-for="(replay, index) in renderedReplays"
						:key="`${replay.kind}-${replay.fileName}`"
						class="absolute inset-x-0"
						:style="{ transform: `translateY(${virtualRowsTop + index * ROW_HEIGHT}px)` }"
					>
						<ReplayItem
							:replay="replay"
							:instance-id="instanceId"
							:selected="selectedKeys.has(selectionKey(replay))"
							:selection-active="selectionActive"
							@toggle-selection="emit('toggle-selection', replay)"
							@open-folder="emit('open-folder', replay)"
							@rename="emit('rename', replay)"
							@delete="emit('delete', replay)"
						/>
					</div>
				</div>
			</div>
		</div>
	</div>
</template>

<style scoped>
/* Same collapse as Accordion.vue's `.accordion-content`. */
.group-content {
	display: grid;
	grid-template-rows: 0fr;
	transition: grid-template-rows 0.3s ease-in-out;
}

@media (prefers-reduced-motion) {
	.group-content {
		transition: none !important;
	}
}

.group-content.open {
	grid-template-rows: 1fr;
}

.group-content > div {
	overflow: hidden;
}
</style>

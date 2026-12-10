<!-- A replay row, styled like WorldItem.vue. -->
<script setup lang="ts">
import {
	CheckIcon,
	EditIcon,
	FolderOpenIcon,
	MoreVerticalIcon,
	TrashIcon,
	VideoIcon,
} from '@modrinth/assets'
import {
	BulletDivider,
	commonMessages,
	defineMessages,
	TagItem,
	TeleportOverflowMenu,
	useFormatDateTime,
	useVIntl,
} from '@modrinth/ui'
import { onBeforeUnmount, onMounted, ref } from 'vue'

import { getReplayThumbnail, type Replay } from '@/helpers/replays'

const LONG_PRESS_MS = 450
const LONG_PRESS_MOVE_TOLERANCE_PX = 8

const props = withDefaults(
	defineProps<{
		replay: Replay
		instanceId: string
		selected?: boolean
		selectionActive?: boolean
	}>(),
	{
		selected: false,
		selectionActive: false,
	},
)

const emit = defineEmits<{
	'open-folder': []
	rename: []
	delete: []
	'toggle-selection': []
}>()

const { formatMessage } = useVIntl()
const formatDateTime = useFormatDateTime({ timeStyle: 'short', dateStyle: 'medium' })

// Loaded per row; `null` means the replay has no thumbnail.
const thumbnail = ref<string | null | undefined>(undefined)

onMounted(async () => {
	thumbnail.value = await getReplayThumbnail(
		props.instanceId,
		props.replay.kind,
		props.replay.fileName,
	).catch(() => null)
})

// Hold a row to start selecting; after that a click anywhere on the row toggles it.
let pressTimer: ReturnType<typeof setTimeout> | undefined
let pressOrigin: { x: number; y: number } | undefined
let suppressClick = false

function clearPressTimer() {
	if (pressTimer !== undefined) {
		clearTimeout(pressTimer)
		pressTimer = undefined
	}
	pressOrigin = undefined
}

function onRowPointerDown(event: PointerEvent) {
	// Left mouse button / primary touch contact only — ignore right-click,
	// middle-click, etc.
	if (event.button !== 0) return
	pressOrigin = { x: event.clientX, y: event.clientY }
	clearTimeout(pressTimer)
	pressTimer = setTimeout(() => {
		pressTimer = undefined
		suppressClick = true
		emit('toggle-selection')
	}, LONG_PRESS_MS)
}

function onRowPointerMove(event: PointerEvent) {
	if (!pressOrigin) return
	const dx = event.clientX - pressOrigin.x
	const dy = event.clientY - pressOrigin.y
	if (Math.hypot(dx, dy) > LONG_PRESS_MOVE_TOLERANCE_PX) clearPressTimer()
}

function onRowClick() {
	if (suppressClick) {
		suppressClick = false
		return
	}
	if (props.selectionActive) emit('toggle-selection')
}

onBeforeUnmount(clearPressTimer)

const messages = defineMessages({
	moreOptions: {
		id: 'app.instance.replays.more-options',
		defaultMessage: 'More options',
	},
	select: { id: 'app.instance.replays.select', defaultMessage: 'Select' },
	deselect: { id: 'app.instance.replays.deselect', defaultMessage: 'Deselect' },
	openFolder: {
		id: 'app.instance.replays.open-folder',
		defaultMessage: 'Open folder',
	},
	singleplayer: {
		id: 'app.instance.replays.singleplayer',
		defaultMessage: 'Singleplayer',
	},
	multiplayer: {
		id: 'app.instance.replays.multiplayer',
		defaultMessage: 'Multiplayer',
	},
})

function formatDuration(ms: number): string {
	const totalSeconds = Math.floor(ms / 1000)
	const hours = Math.floor(totalSeconds / 3600)
	const minutes = Math.floor((totalSeconds % 3600) / 60)
	const seconds = totalSeconds % 60
	const pad = (n: number) => n.toString().padStart(2, '0')
	return hours > 0 ? `${hours}:${pad(minutes)}:${pad(seconds)}` : `${minutes}:${pad(seconds)}`
}

function formatFileSize(bytes: number): string {
	if (bytes < 1024) return `${bytes} B`
	const units = ['KB', 'MB', 'GB']
	let value = bytes / 1024
	let unitIndex = 0
	while (value >= 1024 && unitIndex < units.length - 1) {
		value /= 1024
		unitIndex++
	}
	return `${value.toFixed(1)} ${units[unitIndex]}`
}
</script>

<template>
	<div
		class="clickable-card select-none grid items-center gap-2 p-3 bg-bg-raised border border-solid border-surface-4 rounded-[20px] transition-[filter] ease-out min-h-20"
		:class="[
			selectionActive
				? 'grid-cols-[auto_auto_minmax(0,3fr)_minmax(0,4fr)_auto] cursor-pointer'
				: 'grid-cols-[auto_minmax(0,3fr)_minmax(0,4fr)_auto]',
			{ '!border-brand': selected },
		]"
		@pointerdown="onRowPointerDown"
		@pointermove="onRowPointerMove"
		@pointerup="clearPressTimer"
		@pointerleave="clearPressTimer"
		@pointercancel="clearPressTimer"
		@click="onRowClick"
	>
		<!-- Selection checkbox, shown once selection mode is on. -->
		<button
			v-if="selectionActive"
			type="button"
			class="flex items-center justify-center size-6 shrink-0 rounded-full border-0 bg-transparent p-0 cursor-pointer"
			:aria-label="formatMessage(selected ? messages.deselect : messages.select)"
			:aria-pressed="selected"
			@pointerdown.stop
			@click.stop="emit('toggle-selection')"
		>
			<span
				class="relative flex items-center justify-center size-5 rounded-full"
				:class="
					selected
						? 'bg-brand'
						: 'border-2 border-solid border-secondary bg-transparent hover:border-primary'
				"
			>
				<CheckIcon v-if="selected" class="size-3.5 [stroke-width:3]" />
			</span>
		</button>
		<div
			class="flex items-center justify-center size-12 shrink-0 overflow-hidden !rounded-[14px]"
			:class="
				thumbnail
					? 'bg-surface-4'
					: replay.kind === 'flashback'
						? 'bg-[color-mix(in_srgb,var(--color-purple)_18%,transparent)] text-purple'
						: 'bg-brand-highlight text-brand'
			"
		>
			<img
				v-if="thumbnail"
				:src="thumbnail"
				alt=""
				loading="lazy"
				decoding="async"
				class="size-full object-cover"
			/>
			<VideoIcon v-else class="size-6" />
		</div>
		<div class="flex flex-col justify-center gap-0.5 h-full min-w-0">
			<div class="flex items-center gap-1.5">
				<div class="text-base text-contrast font-semibold truncate">{{ replay.name }}</div>
				<TagItem class="text-xs" :style="`--_color: var(--color-secondary)`">
					{{ replay.kind === 'flashback' ? 'Flashback' : 'ReplayMod' }}
				</TagItem>
				<span v-if="replay.minecraftVersion" class="text-sm text-secondary shrink-0">
					{{ replay.minecraftVersion }}
				</span>
			</div>
			<div class="flex items-center gap-1.5 text-sm text-secondary min-w-0">
				<span class="truncate">{{ replay.fileName }}</span>
				<BulletDivider class="shrink-0" />
				<span class="shrink-0">
					{{ formatDateTime(new Date((replay.recordedAt ?? replay.modified) * 1000)) }}
				</span>
			</div>
		</div>
		<div class="font-semibold flex items-center gap-1 justify-center text-center text-secondary">
			<!-- Flashback doesn't record singleplayer vs server, so show its world name instead of guessing. -->
			<template
				v-if="replay.serverName || replay.worldName || typeof replay.singleplayer === 'boolean'"
			>
				<span class="truncate">
					{{
						replay.serverName ??
						replay.worldName ??
						(replay.singleplayer
							? formatMessage(messages.singleplayer)
							: formatMessage(messages.multiplayer))
					}}
				</span>
				<BulletDivider />
			</template>
			<template v-if="replay.durationMs">
				<span class="shrink-0 font-normal">{{ formatDuration(replay.durationMs) }}</span>
				<BulletDivider />
			</template>
			<span class="shrink-0 font-normal">{{ formatFileSize(replay.size) }}</span>
		</div>
		<div class="flex gap-1 justify-end" @pointerdown.stop @click.stop>
			<TeleportOverflowMenu
				type="quiet"
				:label="formatMessage(messages.moreOptions)"
				:options="[
					{
						id: 'open-folder',
						label: formatMessage(messages.openFolder),
						action: () => emit('open-folder'),
					},
					{
						id: 'rename',
						label: formatMessage(commonMessages.renameButton),
						action: () => emit('rename'),
					},
					{
						id: 'delete',
						label: formatMessage(commonMessages.deleteLabel),
						tone: 'red',
						action: () => emit('delete'),
					},
				]"
			>
				<MoreVerticalIcon aria-hidden="true" />
				<template #open-folder>
					<FolderOpenIcon aria-hidden="true" />
					{{ formatMessage(messages.openFolder) }}
				</template>
				<template #rename>
					<EditIcon aria-hidden="true" />
					{{ formatMessage(commonMessages.renameButton) }}
				</template>
				<template #delete>
					<TrashIcon aria-hidden="true" />
					{{ formatMessage(commonMessages.deleteLabel) }}
				</template>
			</TeleportOverflowMenu>
		</div>
	</div>
</template>

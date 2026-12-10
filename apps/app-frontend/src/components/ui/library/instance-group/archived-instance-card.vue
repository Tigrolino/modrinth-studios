<script setup lang="ts">
import { HistoryIcon, SpinnerIcon } from '@modrinth/assets'
import { Button, IconButton, useVIntl } from '@modrinth/ui'
import { computed } from 'vue'

import InstanceArchivedBadge from '@/components/ui/library/instance-group/instance-archived-badge.vue'
import InstanceCardView from '@/components/ui/library/instance-group/instance-card-view.vue'
import InstanceSelectionButton from '@/components/ui/library/instance-group/instance-selection-button.vue'
import { getLibraryInstanceSelectionKey, useLibrary } from '@/components/ui/library/use-library'
import type { ArchivedLibraryInstance } from '@/features/library/archived-instances/types'
import { useArchivedInstances } from '@/features/library/archived-instances/use-archived-instances'
import { archiveMessages, libraryInstanceMessages } from '@/features/library/messages'

const props = defineProps<{
	instance: ArchivedLibraryInstance
	instanceGroupId: string
	isSelectionAnchor?: boolean
}>()

const emit = defineEmits<{
	(e: 'toggle-selection', shiftKey: boolean): void
}>()

const { formatMessage } = useVIntl()
const {
	selectedLibraryInstances,
	isLibraryInstanceSelectionActive,
	canSelectLibraryInstance,
	handleArchivedInstanceContextMenu,
} = useLibrary()
const { restore, isBusy } = useArchivedInstances()

const selected = computed(() =>
	selectedLibraryInstances.value.has(
		getLibraryInstanceSelectionKey({
			instanceId: props.instance.id,
			groupId: props.instanceGroupId,
		}),
	),
)

const selectable = computed(() => selected.value || canSelectLibraryInstance(props.instance.id))
const busy = computed(() => isBusy(props.instance.id))
const restoreLabel = computed(() =>
	formatMessage(busy.value ? archiveMessages.restoring : archiveMessages.restore),
)

const toggleSelection = (event?: MouseEvent) => {
	emit('toggle-selection', event?.shiftKey ?? false)
}

const restoreInstance = () => {
	if (!busy.value) void restore(props.instance)
}

const activateCard = (event: MouseEvent) => {
	if (isLibraryInstanceSelectionActive.value || event.shiftKey) {
		if (selectable.value) toggleSelection(event)
	} else {
		restoreInstance()
	}
}

const handleKeydown = (event: KeyboardEvent) => {
	if (event.target !== event.currentTarget) return

	if (event.key === 'Enter') {
		event.preventDefault()
		if (isLibraryInstanceSelectionActive.value) {
			toggleSelection()
		} else {
			restoreInstance()
		}
	} else if (event.key === ' ' && isLibraryInstanceSelectionActive.value) {
		event.preventDefault()
		toggleSelection()
	}
}
</script>

<template>
	<InstanceCardView
		class="group/card cursor-pointer -outline-offset-2 focus-visible:!outline-2 hover:brightness-110"
		:instance="instance"
		:selected="selected"
		dimmed
		:class="{ '!cursor-default opacity-50': !selectable }"
		data-library-instance-card
		:data-instance-id="instance.id"
		:data-instance-group="instanceGroupId"
		role="button"
		tabindex="0"
		:aria-label="
			isLibraryInstanceSelectionActive
				? formatMessage(
						selected
							? libraryInstanceMessages.deselectWithName
							: libraryInstanceMessages.selectWithName,
						{ name: instance.name },
					)
				: formatMessage(archiveMessages.restoreWithName, { name: instance.name })
		"
		:aria-pressed="isLibraryInstanceSelectionActive ? selected : undefined"
		@click="activateCard"
		@keydown="handleKeydown"
		@contextmenu.prevent.stop="
			(event: MouseEvent) => handleArchivedInstanceContextMenu(event, instance)
		"
	>
		<template #icon-overlay="{ compact }">
			<InstanceArchivedBadge :size="instance.size" :compact="compact" />
			<div
				v-if="!compact && !isLibraryInstanceSelectionActive"
				class="absolute bottom-2 right-2 z-[2] flex origin-bottom-right items-center gap-1.5 transition-[opacity,transform]"
				:class="
					busy
						? 'scale-100 opacity-100'
						: 'scale-90 opacity-0 group-hover/card:scale-100 group-hover/card:opacity-100 group-focus-visible/card:scale-100 group-focus-visible/card:opacity-100 group-has-[:focus-visible]/card:scale-100 group-has-[:focus-visible]/card:opacity-100'
				"
			>
				<Button
					type="colored"
					color="brand"
					size="sm"
					class="!rounded-xl !px-2.5"
					:disabled="busy"
					@click.stop="restoreInstance"
				>
					<SpinnerIcon v-if="busy" class="animate-spin" />
					<HistoryIcon v-else />
					{{ restoreLabel }}
				</Button>
			</div>
		</template>
		<template #leading="{ compact }">
			<IconButton
				v-if="compact && !isLibraryInstanceSelectionActive"
				v-tooltip="restoreLabel"
				:label="restoreLabel"
				type="colored"
				color="brand"
				size="md"
				:disabled="busy"
				class="origin-bottom transition-opacity"
				:class="
					busy
						? 'scale-100 opacity-100'
						: 'scale-75 opacity-0 group-hover/card:scale-100 group-hover/card:opacity-100 group-focus-visible/card:scale-100 group-focus-visible/card:opacity-100 group-has-[:focus-visible]/card:scale-100 group-has-[:focus-visible]/card:opacity-100'
				"
				@click.stop="restoreInstance"
			>
				<SpinnerIcon v-if="busy" class="animate-spin" />
				<HistoryIcon v-else />
			</IconButton>
		</template>
		<template #overlay="{ compact }">
			<InstanceSelectionButton
				v-if="selectable"
				:selected="selected"
				:compact="compact"
				:is-selection-anchor="isSelectionAnchor"
				@toggle="toggleSelection"
			/>
		</template>
	</InstanceCardView>
</template>

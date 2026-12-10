<!-- A collapsible group header for the Replays tab, with its own short row height. -->
<script setup lang="ts">
import { DropdownIcon } from '@modrinth/assets'
import { defineMessages, useVIntl } from '@modrinth/ui'

const props = defineProps<{
	label: string
	count: number
	isOpen: boolean
}>()

const emit = defineEmits<{
	toggle: []
}>()

const { formatMessage } = useVIntl()
const messages = defineMessages({
	collapseGroup: { id: 'app.instance.replays.group.collapse', defaultMessage: 'Collapse {label}' },
	expandGroup: { id: 'app.instance.replays.group.expand', defaultMessage: 'Expand {label}' },
})
</script>

<template>
	<button
		type="button"
		class="flex h-11 w-full cursor-pointer items-center gap-2 border-0 bg-transparent px-1 text-left"
		:aria-expanded="isOpen"
		:aria-label="
			formatMessage(isOpen ? messages.collapseGroup : messages.expandGroup, { label: props.label })
		"
		@click="emit('toggle')"
	>
		<DropdownIcon
			class="size-4 shrink-0 text-secondary transition-transform duration-200"
			:class="{ 'rotate-180': isOpen }"
		/>
		<h3 class="m-0 text-sm font-semibold text-secondary uppercase tracking-wide truncate">
			{{ label }}
		</h3>
		<span class="text-sm text-secondary tabular-nums shrink-0">{{ count }}</span>
		<div class="h-px flex-1 bg-surface-4" />
	</button>
</template>

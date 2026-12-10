<script setup lang="ts">
/** A server folder on this PC: typed or browsed for in setup, moved on request in settings. */
import {
	FolderOpenIcon,
	FolderSearchIcon,
	RightArrowIcon,
	SpinnerIcon,
	UndoIcon,
} from '@modrinth/assets'
import { Button, IconButton, Input } from '@modrinth/ui'

defineProps<{
	path: string
	mode: 'pick' | 'move'
	label: string
	/** Pick mode: a custom folder is set, so offer to go back to the default. */
	custom?: boolean
	busy?: boolean
}>()

const emit = defineEmits<{
	'update:path': [value: string]
	browse: []
	reset: []
	open: []
	move: []
}>()
</script>

<template>
	<div v-if="mode === 'pick'" class="flex gap-2">
		<Input
			:model-value="path"
			class="min-w-0 flex-1"
			size="medium"
			:aria-label="label"
			placeholder="Path to folder..."
			@update:model-value="emit('update:path', String($event ?? ''))"
		/>
		<IconButton
			v-if="custom"
			v-tooltip="'Use the default folder'"
			label="Use the default folder"
			size="lg"
			@click="emit('reset')"
		>
			<UndoIcon />
		</IconButton>
		<IconButton v-tooltip="'Browse'" label="Browse" size="lg" @click="emit('browse')">
			<FolderSearchIcon />
		</IconButton>
	</div>
	<div v-else class="flex gap-2">
		<Input :model-value="path" class="min-w-0 flex-1" size="medium" :aria-label="label" readonly />
		<IconButton
			v-tooltip="'Open folder'"
			label="Open folder"
			size="lg"
			:disabled="busy"
			@click="emit('open')"
		>
			<FolderOpenIcon />
		</IconButton>
		<Button type="colored" color="brand" size="lg" :disabled="busy" @click="emit('move')">
			<SpinnerIcon v-if="busy" class="animate-spin" />
			<RightArrowIcon v-else />
			{{ busy ? 'Moving…' : 'Move' }}
		</Button>
	</div>
</template>

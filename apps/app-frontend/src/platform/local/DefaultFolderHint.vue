<script setup lang="ts">
/** Warns when a server folder sits in Sylvite's data folder, which is removed with the app's data. */
import { CircleAlertIcon } from '@modrinth/assets'

defineProps<{ kind: 'server' | 'backups' }>()
</script>

<template>
	<span
		v-tooltip="
			kind === 'server'
				? 'This is inside Sylvite’s own folder. If you uninstall Sylvite and delete its data, this server is deleted too. Pick another folder to keep it safe.'
				: 'This is inside Sylvite’s own folder. If you uninstall Sylvite and delete its data, these backups are deleted too. Pick another folder to keep them safe.'
		"
		class="inline-flex cursor-help text-orange"
		tabindex="0"
		aria-label="Default folder"
	>
		<CircleAlertIcon class="size-4" />
	</span>
</template>

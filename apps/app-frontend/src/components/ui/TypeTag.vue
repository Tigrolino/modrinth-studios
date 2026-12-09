<script setup lang="ts">
/** Modrinth Studios addition: a small "Instance" or "Server" tag so the two are easy to tell apart. */
import { GameIcon, ServerIcon } from '@modrinth/assets'
import { defineMessages, useVIntl } from '@modrinth/ui'

defineProps<{ type: 'instance' | 'server' }>()

const { formatMessage } = useVIntl()

const messages = defineMessages({
	instance: { id: 'app.type-tag.instance', defaultMessage: 'Instance' },
	server: { id: 'app.type-tag.server', defaultMessage: 'Server' },
})
</script>

<template>
	<span
		class="inline-flex shrink-0 items-center gap-1 rounded-full border border-solid px-2 py-px text-[11px] font-bold leading-4"
		:class="
			type === 'server'
				? 'border-[color-mix(in_srgb,var(--color-purple)_40%,transparent)] bg-[color-mix(in_srgb,var(--color-purple)_16%,transparent)] text-purple'
				: 'border-transparent bg-surface-5 text-secondary'
		"
	>
		<ServerIcon v-if="type === 'server'" class="size-3" aria-hidden="true" />
		<GameIcon v-else class="size-3" aria-hidden="true" />
		{{ formatMessage(type === 'server' ? messages.server : messages.instance) }}
	</span>
</template>

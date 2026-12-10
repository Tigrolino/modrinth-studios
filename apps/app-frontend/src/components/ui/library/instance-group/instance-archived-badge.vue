<script setup lang="ts">
import { ArchiveIcon } from '@modrinth/assets'
import { useVIntl } from '@modrinth/ui'

import { formatStorageSize } from '@/composables/use-studio-instance-storage'
import { archiveMessages } from '@/features/library/messages'

defineProps<{
	size: number
	compact: boolean
}>()

const { formatMessage } = useVIntl()
</script>

<template>
	<span
		v-tooltip="formatMessage(archiveMessages.archivedBadge, { size: formatStorageSize(size) })"
		class="absolute z-[2] flex items-center justify-center rounded-full bg-white/70 text-surface-1"
		:class="compact ? 'left-0 top-0 size-4' : 'left-1.5 top-1.5 size-6'"
		role="img"
		:aria-label="formatMessage(archiveMessages.archivedBadge, { size: formatStorageSize(size) })"
	>
		<ArchiveIcon :class="compact ? 'size-2.5' : 'size-4'" class="[stroke-width:2.5]" />
	</span>
</template>

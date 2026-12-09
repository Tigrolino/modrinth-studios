<template>
	<span class="hosting-source-tag" :class="source">
		<ModrinthLogoIcon v-if="source === 'modrinth'" class="size-3.5 shrink-0" aria-hidden="true" />
		<MonitorIcon v-else-if="source === 'local'" class="size-3.5 shrink-0" aria-hidden="true" />
		<ServerIcon v-else class="size-3.5 shrink-0" aria-hidden="true" />
		{{
			source === 'modrinth'
				? 'Modrinth Hosting'
				: source === 'local'
					? 'This PC'
					: 'Pterodactyl server'
		}}
	</span>
</template>

<script setup lang="ts">
/**
 * Modrinth Studios addition: says where a server comes from, so Modrinth's
 * paid hosting and a person's own Pterodactyl panel are never mixed up.
 * Modrinth keeps its own green and logo whatever accent color is picked.
 */
import { ModrinthLogoIcon, MonitorIcon, ServerIcon } from '@modrinth/assets'

defineProps<{
	source: 'modrinth' | 'pterodactyl' | 'local'
}>()
</script>

<style scoped>
.hosting-source-tag {
	display: inline-flex;
	align-items: center;
	gap: 0.375rem;
	height: 1.5rem;
	padding: 0 0.625rem;
	border-radius: 999px;
	border: 1px solid;
	font-size: 0.75rem;
	font-weight: 600;
	line-height: 1;
	white-space: nowrap;
	flex-shrink: 0;
}

.hosting-source-tag.modrinth {
	color: #1bd96a;
	background: rgba(27, 217, 106, 0.12);
	border-color: rgba(27, 217, 106, 0.35);
}

:global(.light-mode) .hosting-source-tag.modrinth,
:global(.light) .hosting-source-tag.modrinth {
	color: #00894a;
}

.hosting-source-tag.pterodactyl {
	color: var(--color-brand);
	background: color-mix(in srgb, var(--color-brand) 14%, transparent);
	border-color: color-mix(in srgb, var(--color-brand) 40%, transparent);
}
.hosting-source-tag.local {
	color: var(--color-blue);
	background: var(--color-blue-highlight, color-mix(in srgb, var(--color-blue) 14%, transparent));
	border-color: color-mix(in srgb, var(--color-blue) 40%, transparent);
}
</style>

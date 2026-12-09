<script setup lang="ts">
/** Modrinth Studios addition: one setting, laid out like the instance settings. */
defineProps<{ title: string; description?: string; stacked?: boolean }>()
</script>

<template>
	<section v-if="stacked" class="flex flex-col gap-2.5">
		<h2 class="m-0 text-lg font-semibold text-contrast">{{ title }}</h2>
		<div class="flex flex-wrap items-center gap-2">
			<slot />
		</div>
		<p v-if="description" class="m-0">{{ description }}</p>
	</section>
	<div v-else class="flex items-center justify-between gap-4">
		<div class="flex flex-col gap-1">
			<h2 class="m-0 text-lg font-semibold text-contrast">{{ title }}</h2>
			<p v-if="description" class="m-0">{{ description }}</p>
		</div>
		<div class="flex shrink-0 items-center gap-2">
			<slot />
		</div>
	</div>
</template>

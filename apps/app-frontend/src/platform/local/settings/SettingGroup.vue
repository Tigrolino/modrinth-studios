<script setup lang="ts">
/** Sylvite addition: a titled group of settings on a server settings page. */
defineProps<{ title: string }>()
</script>

<template>
	<div class="flex flex-col gap-5">
		<h3 class="m-0 text-sm font-bold uppercase tracking-wide text-secondary">{{ title }}</h3>
		<slot />
	</div>
</template>

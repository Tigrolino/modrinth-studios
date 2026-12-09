<script setup lang="ts">
/** Modrinth Studios addition: a server software's logo, as in the setup mockups. */
import grassBlock from '@modrinth/assets/illustrations/instance-icons/grass-block.png'
import { computed } from 'vue'

import type { SoftwareLogo } from './catalog'

const props = withDefaults(defineProps<{ logo: SoftwareLogo; size?: number }>(), { size: 40 })

const box = computed(() => ({
	width: `${props.size}px`,
	height: `${props.size}px`,
	borderRadius: `${Math.round(props.size / 4)}px`,
}))
const badgeSize = computed(() => Math.round(props.size * 0.6))
</script>

<template>
	<div class="relative shrink-0" :style="{ width: `${size}px`, height: `${size}px` }">
		<div v-if="logo.kind === 'grass'" class="grid place-items-center bg-surface-4" :style="box">
			<img
				:src="grassBlock"
				alt=""
				class="block object-contain"
				:style="{ width: `${size * 0.72}px`, height: `${size * 0.72}px` }"
			/>
		</div>
		<div
			v-else
			class="overflow-hidden"
			:class="logo.padded ? 'bg-surface-4 p-[5px]' : ''"
			:style="{ ...box, boxSizing: 'border-box' }"
		>
			<img :src="logo.src" alt="" class="block size-full object-contain" />
		</div>
		<div
			v-if="logo.kind === 'image' && logo.badge"
			class="absolute -bottom-2 -right-2 overflow-hidden border-2 border-solid border-bg-raised bg-bg-raised"
			:style="{
				width: `${badgeSize}px`,
				height: `${badgeSize}px`,
				borderRadius: `${Math.round(badgeSize / 3)}px`,
			}"
		>
			<img :src="logo.badge" alt="" class="block size-full object-contain" />
		</div>
	</div>
</template>

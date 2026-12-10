<!-- Video background mode: a fixed <video> behind the whole app, since a CSS background can't play video. -->
<template>
	<video
		v-if="show"
		ref="videoEl"
		class="studio-video-bg"
		:src="src"
		:loop="state.backgroundVideoPaths.length <= 1"
		preload="auto"
		autoplay
		muted
		disablepictureinpicture
		playsinline
		@ended="onEnded"
	></video>
</template>

<script setup>
import { convertFileSrc } from '@tauri-apps/api/core'
import { computed, useTemplateRef, watch } from 'vue'

import { advanceVideoOnEnded, useStudioAppearance } from '@/composables/use-studio-appearance'

const state = useStudioAppearance()
const videoEl = useTemplateRef('videoEl')

const show = computed(() => state.backgroundMode === 'video' && !!state.backgroundVideoPath)
const src = computed(() =>
	state.backgroundVideoPath ? convertFileSrc(state.backgroundVideoPath) : undefined,
)

// With several videos, `loop` is off so `ended` fires and the next clip plays.
function onEnded() {
	advanceVideoOnEnded()
}

// Some engines only pick up a new `src` after an explicit load().
watch(src, async () => {
	const el = videoEl.value
	if (!el) return
	el.load()
	try {
		await el.play()
	} catch {
		// Autoplay can be rejected in some contexts (e.g. no user interaction
		// yet) — nothing more to do here, it'll just sit on its first frame.
	}
})
</script>

<style scoped>
.studio-video-bg {
	position: fixed;
	inset: 0;
	width: 100%;
	height: 100%;
	object-fit: cover;
	z-index: -1;
	pointer-events: none;
}
</style>

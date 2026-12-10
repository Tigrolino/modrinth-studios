<template>
	<Transition name="splash-fade" @after-leave="onAfterLeave">
		<!-- Sylvite: always dark, whatever the theme setting. -->
		<div
			v-if="!doneLoading || splashPreviewActive"
			class="splash-screen dark"
			:class="{ 'default-art': !appearance.splashBackgroundPath }"
		>
			<div class="app-logo-wrapper" data-tauri-drag-region>
				<!-- Sylvite addition: the crystal mark plus "sylvite" in Poppins, also used in the title bar. -->
				<StudioTextLogo class="app-logo" />
				<ProgressBar class="loading-bar" :progress="progress" />
				<span v-if="message" class="text-secondary">{{ message }}</span>
			</div>
			<div class="gradient-bg" data-tauri-drag-region></div>
			<video
				v-if="isVideoBackground"
				key="splash-video-bg"
				class="cube-bg splash-video-bg has-custom-bg"
				:src="customBackgroundSrc"
				autoplay
				muted
				loop
				disablepictureinpicture
				playsinline
			></video>
			<!-- Keyed so switching modes replaces the element instead of reusing an old <video>. -->
			<div
				v-else
				key="splash-image-bg"
				class="cube-bg"
				:class="{ 'has-custom-bg': !!appearance.splashBackgroundPath }"
				:style="customBackgroundStyle"
			></div>
			<div class="base-bg"></div>
		</div>
	</Transition>
</template>

<script setup>
import { defineMessages, injectLoadingState, useVIntl } from '@modrinth/ui'
import { convertFileSrc } from '@tauri-apps/api/core'
import { computed, onMounted, ref, watch } from 'vue'

import ProgressBar from '@/components/ui/ProgressBar.vue'
import StudioTextLogo from '@/components/ui/StudioTextLogo.vue'
import { useAppEvent } from '@/composables/use-app-event'
import { SPLASH_PREVIEW_DURATION_MS, splashPreviewActive } from '@/composables/use-splash-preview'
import { useStudioAppearance } from '@/composables/use-studio-appearance'
import { debugStartup } from '@/helpers/startup-debug'

const { formatMessage } = useVIntl()

const messages = defineMessages({
	movingAppDirectory: {
		id: 'app.splash.moving-app-directory',
		defaultMessage: 'Moving your app directory...',
	},
})

const doneLoading = ref(false)
const loadingProgress = ref(0)
const directoryMoveFraction = ref(null)

const progress = computed(() =>
	directoryMoveFraction.value === null
		? Math.min(loadingProgress.value, 100)
		: directoryMoveFraction.value * 100,
)
const message = computed(() =>
	directoryMoveFraction.value === null ? null : formatMessage(messages.movingAppDirectory),
)

// Sylvite addition: a picked startup background, sized to cover instead of the default artwork's sizing.
const appearance = useStudioAppearance()

const VIDEO_EXTENSIONS = ['mp4', 'webm', 'mov', 'm4v']

function extensionOf(path) {
	return path.split(/[/\\]/).pop()?.split('.').pop()?.toLowerCase()
}

const isVideoBackground = computed(() => {
	const path = appearance.splashBackgroundPath
	return !!path && VIDEO_EXTENSIONS.includes(extensionOf(path) ?? '')
})

const customBackgroundSrc = computed(() =>
	appearance.splashBackgroundPath ? convertFileSrc(appearance.splashBackgroundPath) : undefined,
)

const customBackgroundStyle = computed(() => {
	if (!appearance.splashBackgroundPath || isVideoBackground.value) return {}
	return {
		backgroundImage: `url("${customBackgroundSrc.value}")`,
		backgroundSize: 'cover',
		backgroundPosition: 'center',
	}
})

// Sylvite addition: "Replay startup animation" previews this screen with a short fake progress fill.
watch(splashPreviewActive, (active) => {
	if (!active) return
	directoryMoveFraction.value = null
	loadingProgress.value = 0
	const start = Date.now()
	const tick = () => {
		if (!splashPreviewActive.value) return
		const elapsed = Date.now() - start
		loadingProgress.value = Math.min(100, (elapsed / SPLASH_PREVIEW_DURATION_MS) * 100)
		if (elapsed < SPLASH_PREVIEW_DURATION_MS) setTimeout(tick, 30)
	}
	tick()
})

const MIN_DISPLAY_MS = 500
const mountedAt = Date.now()

const loading = injectLoadingState()
onMounted(() => debugStartup('Splash mounted'))

function onAfterLeave() {
	debugStartup('Splash fade completed', { displayedMs: Date.now() - mountedAt })
	loading.setEnabled(true)
}

watch(
	[loading.barEnabled, loading.pending],
	([barEnabled, pending]) => {
		debugStartup('Splash loading state changed', { barEnabled, pending })
		if (barEnabled) {
			return
		}

		if (pending) {
			loadingProgress.value = 0
			fakeLoadingIncrease()
			return
		}

		const elapsed = Date.now() - mountedAt
		const delay = Math.max(0, MIN_DISPLAY_MS - elapsed)
		debugStartup('Splash dismissal scheduled', { delayMs: delay, displayedMs: elapsed })

		setTimeout(() => {
			if (loading.pending.value) {
				debugStartup('Splash dismissal deferred: new loading work')
				return
			}
			doneLoading.value = true
			debugStartup('Splash fade started', { displayedMs: Date.now() - mountedAt })
		}, delay)
	},
	{ immediate: true },
)

function fakeLoadingIncrease() {
	if (loadingProgress.value < 95) {
		setTimeout(() => {
			loadingProgress.value += 2
			fakeLoadingIncrease()
		}, 5)
	}
}

useAppEvent('loading', (e) => {
	if (e.event.type === 'directory_move') {
		directoryMoveFraction.value = e.fraction ?? null
	}
})
</script>

<style scoped lang="scss">
.splash-screen {
	position: fixed;
	inset: 0;
	z-index: 10000;

	--splash-cube-image: url('@/assets/loading/tunnel.svg');
}

// Sylvite addition: restores the accent color, which the `.dark` theme block resets on this element.
.splash-screen.dark {
	--color-brand: var(--studio-brand-override, var(--color-green));
	// See the comment on .gradient-bg's `background` above: keeps the top
	// tint following the accent color instead of upstream's plain green.
	--splash-tint-top: color-mix(in srgb, var(--color-brand) 45%, transparent);
}

// Sylvite addition: the tunnel artwork fills the window and only gets a soft glow and a dark center.
.splash-screen.default-art {
	.cube-bg::after {
		inset: auto;
		left: 50%;
		top: 50%;
		width: 100vw;
		height: 100vh;
		transform: translate(-50%, -50%);
		background-size: cover;
		opacity: 0.4;
		mix-blend-mode: normal;
	}

	.gradient-bg {
		background:
			linear-gradient(
				180deg,
				color-mix(in srgb, var(--color-brand) 10%, transparent) 0%,
				transparent 55%
			),
			radial-gradient(
				ellipse at 50% 50%,
				rgba(22, 24, 28, 0.85) 0%,
				rgba(22, 24, 28, 0.5) 25%,
				rgba(22, 24, 28, 0) 70%
			);
	}
}

.splash-fade-leave-active {
	transition: opacity 0.3s ease-in-out;
}

.splash-fade-leave-to {
	opacity: 0;
}

.app-logo-wrapper {
	position: absolute;
	top: 0;
	left: 0;
	height: 100vh;
	width: 100%;

	display: flex;
	flex-direction: column;
	justify-content: center;
	align-items: center;

	gap: 1rem;
	color: var(--color-contrast);

	z-index: 9998;
}

.app-logo {
	height: 2.25rem;
	width: fit-content;
}

.loading-bar {
	max-width: 20rem;
}

.gradient-bg {
	position: absolute;
	height: 100vh;
	width: 100vw;
	// Sylvite addition: the tint follows the accent color (see .splash-screen.dark).
	background:
		linear-gradient(180deg, var(--splash-tint-top) 0%, var(--splash-tint-bottom) 97.29%),
		linear-gradient(0deg, var(--splash-overlay), var(--splash-overlay));
	z-index: 9997;
}

.cube-bg {
	position: absolute;

	left: 50%;
	top: 50%;
	transform: translate(-50%, -50%);

	width: 180vw;
	height: 180vh;
	background-color: var(--color-bg);

	z-index: 9996;

	&::after {
		content: '';
		position: absolute;
		inset: 0;
		background: var(--splash-cube-image) center no-repeat;
		background-size: contain;
		opacity: var(--splash-cube-opacity);
		mix-blend-mode: var(--splash-cube-blend);
	}

	// Sylvite addition: hide the default artwork overlay when a custom background is set.
	&.has-custom-bg::after {
		opacity: 0;
	}
}

// Sylvite addition: a video background covers the whole screen.
.splash-video-bg {
	position: absolute;
	inset: 0;
	left: 0;
	top: 0;
	transform: none;
	width: 100%;
	height: 100%;
	object-fit: cover;
	background: none;
}

.base-bg {
	position: absolute;
	top: 0;
	left: 0;
	width: 100%;
	height: 100%;
	background: var(--color-bg);
	z-index: 9995;
}
</style>

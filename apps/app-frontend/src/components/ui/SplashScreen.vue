<template>
	<Transition name="splash-fade" @after-leave="onAfterLeave">
		<!-- Modrinth Studios: upstream made this screen properly light/dark
		     theme-aware (`${theme.active}-mode`, with its own light cube
		     artwork and tint colors). Studio still hardcodes `dark` here on
		     purpose — see the `.splash-screen.dark` rule below — so this
		     screen looks the same regardless of the person's theme setting;
		     `useTheme()` was intentionally not pulled in for that reason. -->
		<div
			v-if="!doneLoading || splashPreviewActive"
			class="splash-screen dark"
			:class="{ 'default-art': !appearance.splashBackgroundPath }"
		>
			<div class="app-logo-wrapper" data-tauri-drag-region>
				<!-- Modrinth Studios addition: the crystal mark plus "sylvite" in Poppins, also used in the title bar. -->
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
			<!-- Modrinth Studios: a `key` on both branches forces Vue to fully
			     replace this element (not patch it in place) whenever the mode
			     switches, so a stale <video> element left over from a previous
			     pick never lingers with the wrong `src`/no styling applied. -->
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

// Modrinth Studios addition: a user-picked replacement for the default crystal
// tunnel artwork below (see .cube-bg's `background` in the style block, which stays
// as the fallback whenever no custom image is set). Set inline rather than
// through another CSS custom property because it needs `cover`/`center`
// sizing tuned differently than the default's `contain`/tiled-looking cube
// image — an arbitrary photo shouldn't be forced into the same treatment.
// A GIF needs none of this — an animated GIF used as a plain CSS
// `background-image` already plays and loops on its own, so it flows through
// this exact same path as any other still image with no special-casing.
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

// Modrinth Studios addition: "Replay startup animation" in Settings →
// Appearance re-shows this component briefly so a custom accent color or
// startup background can be previewed without restarting the whole app. That
// button just flips `splashPreviewActive` (see use-splash-preview.ts) — it
// never touches the real loading-state provider below, so it can't be
// confused with (or interfere with) an actual app load. When it's not tied
// to a real load, the progress bar has nothing meaningful to show, so this
// just runs it as a flat few-second fill purely for looks.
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

// Modrinth Studios addition: this component hardcodes the `dark` class
// (see the template) so the splash always looks the same regardless of the
// user's light/dark theme setting. Problem: variables.scss's `.dark` theme
// block also redeclares --color-brand back to plain green on this same
// element, which shadows whatever accent color was inherited from <html>
// (a CSS custom property declared directly on an element always wins over
// an inherited one, regardless of how the ancestor's declaration compares
// in specificity). --studio-brand-override is a bridge variable set by
// use-studio-appearance.ts specifically so this component can restore the
// accent color after the theme block resets it. Needs .splash-screen.dark
// (not just .dark) so this is specific enough to actually win over that
// theme rule.
.splash-screen.dark {
	--color-brand: var(--studio-brand-override, var(--color-green));
	// See the comment on .gradient-bg's `background` above: keeps the top
	// tint following the accent color instead of upstream's plain green.
	--splash-tint-top: color-mix(in srgb, var(--color-brand) 45%, transparent);
}

// Modrinth Studios addition: the default crystal tunnel artwork fills the
// window edge to edge and has its own depth fade, so it skips upstream's
// oversized `contain` sizing and heavy overlay (both tuned for the old cube
// image) and only gets a soft accent glow at the top plus a dark center so
// the logo stays readable. A user-picked background keeps the stock styling.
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
	// Modrinth Studios addition: --splash-tint-top used to be a hardcoded
	// green wash (rgba(66, 131, 92, ...)) regardless of the user's accent
	// color. Overridden below (see .splash-screen.dark) to derive from
	// --color-brand via color-mix so it follows the accent color like the
	// rest of the app. --color-brand is already applied to the document
	// root synchronously before this component ever mounts (see
	// applyStudioAppearance() in main.js), so this is correct on the very
	// first frame, not just after settings load.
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

	// Modrinth Studios addition: upstream's default tunnel artwork above is an
	// unconditional ::after overlay — it has no concept of a user-picked
	// background, so it was painting itself on top of any custom splash
	// image/video/GIF regardless. Suppress it whenever a custom background is
	// actually in effect (see `has-custom-bg`, toggled in the template based
	// on `appearance.splashBackgroundPath`).
	&.has-custom-bg::after {
		opacity: 0;
	}
}

// Modrinth Studios addition: overrides .cube-bg's sizing (above) for the
// video-background case. That base rule oversizes to 180vw/180vh and
// transform-centers itself — tuned for `background-size: contain` on the
// default tunnel artwork / a picked still image, not for a <video> element,
// which should just plainly cover the full screen edge-to-edge instead.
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

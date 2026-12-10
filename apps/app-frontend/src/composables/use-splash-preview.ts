// Sylvite addition: lets Settings → Appearance replay the startup screen, apart from the real loading state.
import { ref } from 'vue'

/** SplashScreen.vue shows itself whenever this is true, in addition to its
 * normal "app hasn't finished loading yet" condition. */
export const splashPreviewActive = ref(false)

export const SPLASH_PREVIEW_DURATION_MS = 2500

let hideTimeout: ReturnType<typeof setTimeout> | undefined

/** Shows the splash screen again for a few seconds. */
export function previewSplashScreen() {
	if (hideTimeout) clearTimeout(hideTimeout)
	// Off first, so a running preview restarts from the beginning.
	splashPreviewActive.value = false
	requestAnimationFrame(() => {
		splashPreviewActive.value = true
		hideTimeout = setTimeout(() => {
			splashPreviewActive.value = false
			hideTimeout = undefined
		}, SPLASH_PREVIEW_DURATION_MS)
	})
}

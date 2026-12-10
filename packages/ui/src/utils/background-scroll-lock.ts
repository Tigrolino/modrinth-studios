/**
 * Sylvite addition: stops the app behind a pop-up from scrolling. The app scrolls inside its own containers,
 * so wheel and touch scrolling that starts behind an open pop-up is cancelled instead.
 */

const APP_ROOTS = '#app, #__nuxt'
const OVERLAY_ROOTS = '[data-modal-root], [data-scroll-lock-allow]'

const locks = new WeakMap<Document, number>()

function isBehindPopup(target: EventTarget | null) {
	if (!(target instanceof Element)) return false
	if (target.closest(OVERLAY_ROOTS)) return false
	return !!target.closest(APP_ROOTS)
}

function block(event: Event) {
	if (event.cancelable && isBehindPopup(event.target)) event.preventDefault()
}

const OPTIONS: AddEventListenerOptions = { capture: true, passive: false }

export function lockBackgroundScroll(doc: Document = document) {
	const count = locks.get(doc) ?? 0
	locks.set(doc, count + 1)
	if (count > 0) return
	doc.addEventListener('wheel', block, OPTIONS)
	doc.addEventListener('touchmove', block, OPTIONS)
}

export function unlockBackgroundScroll(doc: Document = document) {
	const count = locks.get(doc) ?? 0
	if (count === 0) return
	locks.set(doc, count - 1)
	if (count > 1) return
	doc.removeEventListener('wheel', block, OPTIONS)
	doc.removeEventListener('touchmove', block, OPTIONS)
}

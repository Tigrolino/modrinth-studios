import type { Ref } from 'vue'
import { computed, ref, watch, watchEffect } from 'vue'

export interface ScrollViewportOptions {
	onScroll?: () => void
	onResize?: () => void
}

export interface VirtualScrollOptions<T = unknown> {
	// Sylvite addition: `itemHeight` may be a per-item function for mixed heights.
	itemHeight: number | Ref<number> | ((item: T, index: number) => number)
	bufferSize?: number
	initialItemCount?: number
	enabled?: Ref<boolean>
	onNearEnd?: () => void
	nearEndThreshold?: number
}

export function findScrollableAncestor(element: HTMLElement | null): HTMLElement | Window {
	if (!element) return window

	let current: HTMLElement | null = element.parentElement
	while (current) {
		const { overflowY } = getComputedStyle(current)
		if (overflowY === 'auto' || overflowY === 'scroll') {
			return current
		}
		current = current.parentElement
	}
	return window
}

export function getScrollTop(container: HTMLElement | Window): number {
	return container instanceof Window ? window.scrollY : container.scrollTop
}

export function getViewportHeight(container: HTMLElement | Window): number {
	return container instanceof Window ? window.innerHeight : container.clientHeight
}

export function useScrollViewport(options: ScrollViewportOptions = {}) {
	const listContainer = ref<HTMLElement | null>(null)
	const scrollContainer = ref<HTMLElement | Window | null>(null)
	const scrollTop = ref(0)
	const viewportHeight = ref(0)
	const containerOffset = ref(0)
	const relativeScrollTop = computed(() => Math.max(0, scrollTop.value - containerOffset.value))

	function updateContainerOffset() {
		const listEl = listContainer.value
		const container = scrollContainer.value
		if (!listEl || !container) return

		if (container instanceof Window) {
			containerOffset.value = listEl.getBoundingClientRect().top + window.scrollY
		} else {
			const listRect = listEl.getBoundingClientRect()
			const containerRect = container.getBoundingClientRect()
			containerOffset.value = listRect.top - containerRect.top + container.scrollTop
		}
	}

	function syncScrollState() {
		const listEl = listContainer.value
		if (!listEl) return

		const container = findScrollableAncestor(listEl)
		scrollContainer.value = container
		scrollTop.value = getScrollTop(container)
		viewportHeight.value = getViewportHeight(container)
		updateContainerOffset()

		// Sylvite addition: turn off scroll anchoring on the real scroll container, which otherwise jerks
		// while rows mount above the viewport.
		if (!(container instanceof Window)) {
			container.style.overflowAnchor = 'none'
		}
	}

	function resetScrollState() {
		scrollTop.value = 0
		viewportHeight.value = 0
		containerOffset.value = 0
	}

	// Sylvite addition: handle scroll at most once per animation frame.
	let pendingScrollFrame: number | null = null

	function flushScroll() {
		pendingScrollFrame = null
		if (scrollContainer.value) {
			scrollTop.value = getScrollTop(scrollContainer.value)
			updateContainerOffset()
		}

		options.onScroll?.()
	}

	function handleScroll() {
		if (pendingScrollFrame !== null) return
		pendingScrollFrame = window.requestAnimationFrame(flushScroll)
	}

	function handleResize() {
		syncScrollState()
		options.onResize?.()
	}

	watchEffect((onCleanup) => {
		if (typeof window === 'undefined') return

		const listEl = listContainer.value
		if (!listEl) return

		const container = findScrollableAncestor(listEl)
		scrollContainer.value = container
		syncScrollState()

		container.addEventListener('scroll', handleScroll, { passive: true })
		window.addEventListener('resize', handleResize, { passive: true })

		let resizeObserver: ResizeObserver | undefined
		if (!(container instanceof Window)) {
			resizeObserver = new ResizeObserver(() => {
				syncScrollState()
			})
			resizeObserver.observe(container)
		}

		onCleanup(() => {
			container.removeEventListener('scroll', handleScroll)
			window.removeEventListener('resize', handleResize)
			resizeObserver?.disconnect()
			if (pendingScrollFrame !== null) {
				window.cancelAnimationFrame(pendingScrollFrame)
				pendingScrollFrame = null
			}
		})
	})

	return {
		resetScrollState,
		containerOffset,
		listContainer,
		relativeScrollTop,
		scrollContainer,
		scrollTop,
		syncScrollState,
		updateContainerOffset,
		viewportHeight,
	}
}

export function useVirtualScroll<T>(items: Ref<T[]>, options: VirtualScrollOptions<T>) {
	const {
		itemHeight,
		bufferSize = 5,
		initialItemCount = 20,
		enabled,
		onNearEnd,
		nearEndThreshold = 0.2,
	} = options
	// Fixed-height value (0 when `itemHeight` is a per-item function, in which
	// case the `offsets` path below is used instead).
	const resolvedItemHeight = computed(() => {
		if (typeof itemHeight === 'function') return 0
		return typeof itemHeight === 'number' ? itemHeight : itemHeight.value
	})

	const {
		containerOffset,
		listContainer,
		relativeScrollTop,
		resetScrollState,
		scrollContainer,
		syncScrollState,
		viewportHeight,
	} = useScrollViewport({
		onScroll: checkNearEnd,
	})

	// Sylvite addition: cumulative offsets for variable heights, only computed when `itemHeight` is a function.
	const offsets = computed<number[] | null>(() => {
		if (typeof itemHeight !== 'function') return null
		const heights = items.value
		const result = new Array<number>(heights.length + 1)
		result[0] = 0
		for (let i = 0; i < heights.length; i++) {
			result[i + 1] = result[i] + itemHeight(heights[i], i)
		}
		return result
	})

	function heightOf(index: number): number {
		if (typeof itemHeight === 'function') return itemHeight(items.value[index], index)
		return resolvedItemHeight.value
	}

	// Largest index `i` such that `offsets[i] <= target` (offsets is
	// non-decreasing since heights are always >= 0).
	function findOffsetIndex(target: number): number {
		const off = offsets.value!
		let lo = 0
		let hi = off.length - 1
		while (lo < hi) {
			const mid = (lo + hi + 1) >> 1
			if (off[mid] <= target) lo = mid
			else hi = mid - 1
		}
		return Math.min(lo, items.value.length - 1)
	}

	const totalHeight = computed(() => {
		if (offsets.value) return offsets.value[offsets.value.length - 1]
		return items.value.length * resolvedItemHeight.value
	})

	const visibleRange = computed(() => {
		if (enabled && !enabled.value) {
			return { start: 0, end: items.value.length }
		}

		if (!listContainer.value || !scrollContainer.value) {
			return { start: 0, end: Math.min(items.value.length, initialItemCount) }
		}

		if (offsets.value) {
			if (items.value.length === 0) return { start: 0, end: 0 }
			const off = offsets.value
			const start = findOffsetIndex(relativeScrollTop.value)
			const viewportBottom = relativeScrollTop.value + viewportHeight.value
			let end = start
			while (end < items.value.length && off[end] < viewportBottom) end++

			const rangeStart = Math.max(0, start - bufferSize)
			const rangeEnd = Math.min(items.value.length, end + bufferSize)
			return { start: rangeStart, end: rangeEnd }
		}

		const start = Math.floor(relativeScrollTop.value / resolvedItemHeight.value)
		const visibleCount = Math.ceil(viewportHeight.value / resolvedItemHeight.value)
		const rangeSize = visibleCount + bufferSize * 2

		const rangeStart = Math.min(
			Math.max(0, start - bufferSize),
			Math.max(0, items.value.length - rangeSize),
		)
		const rangeEnd = Math.min(items.value.length, rangeStart + rangeSize)

		return {
			start: rangeStart,
			end: rangeEnd,
		}
	})

	const visibleTop = computed(() => {
		if (enabled && !enabled.value) return 0
		if (offsets.value) return offsets.value[visibleRange.value.start]
		return visibleRange.value.start * resolvedItemHeight.value
	})

	const visibleItems = computed(() =>
		items.value.slice(visibleRange.value.start, visibleRange.value.end),
	)

	// Sylvite addition: per-item offset and height for variable-height lists.
	const visibleItemLayout = computed(() => {
		const { start, end } = visibleRange.value
		const top = visibleTop.value
		const result: { offset: number; height: number }[] = []
		for (let i = start; i < end; i++) {
			const itemTop = offsets.value
				? offsets.value[i] - top
				: (i - start) * resolvedItemHeight.value
			result.push({ offset: itemTop, height: heightOf(i) })
		}
		return result
	})

	function scrollToIndex(index: number) {
		if (index < 0 || index >= items.value.length) return
		syncScrollState()
		if (!listContainer.value || !scrollContainer.value) return
		const height = resolvedItemHeight.value
		const top = containerOffset.value + index * height - (viewportHeight.value - height) / 2
		scrollContainer.value.scrollTo({ top: Math.max(0, top), behavior: 'instant' })
		syncScrollState()
	}

	function checkNearEnd() {
		if (!onNearEnd || !listContainer.value || !viewportHeight.value) return

		const containerBottom = listContainer.value.getBoundingClientRect().bottom
		const remainingScroll = containerBottom - viewportHeight.value

		if (remainingScroll < viewportHeight.value * nearEndThreshold) {
			onNearEnd()
		}
	}

	watch(items, () => {
		syncScrollState()
	})

	return {
		listContainer,
		totalHeight,
		visibleRange,
		visibleTop,
		visibleItems,
		visibleItemLayout,
		scrollToIndex,
		resetScrollState,
		syncScrollState,
	}
}

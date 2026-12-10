// Custom accent color, background, surface darkness and app icon, applied through CSS variables
// and studio-overrides.css. Saved in localStorage.
import { convertFileSrc, invoke } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { readFile } from '@tauri-apps/plugin-fs'
import { reactive, watch } from 'vue'

import { type ColorTheme, useTheme } from './use-theme'

const STORAGE_KEY = 'studio-appearance-v1'

export type StudioBackgroundMode = 'default' | 'image' | 'gradient' | 'video'

/** How the next image in `backgroundImagePaths` is picked once one is due. */
export type StudioBackgroundRotationMode = 'loop' | 'random'

/** How often the background changes when more than one is set. `'session'` means once per launch. */
export type StudioBackgroundRotationInterval = 'session' | '5m' | '15m' | '30m' | '1h' | '6h' | '1d'

export interface StudioAppearanceState {
	accentColor: string | null
	backgroundMode: StudioBackgroundMode
	/** The image currently shown, one of `backgroundImagePaths`. */
	backgroundImagePath: string | null
	/** All images to rotate through, copied under $APPCONFIG/studio/backgrounds. */
	backgroundImagePaths: string[]
	/** Like the image fields, but for videos. Shares the rotation settings below. */
	backgroundVideoPath: string | null
	backgroundVideoPaths: string[]
	backgroundRotationMode: StudioBackgroundRotationMode
	backgroundRotationInterval: StudioBackgroundRotationInterval
	/** Unix ms of the last rotation, so long intervals count time the app was closed. */
	backgroundLastRotatedAt: number
	gradientFrom: string
	gradientTo: string
	gradientAngle: number
	/** 0-100: darkens/tints the image or gradient itself toward the app's normal background, for readability */
	backgroundOverlay: number
	/** 0-100: how dark panels are tinted while a custom background is active. */
	surfaceDarkness: number
	/** 0-100: how opaque popups are, in every background mode. */
	popupOpacity: number
	/** 0-20: blur radius in px behind surfaces while a custom background is active. 0 turns it off. */
	glassBlurStrength: number
	windowIconPath: string | null
	/** Keep update buttons and other success colors green instead of the accent. */
	preserveUpdateGreen: boolean
	/** A custom startup screen background, or `null` for the default. */
	splashBackgroundPath: string | null
	/** Recolor the window icon to the accent color when no custom icon is set. */
	tintDefaultIconWithAccent: boolean
	/** Show the instance's disk usage in its header. Off by default since it walks the whole folder. */
	showInstanceStorageUsage: boolean
}

/** The app's own accent color, used whenever the person hasn't picked one. */
export const DEFAULT_ACCENT_COLOR = '#b89cff'
/** Darker take on the default accent, so brand-colored text stays readable on light theme. */
export const DEFAULT_ACCENT_COLOR_LIGHT = '#6a4ee0'

/** The default accent for the theme that's currently active. */
export function defaultAccentColor(): string {
	return useTheme().active === 'light' ? DEFAULT_ACCENT_COLOR_LIGHT : DEFAULT_ACCENT_COLOR
}

const defaults: StudioAppearanceState = {
	accentColor: null,
	backgroundMode: 'default',
	backgroundImagePath: null,
	backgroundImagePaths: [],
	backgroundVideoPath: null,
	backgroundVideoPaths: [],
	backgroundRotationMode: 'loop',
	backgroundRotationInterval: 'session',
	backgroundLastRotatedAt: 0,
	gradientFrom: '#7c3aed',
	gradientTo: '#2563eb',
	gradientAngle: 135,
	backgroundOverlay: 55,
	surfaceDarkness: 40,
	popupOpacity: 100,
	glassBlurStrength: 10,
	windowIconPath: null,
	preserveUpdateGreen: false,
	splashBackgroundPath: null,
	tintDefaultIconWithAccent: true,
	showInstanceStorageUsage: false,
}

function load(): StudioAppearanceState {
	try {
		const raw = localStorage.getItem(STORAGE_KEY)
		if (!raw) return { ...defaults }
		return { ...defaults, ...JSON.parse(raw) }
	} catch (err) {
		console.error('[sylvite] failed to load appearance prefs', err)
		return { ...defaults }
	}
}

const state = reactive<StudioAppearanceState>(load())

// Saving is debounced, since sliders fire many updates a second.
let persistTimeout: ReturnType<typeof setTimeout> | null = null
function schedulePersist() {
	if (persistTimeout) clearTimeout(persistTimeout)
	persistTimeout = setTimeout(() => {
		persistTimeout = null
		try {
			localStorage.setItem(STORAGE_KEY, JSON.stringify(state))
		} catch (err) {
			console.error('[sylvite] failed to save appearance prefs', err)
		}
	}, 300)
}

function hexToRgb(hex: string): [number, number, number] {
	const clean = hex.replace('#', '')
	const value = Number.parseInt(clean.length === 3 ? clean.replace(/(.)/g, '$1$1') : clean, 16)
	return [(value >> 16) & 255, (value >> 8) & 255, value & 255]
}

function hexToRgba(hex: string, alpha: number): string {
	const [r, g, b] = hexToRgb(hex)
	return `rgba(${r}, ${g}, ${b}, ${alpha})`
}

// WCAG relative luminance, to pick readable text on solid accent backgrounds.
function pickContrastColor(hex: string): string {
	const [r, g, b] = hexToRgb(hex)
	const [rl, gl, bl] = [r, g, b].map((c) => {
		const s = c / 255
		return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4
	})
	const luminance = 0.2126 * rl + 0.7152 * gl + 0.0722 * bl
	return luminance > 0.45 ? '#000000' : '#ffffff'
}

// --color-button-bg-selected isn't overridden: it already references the accent.
// The selected-text variables are only overridden when the accent is too dark to read as text.

// Upstream uses literal green in many places, so green follows the accent too unless `preserveUpdateGreen` is on.
const GREEN_ACCENT_PROPERTIES = ['--color-green', '--color-green-highlight'] as const

function applyAccentVars() {
	if (typeof document === 'undefined') return
	const root = document.documentElement.style

	const accent = state.accentColor ?? defaultAccentColor()
	root.setProperty('--color-brand', accent)
	root.setProperty('--color-brand-highlight', hexToRgba(accent, 0.25))
	root.setProperty('--color-brand-shadow', hexToRgba(accent, 0.7))
	root.setProperty(
		'--loading-bar-gradient',
		`linear-gradient(to right, ${accent} 0%, ${accent} 100%)`,
	)
	const contrastColor = pickContrastColor(accent)
	root.setProperty('--color-accent-contrast', contrastColor)
	// Only override when the accent is too dark to read as text.
	if (contrastColor === '#ffffff') {
		root.setProperty('--color-button-text-selected', contrastColor)
		root.setProperty('--studio-accent-safe-text', contrastColor)
	} else {
		root.removeProperty('--color-button-text-selected')
		root.removeProperty('--studio-accent-safe-text')
	}
	if (state.preserveUpdateGreen) {
		for (const prop of GREEN_ACCENT_PROPERTIES) root.removeProperty(prop)
	} else {
		root.setProperty('--color-green', accent)
		root.setProperty('--color-green-highlight', hexToRgba(accent, 0.25))
	}
	// Read by SplashScreen.vue, whose `.dark` class resets --color-brand.
	root.setProperty('--studio-brand-override', accent)
}

function applyBackgroundVars() {
	if (typeof document === 'undefined') return
	const root = document.documentElement.style

	if (state.backgroundMode === 'image' && state.backgroundImagePath) {
		root.setProperty('--studio-bg-image', `url("${convertFileSrc(state.backgroundImagePath)}")`)
		root.removeProperty('--studio-app-bg-color')
	} else if (state.backgroundMode === 'gradient') {
		root.setProperty(
			'--studio-bg-image',
			`linear-gradient(${state.gradientAngle}deg, ${state.gradientFrom}, ${state.gradientTo})`,
		)
		root.removeProperty('--studio-app-bg-color')
	} else if (state.backgroundMode === 'video' && state.backgroundVideoPath) {
		// Video plays from StudioVideoBackground.vue; this just makes the app background transparent.
		root.removeProperty('--studio-bg-image')
		root.setProperty('--studio-app-bg-color', 'transparent')
	} else {
		root.removeProperty('--studio-bg-image')
		root.removeProperty('--studio-app-bg-color')
	}
}

function applyOverlayVar() {
	if (typeof document === 'undefined') return
	const root = document.documentElement.style
	const overlayAlpha = state.backgroundMode === 'default' ? 0 : state.backgroundOverlay / 100
	root.setProperty('--studio-bg-overlay-alpha', String(overlayAlpha))
}

// Surfaces become translucent over a custom background. How much shows through is fixed;
// `surfaceDarkness` only tints them. Each value is mixed from the theme's computed color.
const SURFACE_PROPERTIES = [
	'--color-raised-bg',
	'--color-button-bg',
	'--surface-1',
	'--surface-1-5',
	'--surface-2',
	'--surface-2-5',
	'--surface-3',
	'--surface-4',
	'--surface-5',
] as const
const surfaceOriginals = new Map<string, string>()

// How much background shows through surfaces. Not user controlled.
const FIXED_SURFACE_ALPHA = 0.75

function applySurfaceVars() {
	if (typeof document === 'undefined') return
	const root = document.documentElement
	const rootStyle = root.style

	if (state.backgroundMode === 'default') {
		for (const prop of SURFACE_PROPERTIES) rootStyle.removeProperty(prop)
		surfaceOriginals.clear()
		return
	}

	const alpha = FIXED_SURFACE_ALPHA
	// Darken the panel before making it translucent, up to 50% black. Skipped in light theme,
	// where it would hurt contrast.
	const isLightTheme = useTheme().active === 'light'
	const darkenAlpha = isLightTheme ? 0 : (state.surfaceDarkness / 100) * 0.5
	const computed = getComputedStyle(root)
	for (const prop of SURFACE_PROPERTIES) {
		// Read the theme's value once, before overriding it.
		if (!surfaceOriginals.has(prop)) {
			rootStyle.removeProperty(prop)
			const original = computed.getPropertyValue(prop).trim()
			if (!original) continue
			surfaceOriginals.set(prop, original)
		}
		const original = surfaceOriginals.get(prop)
		if (!original) continue
		const darkened =
			darkenAlpha > 0
				? `color-mix(in srgb, ${original} ${(1 - darkenAlpha) * 100}%, black ${darkenAlpha * 100}%)`
				: original
		rootStyle.setProperty(prop, `color-mix(in srgb, ${darkened} ${alpha * 100}%, transparent)`)
	}
}

// The sidebar uses a gradient, which color-mix can't handle, so it gets its own flat tint.
function applySidebarTintVar() {
	if (typeof document === 'undefined') return
	const root = document.documentElement.style
	if (state.backgroundMode === 'default') {
		root.removeProperty('--brand-gradient-bg')
		return
	}
	const alpha = state.surfaceDarkness / 100
	// Tint toward white in light theme.
	const tint = useTheme().active === 'light' ? '255, 255, 255' : '0, 0, 0'
	root.setProperty('--brand-gradient-bg', `rgba(${tint}, ${(alpha * 0.35).toFixed(3)})`)
}

// Blur behind surfaces, scaled by `glassBlurStrength`. Table rows are left out (see studio-overrides.css).
function applyGlassBlurVar() {
	if (typeof document === 'undefined') return
	const root = document.documentElement.style
	if (state.backgroundMode === 'default' || state.glassBlurStrength <= 0) {
		root.removeProperty('--studio-glass-blur')
		return
	}
	root.setProperty('--studio-glass-blur', `blur(${state.glassBlurStrength}px)`)
}

// A custom background locks the theme to Dark and hides the picker; `themeBeforeLock` restores the
// person's theme afterwards.
let themeBeforeLock: ColorTheme | null = null

function applyThemeLock() {
	if (typeof document === 'undefined') return
	const theme = useTheme()
	document.documentElement.classList.toggle(
		'studio-theme-locked',
		state.backgroundMode !== 'default',
	)

	if (state.backgroundMode === 'default') {
		if (themeBeforeLock !== null) {
			theme.preferred = themeBeforeLock
			themeBeforeLock = null
		}
		return
	}

	// Previews (an in-progress, unsaved pick in Settings) don't matter once
	// the picker is hidden — clear it so nothing lingers.
	theme.preview = null
	if (theme.preferred !== 'dark') {
		if (themeBeforeLock === null) themeBeforeLock = theme.preferred
		theme.preferred = 'dark'
	}
}

// Popup transparency, in every background mode.
function applyModalOpacityVar() {
	if (typeof document === 'undefined') return
	document.documentElement.style.setProperty(
		'--studio-modal-opacity',
		String(state.popupOpacity / 100),
	)
}

/** Applies the saved custom window icon. The .exe's own icon only changes with a rebuild. */
export async function applyStudioWindowIcon() {
	if (!state.windowIconPath) return

	const myGeneration = ++iconApplyGeneration
	const isCurrent = () => myGeneration === iconApplyGeneration

	try {
		await getCurrentWindow().setIcon(state.windowIconPath)
	} catch (err) {
		console.error('[sylvite] failed to apply custom window icon', err)
		return
	}

	// Also update pinned shortcuts. A .png is resized into several sizes so Windows doesn't scale one image.
	if (!isCurrent()) return
	try {
		const path = state.windowIconPath
		const rawBytes = await readFile(path)
		let icoBytes: Uint8Array
		if (path.toLowerCase().endsWith('.ico')) {
			icoBytes = rawBytes
		} else {
			const sizeSet = await buildResizedIconSet(rawBytes)
			icoBytes = wrapPngSetAsIco(
				sizeSet.length > 0 ? sizeSet : [{ size: getPngPixelSize(rawBytes), bytes: rawBytes }],
			)
		}
		if (!isCurrent()) return
		await pushPinnedIcon(icoBytes, isCurrent)
	} catch (err) {
		console.error('[sylvite] failed to read custom icon for pinned shortcut', err)
	}
}

// The app's mark recolored to the accent color, drawn at runtime so it follows the current accent.
const ACCENT_ICON_VIEWBOX_SIZE = 512
const ACCENT_ICON_BACKGROUND_PATH =
	'M132 32H380A100 100 0 0 1 480 132V380A100 100 0 0 1 380 480H132A100 100 0 0 1 32 380V132A100 100 0 0 1 132 32Z'
const ACCENT_ICON_MARK_PATH =
	'M384.3 249.2L320.9 413.1L319.7 414.9L318.9 415.5L317.8 416.1L316.0 416.5L226.3 419.8L225.1 419.8L223.9 419.4L184.2 402.2L183.3 401.5L182.3 399.9L128.0 275.9L127.7 274.8L127.6 273.6L127.7 272.4L128.1 271.3L152.5 221.5L153.8 219.8L154.7 219.1L156.8 218.4L157.9 218.4L159.9 218.9L196.6 237.6L195.2 165.6L209.8 120.3L210.8 118.5L212.4 117.2L256.7 92.8L257.7 92.4L258.9 92.2L260.0 92.2L261.2 92.5L262.2 93.0L263.1 93.7L313.0 141.3L314.1 142.9L314.5 143.9L314.7 145.8L309.8 202.7L312.1 199.8L313.8 198.8L314.8 198.5L355.7 190.8L357.8 190.8L359.8 191.6L360.6 192.3L361.8 194.1L384.0 246.1L384.4 248.0ZM139.2 273.8L189.5 388.8L198.8 381.3L165.5 263.2L156.6 238.2ZM176.1 260.0L209.1 377.2L238.2 373.1L211.3 257.5L167.3 235.1ZM295.7 241.9L252.0 374.0L284.7 383.2L331.0 260.8ZM342.1 262.9L294.7 388.0L313.3 402.1L369.9 256.1ZM318.9 209.0L300.9 232.1L338.7 252.3L371.2 244.4L353.4 202.5ZM287.6 231.3L297.3 218.8L302.6 157.1L261.4 188.0L252.9 336.2L287.3 232.1ZM220.5 250.4L221.1 251.4L221.5 252.5L241.6 339.0L250.2 189.0L206.3 174.1L207.8 243.3L218.7 248.9L219.7 249.5ZM253.4 107.3L219.6 125.8L207.6 162.8L250.8 177.5ZM264.4 110.2L262.0 173.8L300.6 144.8ZM207.4 388.6L198.0 396.2L227.1 408.7L300.1 406.0L285.6 395.0L244.5 383.4Z'
// Close to the dark theme's --surface-1. A fixed color, since the taskbar can't read CSS.
const ACCENT_ICON_BG_COLOR = '#16181c'
const ACCENT_ICON_SIZE = 256

/** Draws the mark at `size`×`size` from its vector path, sharp at every size. */
async function renderAccentIconPng(accentColor: string, size: number): Promise<Uint8Array | null> {
	if (typeof document === 'undefined') return null

	const canvas = document.createElement('canvas')
	canvas.width = size
	canvas.height = size
	const ctx = canvas.getContext('2d')
	if (!ctx) return null

	ctx.save()
	ctx.scale(size / ACCENT_ICON_VIEWBOX_SIZE, size / ACCENT_ICON_VIEWBOX_SIZE)
	ctx.fillStyle = ACCENT_ICON_BG_COLOR
	ctx.fill(new Path2D(ACCENT_ICON_BACKGROUND_PATH))
	ctx.fillStyle = accentColor
	ctx.fill(new Path2D(ACCENT_ICON_MARK_PATH))
	ctx.restore()

	const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, 'image/png'))
	if (!blob) return null
	return new Uint8Array(await blob.arrayBuffer())
}

// Standard Windows icon sizes.
const PINNED_ICON_SIZES = [16, 24, 32, 48, 64, 128, 256] as const

/** Every size in `PINNED_ICON_SIZES`, for the pinned-shortcut .ico. */
async function renderAccentIconSet(
	accentColor: string,
): Promise<{ size: number; bytes: Uint8Array }[]> {
	const rendered = await Promise.all(
		PINNED_ICON_SIZES.map(async (size) => {
			const bytes = await renderAccentIconPng(accentColor, size)
			return bytes ? { size, bytes } : null
		}),
	)
	return rendered.filter((entry): entry is { size: number; bytes: Uint8Array } => entry !== null)
}

/** Resizes a PNG to `size`×`size`, center-cropped. Returns null on failure. */
async function resizePngToSize(sourceBytes: Uint8Array, size: number): Promise<Uint8Array | null> {
	if (typeof document === 'undefined') return null
	try {
		const blob = new Blob([sourceBytes], { type: 'image/png' })
		const bitmap = await createImageBitmap(blob)
		const canvas = document.createElement('canvas')
		canvas.width = size
		canvas.height = size
		const ctx = canvas.getContext('2d')
		if (!ctx) return null
		ctx.imageSmoothingEnabled = true
		ctx.imageSmoothingQuality = 'high'

		const scale = Math.max(size / bitmap.width, size / bitmap.height)
		const drawWidth = bitmap.width * scale
		const drawHeight = bitmap.height * scale
		ctx.drawImage(bitmap, (size - drawWidth) / 2, (size - drawHeight) / 2, drawWidth, drawHeight)
		bitmap.close()

		const outBlob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, 'image/png'))
		if (!outBlob) return null
		return new Uint8Array(await outBlob.arrayBuffer())
	} catch (err) {
		console.error(`[sylvite] failed to resize custom icon to ${size}px`, err)
		return null
	}
}

/** `PINNED_ICON_SIZES` from a custom PNG. Empty means fall back to one native-size entry. */
async function buildResizedIconSet(
	sourceBytes: Uint8Array,
): Promise<{ size: number; bytes: Uint8Array }[]> {
	const rendered = await Promise.all(
		PINNED_ICON_SIZES.map(async (size) => {
			const bytes = await resizePngToSize(sourceBytes, size)
			return bytes ? { size, bytes } : null
		}),
	)
	return rendered.filter((entry): entry is { size: number; bytes: Uint8Array } => entry !== null)
}

// The color of the shipped app icon.
const DEFAULT_ICON_COLOR = DEFAULT_ACCENT_COLOR

// Whether this session ever changed the window icon, so turning tinting off can restore it.
let hasAppliedGeneratedIcon = false

/** Bumped by each icon update, so an older call that resumes late stops instead of applying a stale icon. */
let iconApplyGeneration = 0

/** Updates taskbar and Start menu shortcuts to `icoBytes` (Windows only, best effort). */
async function pushPinnedIcon(icoBytes: Uint8Array, isCurrent: () => boolean) {
	if (!isCurrent()) return
	try {
		const summary = await invoke<string>('plugin:studio|studio_apply_pinned_icon', {
			bytes: Array.from(icoBytes),
		})
		console.log('[sylvite] pinned icon apply:', summary)
	} catch (err) {
		console.error('[sylvite] failed to apply pinned shortcut icon', err)
	}
}

export async function applyAccentIconTint() {
	if (state.windowIconPath) return

	const shouldTint = Boolean(state.accentColor) && state.tintDefaultIconWithAccent
	if (!shouldTint && !hasAppliedGeneratedIcon) return

	const myGeneration = ++iconApplyGeneration
	const isCurrent = () => myGeneration === iconApplyGeneration

	try {
		const color = shouldTint ? (state.accentColor as string) : DEFAULT_ICON_COLOR
		const bytes = await renderAccentIconPng(color, ACCENT_ICON_SIZE)
		if (!bytes || !isCurrent()) return
		const path = await invoke<string>('plugin:studio|studio_set_generated_app_icon', {
			bytes: Array.from(bytes),
		})
		if (!isCurrent()) return
		await getCurrentWindow().setIcon(path)
		hasAppliedGeneratedIcon = true

		if (!isCurrent()) return
		const iconSet = await renderAccentIconSet(color)
		if (!isCurrent()) return
		await pushPinnedIcon(wrapPngSetAsIco(iconSet), isCurrent)
	} catch (err) {
		console.error('[sylvite] failed to apply accent-tinted app icon', err)
	}
}

/** Debounce for the accent watcher, since each icon update renders, saves and scans shortcuts. */
function debounce<Args extends unknown[]>(
	fn: (...args: Args) => void,
	waitMs: number,
): (...args: Args) => void {
	let timeout: ReturnType<typeof setTimeout> | undefined
	return (...args: Args) => {
		if (timeout) clearTimeout(timeout)
		timeout = setTimeout(() => fn(...args), waitMs)
	}
}

/** A PNG's width from its IHDR chunk, or 256 if it can't be read. */
function getPngPixelSize(pngBytes: Uint8Array): number {
	if (pngBytes.length < 24) return 256
	const view = new DataView(pngBytes.buffer, pngBytes.byteOffset, pngBytes.byteLength)
	const width = view.getUint32(16, false)
	const height = view.getUint32(20, false)
	const size = Math.max(width, height)
	return size > 0 && size <= 256 ? size : 256
}

function wrapPngSetAsIco(entries: { size: number; bytes: Uint8Array }[]): Uint8Array {
	const HEADER_SIZE = 6
	const ENTRY_SIZE = 16
	const dirSize = HEADER_SIZE + ENTRY_SIZE * entries.length
	const totalSize = dirSize + entries.reduce((sum, entry) => sum + entry.bytes.length, 0)

	const ico = new Uint8Array(totalSize)
	const view = new DataView(ico.buffer)

	// ICONDIR: reserved(2)=0, type(2)=1 (icon), count(2)=entries.length
	view.setUint16(0, 0, true)
	view.setUint16(2, 1, true)
	view.setUint16(4, entries.length, true)

	let dataOffset = dirSize
	entries.forEach((entry, i) => {
		const entryOffset = HEADER_SIZE + i * ENTRY_SIZE
		// width/height: the ICO format encodes 256px as 0, not 256, since
		// each is a single byte and 256 doesn't fit.
		const sizeByte = entry.size >= 256 ? 0 : entry.size
		ico[entryOffset] = sizeByte // width
		ico[entryOffset + 1] = sizeByte // height
		ico[entryOffset + 2] = 0 // color count (0 = no palette, true color)
		ico[entryOffset + 3] = 0 // reserved
		view.setUint16(entryOffset + 4, 1, true) // color planes
		view.setUint16(entryOffset + 6, 32, true) // bits per pixel
		view.setUint32(entryOffset + 8, entry.bytes.length, true) // size of image data
		view.setUint32(entryOffset + 12, dataOffset, true) // offset of image data

		ico.set(entry.bytes, dataOffset)
		dataOffset += entry.bytes.length
	})

	return ico
}

// Sylvite addition: rotating background images.

function applyNewBackgroundPool(destPaths: string[]) {
	state.backgroundImagePaths = destPaths
	state.backgroundImagePath = destPaths[0] ?? null
	state.backgroundLastRotatedAt = Date.now()
	if (destPaths.length > 0) state.backgroundMode = 'image'
}

/** Copies picked files into the config dir (inside the asset scope) and makes them the background pool. */
export async function setStudioBackgroundImages(sourcePaths: string[]) {
	const destPaths = await invoke<string[]>('plugin:studio|studio_set_background_images', {
		sourcePaths,
	})
	applyNewBackgroundPool(destPaths)
}

/** Same idea as `setStudioBackgroundImages`, but for every image file found
 * directly inside a picked folder (not recursive). */
export async function setStudioBackgroundFolder(folderPath: string) {
	const destPaths = await invoke<string[]>('plugin:studio|studio_set_background_folder', {
		folderPath,
	})
	applyNewBackgroundPool(destPaths)
}

// Sylvite addition: a separate pool and folder for background videos.

function applyNewVideoPool(destPaths: string[]) {
	state.backgroundVideoPaths = destPaths
	state.backgroundVideoPath = destPaths[0] ?? null
	state.backgroundLastRotatedAt = Date.now()
	if (destPaths.length > 0) state.backgroundMode = 'video'
}

/** Copies one or more picked video files into the app's config dir and
 * replaces the background video pool with them. */
export async function setStudioBackgroundVideos(sourcePaths: string[]) {
	const destPaths = await invoke<string[]>('plugin:studio|studio_set_background_videos', {
		sourcePaths,
	})
	applyNewVideoPool(destPaths)
}

/** Every video directly inside a picked folder. */
export async function setStudioBackgroundVideoFolder(folderPath: string) {
	const destPaths = await invoke<string[]>('plugin:studio|studio_set_background_video_folder', {
		folderPath,
	})
	applyNewVideoPool(destPaths)
}

/** Whichever pool is actually live right now, based on `backgroundMode` —
 * lets rotation logic below stay written once instead of twice. */
function activePoolPaths(): string[] {
	return state.backgroundMode === 'video' ? state.backgroundVideoPaths : state.backgroundImagePaths
}

function activePoolCurrent(): string | null {
	return state.backgroundMode === 'video' ? state.backgroundVideoPath : state.backgroundImagePath
}

function setActivePoolCurrent(path: string) {
	if (state.backgroundMode === 'video') {
		state.backgroundVideoPath = path
	} else {
		state.backgroundImagePath = path
	}
}

const ROTATION_INTERVAL_MS: Record<StudioBackgroundRotationInterval, number> = {
	session: Number.POSITIVE_INFINITY,
	'5m': 5 * 60_000,
	'15m': 15 * 60_000,
	'30m': 30 * 60_000,
	'1h': 60 * 60_000,
	'6h': 6 * 60 * 60_000,
	'1d': 24 * 60 * 60_000,
}

/** Moves to the next image or video in the active pool. */
function rotateBackgroundImage() {
	const pool = activePoolPaths()
	if (pool.length <= 1) return

	const current: string | null = activePoolCurrent()

	if (state.backgroundRotationMode === 'random') {
		let next = Math.floor(Math.random() * pool.length)
		// Avoid visibly "rotating" to the exact same image again when there's
		// more than one to actually pick from.
		if (pool[next] === current) {
			next = (next + 1) % pool.length
		}
		setActivePoolCurrent(pool[next])
	} else {
		const currentIndex = current === null ? -1 : pool.indexOf(current)
		setActivePoolCurrent(pool[(currentIndex + 1) % pool.length])
	}

	state.backgroundLastRotatedAt = Date.now()
}

/** Rotates once if a timed interval is due. Checked every 30s against `backgroundLastRotatedAt`. */
function maybeRotateOnSchedule() {
	// Videos rotate when they end (see advanceVideoOnEnded()).
	if (state.backgroundMode !== 'image') return
	if (state.backgroundImagePaths.length <= 1) return
	if (state.backgroundRotationInterval === 'session') return

	const intervalMs = ROTATION_INTERVAL_MS[state.backgroundRotationInterval]
	if (Date.now() - state.backgroundLastRotatedAt >= intervalMs) {
		rotateBackgroundImage()
	}
}

let rotationSchedulerStarted = false
function startBackgroundRotationScheduler() {
	if (rotationSchedulerStarted || typeof window === 'undefined') return
	rotationSchedulerStarted = true
	setInterval(maybeRotateOnSchedule, 30_000)
}

/** Rotates once per launch when rotation is set to `'session'`. Called from main.js. */
export function initializeStudioBackgroundRotation() {
	startBackgroundRotationScheduler()
	if (state.backgroundRotationInterval !== 'session') return
	if (state.backgroundMode !== 'image') return
	if (state.backgroundImagePaths.length <= 1) return
	rotateBackgroundImage()
}

/** The next background video, called when the current one ends. */
export function advanceVideoOnEnded() {
	if (state.backgroundMode !== 'video') return
	if (state.backgroundVideoPaths.length <= 1) return
	rotateBackgroundImage()
}

/** Copies `sourcePath` into the config dir and uses it as the window and title bar icon. */
export async function setStudioWindowIcon(path: string | null) {
	if (path) {
		const destPath = await invoke<string>('plugin:studio|studio_set_app_icon', {
			sourcePath: path,
		})
		state.windowIconPath = destPath
		await applyStudioWindowIcon()
	} else {
		state.windowIconPath = null
	}
}

/** Copies `path` into the config dir as the startup background. `null` resets to the default. */
export async function setStudioSplashBackground(path: string | null) {
	if (path) {
		const destPath = await invoke<string>('plugin:studio|studio_set_splash_background', {
			sourcePath: path,
		})
		state.splashBackgroundPath = destPath
	} else {
		state.splashBackgroundPath = null
	}
}

/** Applies all appearance settings. Watchers below keep them in sync. */
export function applyStudioAppearance() {
	applyThemeLock()
	applyAccentVars()
	applyBackgroundVars()
	applyOverlayVar()
	applyModalOpacityVar()
	applySurfaceVars()
	applySidebarTintVar()
	applyGlassBlurVar()
}

// Narrow watchers, so a slider doesn't redo every effect (that caused frame drops).
watch([() => state.accentColor, () => state.preserveUpdateGreen], applyAccentVars)
watch(() => state.backgroundMode, applyThemeLock, { immediate: true })
watch(
	[
		() => state.backgroundMode,
		() => state.backgroundImagePath,
		() => state.backgroundVideoPath,
		() => state.gradientFrom,
		() => state.gradientTo,
		() => state.gradientAngle,
	],
	applyBackgroundVars,
)
watch([() => state.backgroundMode, () => state.backgroundOverlay], applyOverlayVar)
watch(() => state.popupOpacity, applyModalOpacityVar)
watch([() => state.backgroundMode, () => state.surfaceDarkness], applySurfaceVars)
watch([() => state.backgroundMode, () => state.surfaceDarkness], applySidebarTintVar)
watch([() => state.backgroundMode, () => state.glassBlurStrength], applyGlassBlurVar)
watch(
	[() => state.accentColor, () => state.windowIconPath, () => state.tintDefaultIconWithAccent],
	debounce(applyAccentIconTint, 200),
)
// Sylvite addition: recompute surfaces when the theme changes, since their original colors are cached.
watch(
	() => useTheme().active,
	() => {
		surfaceOriginals.clear()
		applyStudioAppearance()
	},
)
watch(state, schedulePersist, { deep: true })

export function useStudioAppearance() {
	return state
}

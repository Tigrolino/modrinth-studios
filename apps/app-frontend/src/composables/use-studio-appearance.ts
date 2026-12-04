// Modrinth Studios addition: custom accent color / background / surface
// darkness / app icon. New file — everything here is additive and layered on
// top of the app via CSS custom properties + a small !important override
// stylesheet (src/assets/styles/studio-overrides.css), so nothing in the
// shared @modrinth/ui / packages/assets theme files needs to change.
//
// Preferences are stored in localStorage (per-machine, which is fine here —
// each friend running their own copy of the app can pick their own look).
import { convertFileSrc, invoke } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { readFile } from '@tauri-apps/plugin-fs'
import { reactive, watch } from 'vue'

import { type ColorTheme, useTheme } from './use-theme'

const STORAGE_KEY = 'studio-appearance-v1'

export type StudioBackgroundMode = 'default' | 'image' | 'gradient' | 'video'

/** How the next image in `backgroundImagePaths` is picked once one is due. */
export type StudioBackgroundRotationMode = 'loop' | 'random'

/**
 * How often the background image changes when more than one is set.
 * `'session'` changes it once per app launch rather than on a timer — see
 * `maybeRotateOnSessionStart()`.
 */
export type StudioBackgroundRotationInterval = 'session' | '5m' | '15m' | '30m' | '1h' | '6h' | '1d'

export interface StudioAppearanceState {
	accentColor: string | null
	backgroundMode: StudioBackgroundMode
	/** The single image currently shown. Always one of `backgroundImagePaths`
	 * (or `null` if that list is empty) — kept as its own field, rather than
	 * just an index, so applyBackgroundVars() and its watcher don't need to
	 * know anything about rotation at all; they just render whatever this
	 * says, same as before multiple images existed. */
	backgroundImagePath: string | null
	/** Every image available to rotate through, in a fixed order (used as-is
	 * for `'loop'` mode). A single picked file still populates this with one
	 * entry. Absolute paths under $APPCONFIG/studio/backgrounds, set by
	 * studio_set_background_images / studio_set_background_folder. */
	backgroundImagePaths: string[]
	/** Same idea as `backgroundImagePath`/`backgroundImagePaths`, but for
	 * video — the two pools are entirely separate (a picked video never
	 * shows up in the image pool or vice versa), but share the same rotation
	 * mode/interval/last-rotated-at fields below, since only one of the two
	 * pools is ever actually active at once (whichever `backgroundMode` is
	 * currently set to). */
	backgroundVideoPath: string | null
	backgroundVideoPaths: string[]
	backgroundRotationMode: StudioBackgroundRotationMode
	backgroundRotationInterval: StudioBackgroundRotationInterval
	/** Unix ms of the last rotation (or when the pool was set). Persisted so
	 * a long interval like "once per day" is judged against real elapsed
	 * time, including while the app was closed — not reset every launch. */
	backgroundLastRotatedAt: number
	gradientFrom: string
	gradientTo: string
	gradientAngle: number
	/** 0-100: darkens/tints the image or gradient itself toward the app's normal background, for readability */
	backgroundOverlay: number
	/** 0-100: darkens panels/cards/sidebar (NOT modals/popups — see
	 * `popupOpacity`) toward black, only while a custom background is active.
	 * Transparency for these surfaces is a fixed constant (FIXED_SURFACE_ALPHA
	 * below), not user controlled — this only ever affects how dark they are
	 * tinted, never how much background shows through them. */
	surfaceDarkness: number
	/** 0-100: how opaque popups/modals are. Unlike `surfaceDarkness`, this
	 * always applies, in every background mode — a popup can be made
	 * translucent purely as a look, independent of whether a custom
	 * background exists to show through it. */
	popupOpacity: number
	/** 0-20: `backdrop-filter: blur()` radius in px applied to surfaces while a
	 * custom background is active (see `applyGlassBlurVar()`) — 0 turns the
	 * blur off entirely (a plain translucent look, no frosted-glass effect)
	 * without needing a separate on/off toggle. Only matters in non-default
	 * background modes, same as `surfaceDarkness`. */
	glassBlurStrength: number
	windowIconPath: string | null
	/** When true, don't recolor --color-green to the accent color — keeps
	 * update buttons, the Beta tag, and other "success"-styled elements
	 * their original green regardless of accent color. */
	preserveUpdateGreen: boolean
	/** Absolute path (under $APPCONFIG/studio) to a custom startup/splash
	 * screen background image, replacing the default cube artwork. `null`
	 * means use the default. */
	splashBackgroundPath: string | null
	/** When true (the default), the running window/taskbar icon is recolored
	 * to match the accent color whenever one is active and no fully custom
	 * icon has been picked — see `applyAccentIconTint()`. Surfaced as a
	 * toggle in Settings only once that situation actually applies. */
	tintDefaultIconWithAccent: boolean
	/** Modrinth Studios addition: when true, the instance detail page's
	 * header shows how much disk space that instance uses next to its total
	 * playtime — see `StorageSettings.vue` (where this toggle lives) and
	 * `use-studio-instance-storage.ts` (the actual size computation). Off by
	 * default since the underlying measurement is a full recursive folder
	 * walk on the Rust side — cheap for one instance, but no reason to pay it
	 * for people who never look at it. */
	showInstanceStorageUsage: boolean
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
		console.error('[modrinth-studios] failed to load appearance prefs', err)
		return { ...defaults }
	}
}

const state = reactive<StudioAppearanceState>(load())

// The full state gets JSON.stringify'd + written to localStorage on every
// change. That's cheap on its own, but a slider fires many updates a second
// while being dragged, so persisting on every single tick was previously
// enough to visibly tank frame rate. Debounce it — the CSS side effects
// below still apply instantly, only the disk write is delayed.
let persistTimeout: ReturnType<typeof setTimeout> | null = null
function schedulePersist() {
	if (persistTimeout) clearTimeout(persistTimeout)
	persistTimeout = setTimeout(() => {
		persistTimeout = null
		try {
			localStorage.setItem(STORAGE_KEY, JSON.stringify(state))
		} catch (err) {
			console.error('[modrinth-studios] failed to save appearance prefs', err)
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

// WCAG relative luminance, used to pick readable text for whatever sits on
// top of a solid accent-colored background (see --color-accent-contrast
// below) — this is the actual bug behind "light theme is unreadable with a
// custom accent color". Light theme's own `--color-button-text-selected`
// (Settings' left nav active item, dropdown selections, etc.) is defined as
// `var(--color-accent-contrast)` painted on a SOLID `var(--color-brand)`
// background. We override --color-brand to the user's flat accent hex, but
// were never touching --color-accent-contrast to match — so light theme kept
// using its own fixed white text (`--color-accent-contrast: #ffffff` in
// light-properties), which reads fine against the *original* green but can
// disappear against whatever arbitrary color the user actually picked.
// (Dark theme doesn't have this problem: its equivalent pairing is
// brand-colored *text* on a translucent brand-highlight background, so both
// sides always move together automatically whenever --color-brand changes —
// which is exactly why only light theme was ever reported as broken.)
function pickContrastColor(hex: string): string {
	const [r, g, b] = hexToRgb(hex)
	const [rl, gl, bl] = [r, g, b].map((c) => {
		const s = c / 255
		return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4
	})
	const luminance = 0.2126 * rl + 0.7152 * gl + 0.0722 * bl
	return luminance > 0.45 ? '#000000' : '#ffffff'
}

// Deliberately NOT included here: --color-button-bg-selected. In the stock
// theme it's defined as `var(--color-brand-highlight)` (or `var(--color-brand)`
// in the light theme) — a reference, not its own value — so it already picks
// up our accent color for free via normal CSS cascading. Overriding it
// directly to the flat accent color used to make it identical to the icon
// color drawn on top of it, which is what turned "selected" icon buttons
// into solid blobs with an invisible icon.
// --color-button-text-selected and --studio-accent-safe-text are included
// here for the same reason: stock dark theme's `--color-button-text-selected`
// is `var(--color-brand)` — colored text — sitting on `--color-brand-highlight`,
// a translucent *tint* of that same color over an otherwise dark panel. That
// reads fine for any normal accent (colored text against a dark panel is
// readable regardless of the color), but breaks down once the accent itself
// is dark enough to read as text — the Settings nav's selected item, the
// Beta badge, and the Combobox dropdown's selected item (`studio-overrides.css`)
// all do exactly this. Rather than replace "colored text" outright (which
// would lose the nice accent-tinted look for every normal color, not just
// the broken ones), applyAccentVars() below only overrides these when the
// accent is dark enough that its own contrast color came out white — i.e.
// only in the case that was actually broken — and leaves them alone
// (removeProperty, falling back to stock `var(--color-brand)`) otherwise.
const ACCENT_PROPERTIES = [
	'--color-brand',
	'--color-brand-highlight',
	'--color-brand-shadow',
	'--loading-bar-gradient',
	'--color-accent-contrast',
	'--color-button-text-selected',
	'--studio-accent-safe-text',
] as const

// A lot of upstream UI (the home page's quick-play buttons, the "Beta" tag,
// server ping indicators, update buttons, etc.) is styled with a literal
// "green" color rather than the semantic "brand" one — historically they
// were the same color, so nothing distinguished them. Overriding brand alone
// leaves large chunks of the UI stuck on the original green, which is the
// "accent color shows but not everywhere" issue; overriding green too makes
// the accent consistent everywhere, at the cost of also recoloring a few
// things that are semantically "positive/success"/"update available" rather
// than "brand". Kept as a separate list (instead of folded into
// ACCENT_PROPERTIES) so `preserveUpdateGreen` can opt out of just this part.
const GREEN_ACCENT_PROPERTIES = ['--color-green', '--color-green-highlight'] as const

function applyAccentVars() {
	if (typeof document === 'undefined') return
	const root = document.documentElement.style

	if (state.accentColor) {
		root.setProperty('--color-brand', state.accentColor)
		root.setProperty('--color-brand-highlight', hexToRgba(state.accentColor, 0.25))
		root.setProperty('--color-brand-shadow', hexToRgba(state.accentColor, 0.7))
		root.setProperty(
			'--loading-bar-gradient',
			`linear-gradient(to right, ${state.accentColor} 0%, ${state.accentColor} 100%)`,
		)
		const contrastColor = pickContrastColor(state.accentColor)
		root.setProperty('--color-accent-contrast', contrastColor)
		// Only the "accent is dark, so white was picked" case is the one
		// that's actually broken for these two (see the comment on
		// ACCENT_PROPERTIES above) — leave them referencing the accent color
		// directly otherwise, so a normal/bright accent keeps its own color
		// as text here instead of always going flat white or black.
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
			root.setProperty('--color-green', state.accentColor)
			root.setProperty('--color-green-highlight', hexToRgba(state.accentColor, 0.25))
		}
		// Bridge var for SplashScreen.vue only. The splash forces a `.dark`
		// class on its own root (so it looks the same regardless of the
		// user's light/dark theme setting), and variables.scss's `.dark`
		// theme block redeclares --color-brand (back to plain green) on
		// that same element. A CSS custom property declared directly on an
		// element always wins over whatever was inherited from an ancestor
		// (like the accent override set on <html> here), no matter how much
		// more specific the ancestor's own rule was — so the splash was
		// stuck on default green even with a custom accent set. This name
		// isn't referenced anywhere in the `.dark`/`.light`/theme blocks, so
		// it survives that reset; SplashScreen.vue reads it back with a
		// `.splash-screen.dark { --color-brand: var(--studio-brand-override, ...) }`
		// override of its own that's specific enough to beat the theme
		// block's plain `.dark` selector.
		root.setProperty('--studio-brand-override', state.accentColor)
	} else {
		for (const prop of ACCENT_PROPERTIES) root.removeProperty(prop)
		for (const prop of GREEN_ACCENT_PROPERTIES) root.removeProperty(prop)
		root.removeProperty('--studio-brand-override')
	}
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
		// There's no way to play a video through a CSS `background-image` — the
		// actual pixels come from a real `<video>` element (StudioVideoBackground.vue)
		// fixed behind the whole app. This just clears any leftover image/gradient
		// and makes `.app-contents`'s own background transparent (via
		// --studio-app-bg-color, consumed in studio-overrides.css) so that video
		// shows through it. The "Darken/tint strength" overlay gradient
		// (applyOverlayVar() below) still paints on top of `.app-contents`
		// regardless of what's behind it, so that slider keeps working unmodified
		// for video too.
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

// Surface transparency: when a custom background is active, let it show
// through virtually every panel/button/input surface in the app, not just
// the modal background. This used to be tied to a user-facing "modal
// opacity"/"background transparency" slider, but that meant the one control
// simultaneously changed both how dark surfaces looked *and* how much of the
// background image was revealed through them — dragging what looked like a
// "darkness" slider could visibly brighten the screen if the image itself
// was bright, since less-opaque panels just let more of it through. Split
// that apart: how much background shows through every surface is now a
// fixed constant (FIXED_SURFACE_ALPHA), and `surfaceDarkness` only ever
// controls how dark the surface's own color is tinted before that fixed
// transparency applies — a real "darkness" knob with no side effect on how
// much of the image bleeds through.
//
// This works by reading each surface variable's current *computed* (theme)
// color once per application and re-setting it as a color-mix() of that same
// color — never as `var(--x)` referencing itself, which CSS treats as
// invalid.
//
// This used to be limited to --color-raised-bg only. --color-button-bg and
// the base --surface-1..5 scale are used directly by things like WorldItem's
// `bg-bg-raised`, InputFrame's `bg-surface-4`, and the zebra-striped rows in
// ContentCardTable — the shared mod/resource-pack/shader/datapack list used
// across a huge number of pages, via `bg-surface-1.5`/`bg-surface-2`/
// `bg-surface-2.5`. Note that only the *transparency* here is applied
// broadly like this; the accompanying `backdrop-filter: blur()` (see
// applyGlassBlurVar()/studio-overrides.css) is deliberately NOT applied to
// all of these — blurring every row of a long list at once overwhelmed the
// webview's compositor (see the comment on applyGlassBlurVar for why).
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

// How much background shows through every panel/button/card/modal while a
// custom background is active. Deliberately NOT user-controlled (see the
// comment above SURFACE_PROPERTIES) — 0.75 is subtle enough that surfaces
// still read clearly as their own panels rather than a pane of glass, while
// still letting the custom background meaningfully show through.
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
	// Blend the darken amount into the panel's own base color before making
	// it translucent, so raising "surface darkness" directly improves
	// contrast on every glass panel, not just the parts of the image visible
	// in the gaps between them. Capped at 50% black so a maxed-out slider
	// still leaves the surface's own hue recognizable rather than going flat
	// black.
	//
	// This entire darken step is skipped in light theme. It was written
	// assuming a dark theme, where panels start dark and white text needs
	// them to stay dark enough for contrast — pushing them further toward
	// black only helps. Light theme is the opposite: panels start light and
	// TEXT ITSELF is dark, so forcibly mixing panels toward black actively
	// destroys contrast instead of helping it — that's the "light theme is
	// unreadable with a custom background" bug. Light theme still gets the
	// fixed transparency below (so the custom background shows through), it
	// just isn't additionally darkened first.
	const isLightTheme = useTheme().active === 'light'
	const darkenAlpha = isLightTheme ? 0 : (state.surfaceDarkness / 100) * 0.5
	const computed = getComputedStyle(root)
	for (const prop of SURFACE_PROPERTIES) {
		// Capture the theme's real value once (before we override it) so
		// switching theme/accent doesn't get "stuck" reading our own override
		// back as the original.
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

// The right sidebar's actual visible background is --brand-gradient-bg, not
// any of the --color-* surface tokens above — easy to miss since it's a
// literal `linear-gradient(...)` value, not a plain color, so it can't go
// through the generic color-mix() approach (color-mix needs two <color>
// values, not a gradient). This is a separate, dedicated override for that
// one variable: a flat dark tint whose strength follows the same slider,
// replacing the theme's subtle built-in gradient while a custom background
// is active so the sidebar is actually see-through instead of unaffected.
function applySidebarTintVar() {
	if (typeof document === 'undefined') return
	const root = document.documentElement.style
	if (state.backgroundMode === 'default') {
		root.removeProperty('--brand-gradient-bg')
		return
	}
	const alpha = state.surfaceDarkness / 100
	// Same theme-awareness as applySurfaceVars() above: tinting toward black
	// is a dark-theme assumption. In light theme, tint toward white instead
	// so the sidebar stays legible with light theme's dark text.
	const tint = useTheme().active === 'light' ? '255, 255, 255' : '0, 0, 0'
	root.setProperty('--brand-gradient-bg', `rgba(${tint}, ${(alpha * 0.35).toFixed(3)})`)
}

// Library instance cards without custom cover art fall back to a solid,
// procedurally hash-tinted placeholder background (Avatar's `tintBy`, via
// --color-button-bg), and the card panel itself is `bg-surface-3` (i.e.
// --surface-3). Both are now covered automatically by the broadened
// SURFACE_PROPERTIES above — CSS custom properties resolve `var(...)`
// recursively, so Avatar's own `color-mix(in oklch, var(--color-button-bg)
// ..., ...)` picks up our translucent override for free. No dedicated code
// needed here any more (there used to be a --studio-card-alpha special case
// before SURFACE_PROPERTIES was broadened to include --color-button-bg).

// Plain color-mix() transparency alone reads as "washed out" rather than
// "see-through" on small/detailed surfaces, because the background image's
// full sharp detail shows straight through with nothing to visually
// separate foreground content from it — exactly what the app's own modals
// avoid by blurring what's behind them (NewModal.vue's
// `.modal-overlay { backdrop-filter: blur(5px) }`).
//
// This var is consumed in studio-overrides.css on most of the surfaces
// above directly — but deliberately NOT on --surface-1/1-5/2/2-5, the
// zebra-striped row backgrounds ContentCardTable uses for its mod/
// resource-pack/shader/datapack list. That list can run to hundreds of
// rows, and blurring every one of them at once overwhelmed the webview's
// compositor (corrupted color blocks, heavy flashing while scrolling) — a
// single shared wrapper blurred once instead of per-row was also tried and
// looked worse in practice. Those rows still get the plain color-mix()
// transparency from SURFACE_PROPERTIES, just with no blur layer. Everything
// else here is normally a much smaller, bounded set of elements on screen
// at once and keeps its blur.
//
// Scaled by `glassBlurStrength` (0-20px, user-adjustable — see the Slider in
// StudioAppearanceSettings.vue) and watched narrowly on just that +
// backgroundMode, same pattern as applyModalOpacityVar()/popupOpacity below.
// This is NOT the FPS-drop-while-dragging bug from the comment on
// applyStudioAppearance() below — that came from one combined watcher
// re-running *every* apply function (including the expensive
// background-image re-decode) on every tick of an unrelated slider.
// applyGlassBlurVar() itself only ever sets this one CSS custom property, so
// it's just as cheap to scrub on every tick as applyModalOpacityVar() already
// is.
function applyGlassBlurVar() {
	if (typeof document === 'undefined') return
	const root = document.documentElement.style
	if (state.backgroundMode === 'default' || state.glassBlurStrength <= 0) {
		root.removeProperty('--studio-glass-blur')
		return
	}
	root.setProperty('--studio-glass-blur', `blur(${state.glassBlurStrength}px)`)
}

// Modrinth Studios addition: light/oled/retro were never actually going to
// work well with a custom background — the surface-darkening/tint logic
// above is fundamentally a dark-theme thing, and beyond that, Modrinth's own
// light theme uses solid (not translucent) selected-state backgrounds, so it
// doesn't compose with "see-through surfaces" at all. Rather than keep
// patching individual color mismatches one screenshot at a time, custom
// background mode now just locks the color theme to Dark outright — the one
// theme every other studio effect here was actually designed against — and
// hides the theme picker in Settings (see the `studio-theme-locked` class
// this toggles, consumed in studio-overrides.css) so there's nothing left to
// pick that would break it.
//
// `themeBeforeLock` remembers whatever the user's *real* theme choice was so
// switching back to the default background restores it, instead of leaving
// them stuck on Dark forever.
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

// Popups/modals (e.g. this very Settings window) get their own transparency
// slider, independent of `surfaceDarkness`/FIXED_SURFACE_ALPHA above, and —
// unlike those — it's not limited to when a custom background is active:
// making popups translucent is a reasonable look on its own, so this applies
// in every mode.
function applyModalOpacityVar() {
	if (typeof document === 'undefined') return
	document.documentElement.style.setProperty(
		'--studio-modal-opacity',
		String(state.popupOpacity / 100),
	)
}

/** Re-applies the saved custom window icon. Call once on app startup, and
 * again whenever the user picks a new one. This only changes the *running*
 * window/taskbar icon — the .exe's own embedded icon (what Explorer shows
 * before the app is even open) can only be changed by rebuilding the app
 * with new files under apps/app/icons/. */
export async function applyStudioWindowIcon() {
	if (!state.windowIconPath) return

	const myGeneration = ++iconApplyGeneration
	const isCurrent = () => myGeneration === iconApplyGeneration

	try {
		await getCurrentWindow().setIcon(state.windowIconPath)
	} catch (err) {
		console.error('[modrinth-studios] failed to apply custom window icon', err)
		return
	}

	// Modrinth Studios addition: push the same custom icon out to any pinned
	// shortcut too — see pushPinnedIcon()'s doc comment. The picker only
	// allows .png/.ico (StudioAppearanceSettings.vue), so there's no other
	// format to handle here. An already-.ico file is passed straight
	// through unwrapped — it may well already be multi-resolution itself,
	// which is strictly as good as or better than anything built here. A
	// .png gets resampled into the same multi-resolution set as the
	// generated accent icon (buildResizedIconSet()) rather than wrapped as a
	// single entry at its native size — a single entry has Windows scaling
	// that one image for every icon slot it needs, which looks pixelated
	// when upscaled or soft when downscaled; this is the exact "low res"
	// complaint the accent icon had before it got the same treatment.
	if (!isCurrent()) return
	try {
		const path = state.windowIconPath
		const rawBytes = await readFile(path)
		let icoBytes: Uint8Array
		if (path.toLowerCase().endsWith('.ico')) {
			icoBytes = rawBytes
		} else {
			const sizeSet = await buildResizedIconSet(rawBytes)
			// Falls back to a single native-size entry only if resizing
			// somehow produced nothing at all — still better than no pinned
			// icon whatsoever.
			icoBytes = wrapPngSetAsIco(
				sizeSet.length > 0 ? sizeSet : [{ size: getPngPixelSize(rawBytes), bytes: rawBytes }],
			)
		}
		if (!isCurrent()) return
		await pushPinnedIcon(icoBytes, isCurrent)
	} catch (err) {
		console.error('[modrinth-studios] failed to read custom icon for pinned shortcut', err)
	}
}

// Modrinth Studios addition: recolors the app's own mark — the same path
// data as StudioMark.vue — to the current accent color, for people who like
// a custom accent but haven't picked a fully custom window icon of their
// own. Rendered at runtime with Canvas rather than shipped as a second
// static asset, so it always tracks whatever accent color is active,
// including one picked mid-session.
const ACCENT_ICON_VIEWBOX_SIZE = 512
const ACCENT_ICON_BACKGROUND_PATH =
	'M139.8 116.8L146.4 110.2L152.5 104.1L158.3 98.3L163.8 93.0L168.9 88.0L173.8 83.3L178.5 79.1L182.9 75.1L187.1 71.5L191.2 68.2L195.2 65.2L199.0 62.5L202.8 60.1L206.6 57.9L210.3 56.0L214.0 54.3L219.1 52.4L224.2 50.7L229.3 49.3L234.6 48.1L239.9 47.2L245.2 46.5L250.6 46.1L256.0 46.0L261.3 46.1L266.7 46.5L272.0 47.2L277.3 48.1L282.6 49.3L287.7 50.7L292.9 52.4L297.9 54.3L301.6 56.0L305.4 57.9L309.1 60.1L312.9 62.5L316.7 65.2L320.7 68.2L324.8 71.5L329.0 75.1L333.4 79.1L338.1 83.3L343.0 88.0L348.1 93.0L353.6 98.3L359.4 104.1L365.6 110.2L372.1 116.8L395.1 139.8L401.7 146.4L407.8 152.5L413.6 158.3L419.0 163.8L423.9 168.9L428.6 173.8L432.8 178.5L436.8 182.9L440.4 187.1L443.7 191.2L446.7 195.2L449.4 199.0L451.8 202.8L454.0 206.6L455.9 210.3L457.6 214.0L459.5 219.1L461.2 224.2L462.7 229.3L463.8 234.6L464.8 239.9L465.4 245.2L465.8 250.6L465.9 256.0L465.8 261.3L465.4 266.7L464.8 272.0L463.8 277.3L462.7 282.6L461.2 287.7L459.5 292.9L457.6 297.9L455.9 301.6L454.0 305.4L451.8 309.1L449.4 312.9L446.7 316.7L443.7 320.7L440.4 324.8L436.8 329.0L432.8 333.4L428.6 338.1L423.9 343.0L419.0 348.1L413.6 353.6L407.8 359.4L401.7 365.6L395.1 372.1L372.1 395.1L365.6 401.7L359.4 407.8L353.6 413.6L348.1 419.0L343.0 423.9L338.1 428.6L333.4 432.8L329.0 436.8L324.8 440.4L320.7 443.7L316.7 446.7L312.9 449.4L309.1 451.8L305.4 454.0L301.6 455.9L297.9 457.6L292.9 459.5L287.7 461.2L282.6 462.7L277.3 463.8L272.0 464.8L266.7 465.4L261.3 465.8L256.0 465.9L250.6 465.8L245.2 465.4L239.9 464.8L234.6 463.8L229.3 462.7L224.2 461.2L219.1 459.5L214.0 457.6L210.3 455.9L206.6 454.0L202.8 451.8L199.0 449.4L195.2 446.7L191.2 443.7L187.1 440.4L182.9 436.8L178.5 432.8L173.8 428.6L168.9 423.9L163.8 419.0L158.3 413.6L152.5 407.8L146.4 401.7L139.8 395.1L116.8 372.1L110.2 365.6L104.1 359.4L98.3 353.6L93.0 348.1L88.0 343.0L83.3 338.1L79.1 333.4L75.1 329.0L71.5 324.8L68.2 320.7L65.2 316.7L62.5 312.9L60.1 309.1L57.9 305.4L56.0 301.6L54.3 297.9L52.4 292.9L50.7 287.7L49.3 282.6L48.1 277.3L47.2 272.0L46.5 266.7L46.1 261.3L46.0 256.0L46.1 250.6L46.5 245.2L47.2 239.9L48.1 234.6L49.3 229.3L50.7 224.2L52.4 219.1L54.3 214.0L56.0 210.3L57.9 206.6L60.1 202.8L62.5 199.0L65.2 195.2L68.2 191.2L71.5 187.1L75.1 182.9L79.1 178.5L83.3 173.8L88.0 168.9L93.0 163.8L98.3 158.3L104.1 152.5L110.2 146.4L116.8 139.8Z'
const ACCENT_ICON_MARK_PATH =
	'M130.4 151.3L129.3 152.3L122.8 158.9L116.7 165.0L111.0 170.8L105.7 176.2L100.8 181.2L96.3 186.0L92.2 190.4L88.5 194.6L85.2 198.5L82.2 202.2L79.6 205.7L77.2 208.9L75.2 212.1L73.5 215.1L72.0 218.0L70.7 220.8L69.1 225.0L67.7 229.3L66.5 233.7L65.5 238.1L64.7 242.5L64.2 247.0L63.8 251.5L63.7 256.0L63.8 260.5L64.2 264.9L64.7 269.4L65.5 273.9L66.5 278.3L67.7 282.6L69.1 286.9L70.7 291.1L72.0 293.9L73.5 296.8L75.2 299.8L77.2 303.0L79.6 306.3L82.2 309.7L85.2 313.4L88.5 317.3L92.2 321.5L96.3 326.0L100.8 330.7L105.7 335.7L111.0 341.1L116.7 346.9L122.8 353.0L129.3 359.6L152.3 382.6L158.9 389.1L165.0 395.2L170.8 400.9L176.2 406.2L181.2 411.1L186.0 415.6L190.4 419.7L194.6 423.4L198.5 426.7L202.2 429.7L205.7 432.4L208.9 434.7L212.1 436.7L215.1 438.4L218.0 439.9L220.8 441.2L225.0 442.8L229.3 444.2L233.7 445.4L238.1 446.4L242.5 447.2L247.0 447.7L251.5 448.1L256.0 448.2L260.5 448.1L264.9 447.7L269.4 447.2L273.9 446.4L278.3 445.4L282.6 444.2L286.9 442.8L291.1 441.2L293.9 439.9L296.8 438.4L299.8 436.7L303.0 434.7L306.3 432.4L309.7 429.7L313.4 426.7L317.3 423.4L321.5 419.7L326.0 415.6L330.7 411.1L335.7 406.2L341.1 400.9L346.9 395.2L353.0 389.1L359.6 382.6L360.6 381.5L339.7 360.6L338.6 361.6L332.1 368.2L326.0 374.3L320.3 379.9L315.1 385.0L310.2 389.7L305.7 394.0L301.6 397.7L297.9 401.1L294.5 404.0L291.5 406.4L288.8 408.5L286.4 410.1L284.4 411.4L282.6 412.5L281.1 413.2L279.8 413.8L276.9 414.9L274.0 415.9L271.1 416.7L268.1 417.4L265.1 417.9L262.0 418.3L259.0 418.5L256.0 418.6L252.9 418.5L249.9 418.3L246.8 417.9L243.8 417.4L240.9 416.7L237.9 415.9L235.0 414.9L232.1 413.8L230.8 413.2L229.3 412.5L227.5 411.4L225.5 410.1L223.1 408.5L220.4 406.4L217.4 404.0L214.0 401.1L210.3 397.7L206.2 394.0L201.7 389.7L196.8 385.0L191.6 379.9L185.9 374.3L179.8 368.2L173.3 361.7L150.3 338.6L143.7 332.1L137.7 326.0L132.0 320.3L126.9 315.1L122.2 310.2L118.0 305.7L114.2 301.6L110.8 297.9L107.9 294.5L105.5 291.5L103.4 288.8L101.8 286.4L100.5 284.4L99.5 282.6L98.7 281.1L98.1 279.8L97.0 276.9L96.0 274.0L95.2 271.1L94.5 268.1L94.0 265.1L93.6 262.0L93.4 259.0L93.3 256.0L93.4 252.9L93.6 249.9L94.0 246.8L94.5 243.8L95.2 240.9L96.0 237.9L97.0 235.0L98.1 232.1L98.7 230.8L99.5 229.3L100.5 227.5L101.8 225.5L103.4 223.1L105.5 220.4L107.9 217.4L110.8 214.0L114.2 210.3L118.0 206.2L122.2 201.7L126.9 196.8L132.0 191.6L137.7 185.9L143.7 179.8L150.3 173.3L151.3 172.2ZM151.3 130.4L152.3 129.3L158.9 122.8L165.0 116.7L170.8 111.0L176.2 105.7L181.2 100.8L186.0 96.3L190.4 92.2L194.6 88.5L198.5 85.2L202.2 82.2L205.7 79.6L208.9 77.2L212.1 75.2L215.1 73.5L218.0 72.0L220.8 70.7L225.0 69.1L229.3 67.7L233.7 66.5L238.1 65.5L242.5 64.7L247.0 64.2L251.5 63.8L256.0 63.7L260.5 63.8L264.9 64.2L269.4 64.7L273.9 65.5L278.3 66.5L282.6 67.7L286.9 69.1L291.1 70.7L293.9 72.0L296.8 73.5L299.8 75.2L303.0 77.2L306.3 79.6L309.7 82.2L313.4 85.2L317.3 88.5L321.5 92.2L326.0 96.3L330.7 100.8L335.7 105.7L341.1 111.0L346.9 116.7L353.0 122.8L359.6 129.3L382.6 152.3L389.1 158.9L395.2 165.0L400.9 170.8L406.2 176.2L411.1 181.2L415.6 186.0L419.7 190.4L423.4 194.6L426.7 198.5L429.7 202.2L432.4 205.7L434.7 208.9L436.7 212.1L438.4 215.1L439.9 218.0L441.2 220.8L442.8 225.0L444.2 229.3L445.4 233.7L446.4 238.1L447.2 242.5L447.7 247.0L448.1 251.5L448.2 256.0L448.1 260.5L447.7 264.9L447.2 269.4L446.4 273.9L445.4 278.3L444.2 282.6L442.8 286.9L441.2 291.1L439.9 293.9L438.4 296.8L436.7 299.8L434.7 303.0L432.4 306.3L429.7 309.7L426.7 313.4L423.4 317.3L419.7 321.5L415.6 326.0L411.1 330.7L406.2 335.7L400.9 341.1L395.2 346.9L389.1 353.0L382.6 359.6L381.5 360.6L360.6 339.7L361.6 338.6L368.2 332.1L374.3 326.0L379.9 320.3L385.0 315.1L389.7 310.2L394.0 305.7L397.7 301.6L401.1 297.9L404.0 294.5L406.4 291.5L408.5 288.8L410.1 286.4L411.4 284.4L412.5 282.6L413.2 281.1L413.8 279.8L414.9 276.9L415.9 274.0L416.7 271.1L417.4 268.1L417.9 265.1L418.3 262.0L418.5 259.0L418.6 256.0L418.5 252.9L418.3 249.9L417.9 246.8L417.4 243.8L416.7 240.9L415.9 237.9L414.9 235.0L413.8 232.1L413.2 230.8L412.5 229.3L411.4 227.5L410.1 225.5L408.5 223.1L406.4 220.4L404.0 217.4L401.1 214.0L397.7 210.3L394.0 206.2L389.7 201.7L385.0 196.8L379.9 191.6L374.3 185.9L368.2 179.8L361.7 173.3L338.6 150.3L332.1 143.7L326.0 137.7L320.3 132.0L315.1 126.9L310.2 122.2L305.7 118.0L301.6 114.2L297.9 110.8L294.5 107.9L291.5 105.5L288.8 103.4L286.4 101.8L284.4 100.5L282.6 99.5L281.1 98.7L279.8 98.1L276.9 97.0L274.0 96.0L271.1 95.2L268.1 94.5L265.1 94.0L262.0 93.6L259.0 93.4L256.0 93.3L252.9 93.4L249.9 93.6L246.8 94.0L243.8 94.5L240.9 95.2L237.9 96.0L235.0 97.0L232.1 98.1L230.8 98.7L229.3 99.5L227.5 100.5L225.5 101.8L223.1 103.4L220.4 105.5L217.4 107.9L214.0 110.8L210.3 114.2L206.2 118.0L201.7 122.2L196.8 126.9L191.6 132.0L185.9 137.7L179.8 143.7L173.3 150.3L172.2 151.3ZM172.2 193.2L171.2 194.2L164.7 200.7L158.7 206.8L153.1 212.3L148.1 217.5L143.6 222.1L139.6 226.4L136.1 230.1L133.1 233.5L130.7 236.3L128.8 238.7L127.3 240.6L126.3 242.0L125.7 243.0L125.4 243.5L125.4 243.6L125.5 243.4L124.8 245.0L124.3 246.5L123.9 248.0L123.6 249.6L123.3 251.2L123.1 252.8L123.0 254.4L122.9 256.0L123.0 257.6L123.1 259.1L123.3 260.7L123.6 262.3L123.9 263.9L124.3 265.4L124.8 266.9L125.5 268.5L125.4 268.3L125.4 268.4L125.7 268.9L126.3 269.9L127.3 271.3L128.8 273.2L130.7 275.6L133.1 278.4L136.1 281.8L139.6 285.5L143.6 289.8L148.1 294.4L153.1 299.6L158.7 305.1L164.7 311.2L171.2 317.7L194.2 340.7L200.7 347.2L206.8 353.3L212.3 358.8L217.5 363.8L222.1 368.3L226.4 372.3L230.1 375.8L233.5 378.8L236.3 381.2L238.7 383.1L240.6 384.6L242.0 385.6L243.0 386.2L243.5 386.5L243.6 386.6L243.4 386.4L245.0 387.1L246.5 387.6L248.0 388.0L249.6 388.4L251.2 388.6L252.8 388.8L254.4 388.9L256.0 389.0L257.6 388.9L259.1 388.8L260.7 388.6L262.3 388.4L263.9 388.0L265.4 387.6L266.9 387.1L268.5 386.4L268.3 386.6L268.4 386.5L268.9 386.2L269.9 385.6L271.3 384.6L273.2 383.1L275.6 381.2L278.4 378.8L281.8 375.8L285.5 372.3L289.8 368.3L294.4 363.8L299.6 358.8L305.1 353.3L311.2 347.2L317.7 340.7L318.7 339.7L297.8 318.7L296.8 319.8L290.3 326.3L284.3 332.3L278.8 337.7L273.8 342.6L269.3 346.9L265.3 350.7L261.9 353.9L259.0 356.5L256.7 358.4L254.9 359.8L253.8 360.7L253.3 361.0L253.5 360.9L254.2 360.5L255.5 359.9L257.3 359.1L257.0 359.2L256.8 359.3L256.7 359.3L256.5 359.3L256.4 359.3L256.2 359.4L256.1 359.4L256.0 359.4L255.8 359.4L255.7 359.4L255.5 359.3L255.4 359.3L255.2 359.3L255.1 359.3L255.0 359.2L254.6 359.1L256.4 359.9L257.7 360.5L258.4 360.9L258.6 361.0L258.1 360.7L257.0 359.8L255.3 358.4L252.9 356.5L250.0 353.9L246.6 350.7L242.6 346.9L238.1 342.6L233.1 337.7L227.6 332.3L221.6 326.3L215.1 319.8L192.1 296.8L185.6 290.3L179.7 284.3L174.2 278.8L169.3 273.8L165.0 269.3L161.2 265.3L158.0 261.9L155.5 259.0L153.5 256.7L152.1 254.9L151.2 253.8L150.9 253.3L151.0 253.5L151.4 254.2L152.0 255.5L152.8 257.3L152.7 257.0L152.7 256.8L152.6 256.7L152.6 256.5L152.6 256.4L152.5 256.2L152.5 256.1L152.5 256.0L152.5 255.8L152.5 255.7L152.6 255.5L152.6 255.4L152.6 255.2L152.7 255.1L152.7 255.0L152.8 254.6L152.0 256.4L151.4 257.7L151.0 258.4L150.9 258.6L151.2 258.1L152.1 257.0L153.5 255.3L155.5 252.9L158.0 250.0L161.2 246.6L165.0 242.6L169.3 238.1L174.2 233.1L179.7 227.6L185.6 221.6L192.1 215.1L193.2 214.1ZM193.2 172.2L194.2 171.2L200.7 164.7L206.8 158.7L212.3 153.1L217.5 148.1L222.1 143.6L226.4 139.6L230.1 136.1L233.5 133.1L236.3 130.7L238.7 128.8L240.6 127.3L242.0 126.3L243.0 125.7L243.5 125.4L243.6 125.4L243.4 125.5L245.0 124.8L246.5 124.3L248.0 123.9L249.6 123.6L251.2 123.3L252.8 123.1L254.4 123.0L256.0 122.9L257.6 123.0L259.1 123.1L260.7 123.3L262.3 123.6L263.9 123.9L265.4 124.3L266.9 124.8L268.5 125.5L268.3 125.4L268.4 125.4L268.9 125.7L269.9 126.3L271.3 127.3L273.2 128.8L275.6 130.7L278.4 133.1L281.8 136.1L285.5 139.6L289.8 143.6L294.4 148.1L299.6 153.1L305.1 158.7L311.2 164.7L317.7 171.2L340.7 194.2L347.2 200.7L353.3 206.8L358.8 212.3L363.8 217.5L368.3 222.1L372.3 226.4L375.8 230.1L378.8 233.5L381.2 236.3L383.1 238.7L384.6 240.6L385.6 242.0L386.2 243.0L386.5 243.5L386.6 243.6L386.4 243.4L387.1 245.0L387.6 246.5L388.0 248.0L388.4 249.6L388.6 251.2L388.8 252.8L388.9 254.4L389.0 256.0L388.9 257.6L388.8 259.1L388.6 260.7L388.4 262.3L388.0 263.9L387.6 265.4L387.1 266.9L386.4 268.5L386.6 268.3L386.5 268.4L386.2 268.9L385.6 269.9L384.6 271.3L383.1 273.2L381.2 275.6L378.8 278.4L375.8 281.8L372.3 285.5L368.3 289.8L363.8 294.4L358.8 299.6L353.3 305.1L347.2 311.2L340.7 317.7L339.7 318.7L318.7 297.8L319.8 296.8L326.3 290.3L332.3 284.3L337.7 278.8L342.6 273.8L346.9 269.3L350.7 265.3L353.9 261.9L356.5 259.0L358.4 256.7L359.8 254.9L360.7 253.8L361.0 253.3L360.9 253.5L360.5 254.2L359.9 255.5L359.1 257.3L359.2 257.0L359.3 256.8L359.3 256.7L359.3 256.5L359.3 256.4L359.4 256.2L359.4 256.1L359.4 256.0L359.4 255.8L359.4 255.7L359.3 255.5L359.3 255.4L359.3 255.2L359.3 255.1L359.2 255.0L359.1 254.6L359.9 256.4L360.5 257.7L360.9 258.4L361.0 258.6L360.7 258.1L359.8 257.0L358.4 255.3L356.5 252.9L353.9 250.0L350.7 246.6L346.9 242.6L342.6 238.1L337.7 233.1L332.3 227.6L326.3 221.6L319.8 215.1L296.8 192.1L290.3 185.6L284.3 179.7L278.8 174.2L273.8 169.3L269.3 165.0L265.3 161.2L261.9 158.0L259.0 155.5L256.7 153.5L254.9 152.1L253.8 151.2L253.3 150.9L253.5 151.0L254.2 151.4L255.5 152.0L257.3 152.8L257.0 152.7L256.8 152.7L256.7 152.6L256.5 152.6L256.4 152.6L256.2 152.5L256.1 152.5L256.0 152.5L255.8 152.5L255.7 152.5L255.5 152.6L255.4 152.6L255.2 152.6L255.1 152.7L255.0 152.7L254.6 152.8L256.4 152.0L257.7 151.4L258.4 151.0L258.6 150.9L258.1 151.2L257.0 152.1L255.3 153.5L252.9 155.5L250.0 158.0L246.6 161.2L242.6 165.0L238.1 169.3L233.1 174.2L227.6 179.7L221.6 185.6L215.1 192.1L214.1 193.2ZM151.3 339.7L172.2 318.7L193.2 339.7L172.2 360.6ZM193.2 297.8L214.1 276.9L235.0 297.8L214.1 318.7ZM318.7 172.2L339.7 151.3L360.6 172.2L339.7 193.2ZM208.9 240.3L208.9 240.3L229.8 261.2L219.3 271.7L208.9 261.2ZM214.1 276.9L235.0 256.0L256.0 276.9L235.0 297.8ZM240.3 292.6L250.7 282.1L271.6 303.1L261.2 313.5L271.6 303.1L250.7 303.1ZM208.9 240.3L229.8 219.3L250.7 240.3L229.8 261.2ZM235.0 256.0L245.5 245.5L266.4 266.4L256.0 276.9ZM250.7 282.1L271.6 261.2L292.6 282.1L271.6 303.1ZM229.8 219.3L240.2 208.9L261.2 208.9L271.6 219.3L250.7 240.3ZM271.6 261.2L292.6 240.3L303.0 250.7L303.0 271.7L292.6 282.1Z'
// Close to the dark theme's --surface-1, not read from CSS: this needs a
// fixed, resolved color at generation time, not a variable the OS-level
// taskbar icon can't see.
const ACCENT_ICON_BG_COLOR = '#16181c'
const ACCENT_ICON_SIZE = 256

/** Renders the mark at `size`×`size`, straight from the vector path
 * data — every call draws fresh at its own resolution rather than scaling a
 * bitmap, so a 16px render is exactly as sharp as a 256px one. This matters
 * for `renderAccentIconSet()` below: packing several *natively*-rendered
 * sizes into one `.ico` is what actually fixes a generated icon looking
 * softer than the app's real (professionally multi-resolution-exported)
 * default — a single 256px image alone forces Windows to downscale it for
 * every smaller spot it's shown (a 16px taskbar icon, in particular), which
 * always looks softer than something rendered for that size directly. */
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

// Standard Windows icon sizes — covers the small taskbar/title-bar icon,
// alt-tab and alt-tab-hold (large), Start-menu/jump-list, and the
// full-size/high-DPI slot, without generating sizes nothing ever asks for.
// Shared by both the generated accent icon and a resized custom icon (see
// buildResizedIconSet() below) — same reasoning applies to both: one image
// stretched to fit every slot looks worse than art actually sized for it.
const PINNED_ICON_SIZES = [16, 24, 32, 48, 64, 128, 256] as const

/** Renders every size in `PINNED_ICON_SIZES` and returns them ready for
 * `wrapPngSetAsIco()`. Used only for the *pinned-shortcut* icon — the live
 * running-window icon (`setIcon()`) still gets a single `ACCENT_ICON_SIZE`
 * PNG, since Tauri's `setIcon()` takes one image, not a size set. */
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

/** Resamples an arbitrary source PNG's bytes down (or up) to `size`×`size`,
 * center-cropped to a square if it isn't one already, with high-quality
 * smoothing enabled — used for a *custom* picked icon, which (unlike the
 * accent icon) has no vector source to redraw at each size, only a single
 * raster image to resample from. Returns null on any failure (an
 * undecodable file, no canvas/`createImageBitmap` support, etc.) rather
 * than throwing, so `buildResizedIconSet()` can just skip that one size. */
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

		// Cover-fit: fills the square, cropping any excess rather than
		// letterboxing — most custom icon images are already square, so this
		// only matters as a graceful fallback for ones that aren't.
		const scale = Math.max(size / bitmap.width, size / bitmap.height)
		const drawWidth = bitmap.width * scale
		const drawHeight = bitmap.height * scale
		ctx.drawImage(bitmap, (size - drawWidth) / 2, (size - drawHeight) / 2, drawWidth, drawHeight)
		bitmap.close()

		const outBlob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, 'image/png'))
		if (!outBlob) return null
		return new Uint8Array(await outBlob.arrayBuffer())
	} catch (err) {
		console.error(`[modrinth-studios] failed to resize custom icon to ${size}px`, err)
		return null
	}
}

/** Builds the same `PINNED_ICON_SIZES` set as `renderAccentIconSet()`, but
 * by resampling a custom picked PNG instead of redrawing vector art — see
 * `resizePngToSize()`. Sizes that fail to resize are just omitted; an empty
 * result means the caller should fall back to a single native-size entry
 * rather than an empty (and therefore useless) `.ico`. */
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

// Matches the dark theme's --color-green-500 (packages/assets/styles/
// variables.scss) — the stock ring color before any accent is applied.
// Resolved here as a fixed hex rather than read from CSS for the same
// reason as ACCENT_ICON_BG_COLOR above: this needs a concrete color at
// generation time, not a variable the OS-level taskbar icon can't see.
const DEFAULT_ICON_COLOR = '#1bd96a'

// Tracks whether this running session has ever actually overridden the
// window icon away from the exe's true built-in one. Only matters for the
// "turn tinting off again" case just below — on a fresh launch with no
// accent ever picked, this stays false and the function below never touches
// the icon at all, leaving the real default completely alone.
let hasAppliedGeneratedIcon = false

/** Recolors the app's own mark and applies it as the running
 * window/taskbar icon: to the current accent color while one is active, the
 * person hasn't picked a fully custom icon of their own (that always wins,
 * see applyStudioWindowIcon() above), and `tintDefaultIconWithAccent` is on
 * (Settings surfaces this toggle only once the other two conditions are
 * already true; it defaults to on) — or back to the stock green if any of
 * those stop being true *after* a tinted icon was already applied this
 * session, so turning the toggle off (or resetting the accent) visibly
 * reverts it immediately instead of leaving the last color stuck until a
 * relaunch. Call once on startup and again whenever the accent color,
 * custom icon, or this toggle changes. */
// Modrinth Studios addition: bumped at the start of every call to
// applyAccentIconTint() or applyStudioWindowIcon(), before any await —
// shared between the two since only one of them ever actually does
// anything at a time (applyAccentIconTint() bails immediately once a custom
// icon is set), but a single counter keeps both safe from each other too,
// not just from themselves. state.accentColor in particular can change many
// times a second while someone drags the color picker, and each change
// re-enters applyAccentIconTint(); without a guard, an older call resuming
// after a newer one has already started could call setIcon() on a file the
// newer call's own cleanup step just deleted (both write to
// `generated-icon-<timestamp>.png` and remove every *other* file with that
// prefix) — surfacing as a spurious "file not found" error, and briefly
// fighting the newer call for which icon actually ends up applied. Each
// call captures its own generation number and re-checks it's still current
// after every await; a superseded call just quietly stops instead.
let iconApplyGeneration = 0

/** Pushes `icoBytes` out to any taskbar/Start-menu shortcut pointing at this
 * app — see `studio_pinned_icon_windows.rs` for why that's needed (a pinned
 * shortcut shows its own icon, independent of the running window's
 * `setIcon()`) and why it's safe (never touches the installed exe). Shared
 * by both `applyAccentIconTint()` and `applyStudioWindowIcon()`, since
 * whichever one actually changes the running window's icon needs to push
 * the same result out to a pinned shortcut too. Best effort and
 * Windows-only (a no-op elsewhere) — failures here shouldn't affect the
 * live in-app icon change that already succeeded, so callers wrap this in
 * their own try and don't let it interrupt anything. `isCurrent` is the
 * caller's own generation check, re-tested here too since reading the file/
 * rendering the PNG the caller passes in already involved an await. */
async function pushPinnedIcon(icoBytes: Uint8Array, isCurrent: () => boolean) {
	if (!isCurrent()) return
	try {
		const summary = await invoke<string>('plugin:studio|studio_apply_pinned_icon', {
			bytes: Array.from(icoBytes),
		})
		// Always logged, success or not — the only way to see whether a
		// pinned shortcut was actually found/matched/updated without a
		// debugger attached to the Rust side. See studio_pinned_icon_windows.rs.
		console.log('[modrinth-studios] pinned icon apply:', summary)
	} catch (err) {
		console.error('[modrinth-studios] failed to apply pinned shortcut icon', err)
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
		console.error('[modrinth-studios] failed to apply accent-tinted app icon', err)
	}
}

/** Delays invoking `fn` until `waitMs` has passed with no further calls —
 * used only for the accent/toggle watcher below, since a color picker can
 * fire many changes a second and each `applyAccentIconTint()` run does a
 * canvas render, a Tauri round-trip, and (on Windows) a scan of every
 * taskbar/Start-menu shortcut. Startup and focus-change call sites still
 * call `applyAccentIconTint()` directly, unthrottled. */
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

/**
 * Packs one or more PNG images (each already at its own target size — see
 * `renderAccentIconSet()`) into a single, real multi-resolution `.ico` file:
 * a 6-byte ICONDIR header, one 16-byte ICONDIRENTRY per image, then every
 * image's bytes back to back. Windows shortcuts (`IconLocation`) need an
 * actual `.ico`/`.exe`/`.dll`, not a bare `.png` — but Vista+ also accepts a
 * PNG-encoded image directly as an ICO entry's payload (no legacy
 * BMP-in-ICO re-encoding needed), so this is pure wrapping, not
 * re-rendering. Packing multiple sizes in one file — rather than just the
 * one biggest render — is what lets Windows pick a size actually rendered
 * for a 16px taskbar slot instead of downscaling a 256px image into it,
 * which is what made an earlier, single-entry version of this look
 * noticeably softer than the app's own (professionally multi-resolution
 * exported) default icon.
 */
/** Reads a PNG's actual pixel size straight out of its `IHDR` chunk (bytes
 * 16–23: 8-byte signature, 4-byte chunk length, 4-byte "IHDR" type, then
 * big-endian width/height) — used only to fill in `wrapPngSetAsIco()`'s
 * width/height byte correctly for a user-picked custom icon, whose actual
 * resolution isn't something this code controls the way it does for the
 * generated accent icon. Square icons are assumed (standard for this
 * format); if the file is non-square or unreadable, falls back to 256,
 * which only affects which size Windows *thinks* this entry is — cosmetic,
 * never a correctness issue for a single-entry ICO. */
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

// Modrinth Studios addition: multiple background images that rotate over
// time, rather than always a single fixed one. `backgroundImagePaths` is the
// full pool (a single picked file still populates it with one entry);
// `backgroundImagePath` (the field applyBackgroundVars() actually reads) is
// always whichever one of those is currently on screen.

function applyNewBackgroundPool(destPaths: string[]) {
	state.backgroundImagePaths = destPaths
	state.backgroundImagePath = destPaths[0] ?? null
	state.backgroundLastRotatedAt = Date.now()
	if (destPaths.length > 0) state.backgroundMode = 'image'
}

/** Copies one or more picked files into the app's config dir (so they're
 * inside the asset protocol's allowed scope) and replaces the background
 * pool with them. */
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

// Modrinth Studios addition: a second, entirely separate pool for background
// *videos* — its own pick command, its own destination folder on the Rust
// side (`$APPCONFIG/studio/background-videos`, not `.../backgrounds`), and
// its own `backgroundVideoPath(s)` fields, so switching to/from Video mode
// and picking new files there can never delete or clobber a previously-set
// image pool (each pick command wipes and replaces only its own folder — see
// `fresh_video_batch_dir` vs `fresh_backgrounds_batch_dir` in
// apps/app/src/api/studio.rs). It shares `backgroundRotationMode` /
// `backgroundRotationInterval` / `backgroundLastRotatedAt` with the image
// pool below, though, since only one pool is ever actually active at a time
// (whichever `backgroundMode` currently points at) — there was no reason to
// duplicate a whole second set of rotation controls for it.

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

/** Same idea as `setStudioBackgroundFolder`, but for every video file found
 * directly inside a picked folder (not recursive) — mirrors the Image tab's
 * "Choose folder..." button, which the Video tab was missing. */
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

// `session` is included (as a value the 30s timer check below can never
// reach) purely so this is a total mapping over the full union — keeps the
// lookup in maybeRotateOnSchedule() type-safe without needing a cast, since
// `state.backgroundRotationInterval` doesn't narrow just from the early
// `=== 'session'` return above (it's a reactive property access, not a
// plain local variable).
const ROTATION_INTERVAL_MS: Record<StudioBackgroundRotationInterval, number> = {
	session: Number.POSITIVE_INFINITY,
	'5m': 5 * 60_000,
	'15m': 15 * 60_000,
	'30m': 30 * 60_000,
	'1h': 60 * 60_000,
	'6h': 6 * 60 * 60_000,
	'1d': 24 * 60 * 60_000,
}

/** Moves to the next image/video in the active pool per
 * `backgroundRotationMode`. No-op with 0 or 1 entries — there's nothing to
 * rotate to. */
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

/** Rotates once if a timed interval is configured and due. Called on a
 * recurring cheap check (see `startBackgroundRotationScheduler`) rather than
 * scheduling a precise `setTimeout` for the configured interval — that would
 * need re-arming every time the interval, the pool, or the last-rotated time
 * changes, and wouldn't survive the app being asleep/suspended. Checking
 * elapsed real time against `backgroundLastRotatedAt` every 30s is simpler
 * and correct even across those. */
function maybeRotateOnSchedule() {
	// Video deliberately isn't handled here — see advanceVideoOnEnded() below.
	// A video naturally tells us exactly when it's done via its own `ended`
	// event, which is a much better rotation trigger than an arbitrary timer
	// (imagine a 20-minute video on a "every 5 minutes" interval, cut off
	// mid-playback). The image pool has no equivalent signal, which is why it
	// still needs this timer-based approach.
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

/** Rotates once, meant to be called exactly once per app launch (see
 * `main.js`) — deliberately NOT inside `applyStudioAppearance()`, since that
 * also re-runs on other things like a theme change, which must never count
 * as a new "session". No-op unless rotation is actually set to `'session'`. */
export function initializeStudioBackgroundRotation() {
	startBackgroundRotationScheduler()
	if (state.backgroundRotationInterval !== 'session') return
	if (state.backgroundMode !== 'image') return
	if (state.backgroundImagePaths.length <= 1) return
	rotateBackgroundImage()
}

/** Advances the background video pool to its next entry per
 * `backgroundRotationMode` ('loop' cycles through in order, 'random' picks
 * one of the others) — meant to be called from StudioVideoBackground.vue's
 * `ended` handler, i.e. whenever the currently-showing clip actually
 * finishes, rather than on any kind of timer. No-op with 0 or 1 videos. */
export function advanceVideoOnEnded() {
	if (state.backgroundMode !== 'video') return
	if (state.backgroundVideoPaths.length <= 1) return
	rotateBackgroundImage()
}

/** Copies `sourcePath` into the app's config dir (same reasoning as
 * `setStudioBackgroundImages`: the webview can only load images from inside
 * the asset-protocol scope, and the original file could be moved/deleted
 * later) and applies it as both the running window/taskbar icon and the
 * in-app title bar icon. */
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

/** Copies `path` into the app's config dir (same asset-protocol-scope
 * reasoning as `setStudioWindowIcon`) and saves it as the startup/splash
 * screen background. Passing `null` resets to the default cube artwork —
 * this only clears the saved preference, it doesn't need to touch any file,
 * since SplashScreen.vue just falls back to its built-in background whenever
 * this is unset. */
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

/** Applies every studio appearance effect. Call once on startup; after that,
 * the targeted watchers below keep things in sync without redoing
 * unaffected work on every keystroke/slider tick. */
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

// Deliberately split into narrow watchers instead of one `watch(state, ...,
// { deep: true })`. The old version re-ran *every* effect — including
// re-setting the background-image CSS var (and therefore re-decoding/
// repainting the image) — on every tick of an unrelated slider like modal
// opacity, which is what caused severe frame drops while dragging.
watch([() => state.accentColor, () => state.preserveUpdateGreen], applyAccentVars)
// `immediate: true` so a custom background restored from a previous session
// (state is loaded synchronously above, before this runs) locks the theme
// right away on startup too, not just on the next change made this session.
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
// Modrinth Studios addition: applySurfaceVars() captures each surface
// variable's *computed* color once (surfaceOriginals) the first time it
// runs, then keeps tinting/fading that same cached color forever — it never
// re-reads the theme afterwards. That's fine as long as the underlying
// theme doesn't change, but switching Modrinth's own built-in theme
// (Settings → Appearance → dark/light/oled/retro) while a custom background
// was active had no visible effect on any of these surfaces, because they
// were still being computed from the OLD theme's cached colors. Clearing
// the cache and recomputing whenever the active theme changes fixes that.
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

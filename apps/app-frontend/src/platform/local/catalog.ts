/**
 * Modrinth Studios addition: the server software offered in the "New server
 * on this PC" setup, with the texts and logos from the approved mockups.
 */
import arclightLogo from '@/assets/local-servers/arclight.jpg'
import fabricLogo from '@/assets/local-servers/fabric.png'
import foliaLogo from '@/assets/local-servers/folia-leaf.png'
import forgeLogo from '@/assets/local-servers/forge.png'
import leavesLogo from '@/assets/local-servers/leaves.png'
import neoforgeLogo from '@/assets/local-servers/neoforge.png'
import paperLogo from '@/assets/local-servers/paper.png'
import pumpkinLogo from '@/assets/local-servers/pumpkin.png'
import purpurLogo from '@/assets/local-servers/purpur.png'
import quiltLogo from '@/assets/local-servers/quilt.png'
import spongeLogo from '@/assets/local-servers/sponge.png'
import velocityLogo from '@/assets/local-servers/velocity.svg?url'

import type { LocalServerSoftware } from './bridge'

export type SoftwareCategory = 'plugins' | 'mods' | 'hybrid' | 'proxy' | 'experimental'

export type SoftwareLogo =
	| { kind: 'image'; src: string; padded?: boolean; badge?: string }
	| { kind: 'grass' }

export type SoftwareEntry = {
	/** The software picked first; variants (Arclight) can change it. */
	id: LocalServerSoftware
	name: string
	line: string
	category: SoftwareCategory | null
	logo: SoftwareLogo
	tags: string[]
	/** Where Sylvite downloads it from. */
	source: string
	variants?: { id: LocalServerSoftware; label: string }[]
}

export const CATEGORY_NAMES: Record<SoftwareCategory, string> = {
	plugins: 'Plugins',
	mods: 'Mods',
	hybrid: 'Mods + plugins',
	proxy: 'Proxy',
	experimental: 'Experimental',
}

const image = (src: string, extra: Partial<Extract<SoftwareLogo, { kind: 'image' }>> = {}) =>
	({ kind: 'image', src, ...extra }) as SoftwareLogo

export const SOFTWARE: SoftwareEntry[] = [
	{
		id: 'paper',
		name: 'Paper',
		line: 'Fast and the most used. Runs Bukkit and Spigot plugins.',
		category: 'plugins',
		logo: image(paperLogo),
		tags: ['Popular'],
		source: 'papermc.io, the official Paper site',
	},
	{
		id: 'purpur',
		name: 'Purpur',
		line: 'Paper with lots of extra settings to tweak gameplay.',
		category: 'plugins',
		logo: image(purpurLogo),
		tags: ['Based on Paper'],
		source: 'purpurmc.org, the official Purpur site',
	},
	{
		id: 'folia',
		name: 'Folia',
		line: 'Paper that spreads the world over many CPU cores. For big servers.',
		category: 'plugins',
		logo: image(foliaLogo, { padded: true }),
		tags: ['Based on Paper'],
		source: 'papermc.io, the official Paper site',
	},
	{
		id: 'leaves',
		name: 'Leaves',
		line: 'Paper that keeps vanilla behaviour like item duping and tech farms.',
		category: 'plugins',
		logo: image(leavesLogo),
		tags: ['Based on Paper'],
		source: 'leavesmc.org, the official Leaves site',
	},
	{
		id: 'fabric',
		name: 'Fabric',
		line: 'Light, quick to update, great for performance mods.',
		category: 'mods',
		logo: image(fabricLogo),
		tags: [],
		source: 'fabricmc.net, the official Fabric site',
	},
	{
		id: 'neoforge',
		name: 'NeoForge',
		line: 'For large mods like Create on newer versions.',
		category: 'mods',
		logo: image(neoforgeLogo),
		tags: [],
		source: 'neoforged.net, the official NeoForge site',
	},
	{
		id: 'forge',
		name: 'Forge',
		line: 'The classic mod loader, for older modpacks.',
		category: 'mods',
		logo: image(forgeLogo),
		tags: [],
		source: 'minecraftforge.net, the official Forge site',
	},
	{
		id: 'quilt',
		name: 'Quilt',
		line: 'Like Fabric, and runs most Fabric mods.',
		category: 'mods',
		logo: image(quiltLogo),
		tags: [],
		source: 'quiltmc.org, the official Quilt site',
	},
	{
		id: 'arclight_neoforge',
		name: 'Arclight',
		line: 'Mods and plugins together. Has NeoForge, Forge and Fabric versions.',
		category: 'hybrid',
		logo: image(arclightLogo),
		tags: [],
		source: 'github.com, Arclight’s official releases',
		variants: [
			{ id: 'arclight_neoforge', label: 'NeoForge' },
			{ id: 'arclight_forge', label: 'Forge' },
			{ id: 'arclight_fabric', label: 'Fabric' },
		],
	},
	{
		id: 'youer',
		name: 'Youer',
		line: 'NeoForge mods with Paper plugins on top.',
		category: 'hybrid',
		logo: image(neoforgeLogo, { badge: paperLogo }),
		tags: ['NeoForge'],
		source: 'mohistmc.com, the official Youer site',
	},
	{
		id: 'banner',
		name: 'Banner',
		line: 'Fabric mods with Bukkit plugins on top.',
		category: 'hybrid',
		logo: image(fabricLogo, { badge: paperLogo }),
		tags: ['Fabric'],
		source: 'mohistmc.com, the official Banner site',
	},
	{
		id: 'spongevanilla',
		name: 'Sponge',
		line: 'Sponge plugins on plain Minecraft.',
		category: 'hybrid',
		logo: image(spongeLogo),
		tags: [],
		source: 'spongepowered.org, the official Sponge site',
	},
	{
		id: 'velocity',
		name: 'Velocity',
		line: 'Connects several servers into one network.',
		category: 'proxy',
		logo: image(velocityLogo, { padded: true }),
		tags: [],
		source: 'papermc.io, the official Paper site',
	},
	{
		id: 'pumpkin',
		name: 'Pumpkin',
		line: 'A brand-new server written in Rust. Very fast, but many features are still missing.',
		category: 'experimental',
		logo: image(pumpkinLogo, { padded: true }),
		tags: ['Early'],
		source: 'github.com, Pumpkin’s official releases',
	},
	{
		id: 'vanilla',
		name: 'Vanilla',
		line: 'Plain Minecraft, exactly like Mojang made it.',
		category: null,
		logo: { kind: 'grass' },
		tags: [],
		source: 'mojang.com, the official Minecraft site',
	},
]

/** The four big picks on the first page. */
export const FEATURED: { id: LocalServerSoftware; goal: string; tag?: string }[] = [
	{ id: 'paper', goal: 'Plugins', tag: 'Popular' },
	{ id: 'fabric', goal: 'Mods' },
	{ id: 'neoforge', goal: 'Big modpacks' },
	{ id: 'vanilla', goal: 'No changes' },
]

export function softwareEntry(id: LocalServerSoftware): SoftwareEntry {
	return (
		SOFTWARE.find((entry) => entry.id === id || entry.variants?.some((v) => v.id === id)) ??
		SOFTWARE[0]
	)
}

/** Whether the software reads `server.properties` (game mode, difficulty...). */
export function usesServerProperties(id: LocalServerSoftware) {
	return id !== 'velocity' && id !== 'pumpkin'
}

/** Whether the software needs Mojang's EULA accepted. */
export function needsEula(id: LocalServerSoftware) {
	return id !== 'velocity' && id !== 'pumpkin'
}

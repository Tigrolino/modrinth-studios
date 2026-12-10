<script setup lang="ts">
/** "New server on this PC": pick the software or a modpack, the version and settings, then create. */
import {
	BoxIcon,
	CheckIcon,
	ChevronDownIcon,
	ChevronLeftIcon,
	InfoIcon,
	MonitorIcon,
	PlusIcon,
	SearchIcon,
	ShieldIcon,
	SpinnerIcon,
} from '@modrinth/assets'
import {
	Button,
	Checkbox,
	Chips,
	Combobox,
	type ComboboxOption,
	Input,
	NewModal,
	SegmentedControl,
	Slider,
	Toggle,
} from '@modrinth/ui'
import { useQueryClient } from '@tanstack/vue-query'
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'

import geyserLogo from '@/assets/local-servers/geyser.png'
import {
	get_full_path,
	get_projects,
	getInstanceIconUrl,
	list as listInstances,
} from '@/helpers/instance'
import type { GameInstance } from '@/helpers/types'
import { get_recent_worlds, type WorldWithInstance } from '@/helpers/worlds'
import { getMaxMemory } from '@/platform/app-lib/jre/commands'
import { pickDirectory } from '@/platform/dialogs'

import {
	localBackups,
	type LocalBedrockSupport,
	type LocalDefaultLocations,
	type LocalGameVersion,
	type LocalJavaInfo,
	localServers,
	type LocalServerSoftware,
} from './bridge'
import {
	CATEGORY_NAMES,
	FEATURED,
	needsEula,
	SOFTWARE,
	type SoftwareCategory,
	softwareEntry,
	usesServerProperties,
} from './catalog'
import DefaultFolderHint from './DefaultFolderHint.vue'
import FolderLocationField from './FolderLocationField.vue'
import { makeLocalServerId } from './ids'
import { LOCAL_SETUP_BROWSE, LOCAL_SETUP_QUERY, pickedModpack } from './setup-handoff'
import SoftwareLogo from './SoftwareLogo.vue'

type Step =
	| 'software'
	| 'more'
	| 'modpack'
	| 'instance'
	| 'version'
	| 'settings'
	| 'storage'
	| 'create'
type Who = 'pc' | 'home' | 'anyone'

const LABRINTH = 'https://api.modrinth.com/v2'
const STEPS = ['Software', 'Version', 'Settings', 'Storage', 'Create']
const BACKUP_INTERVALS = [6, 12, 24, 48, 168]
const WHO_LABELS: Record<Who, string> = {
	pc: 'Just this PC',
	home: 'My home network',
	anyone: 'Anyone with the address',
}
const GAMEMODES = ['survival', 'creative', 'adventure'] as const
const DIFFICULTIES = ['peaceful', 'easy', 'normal', 'hard'] as const

const router = useRouter()
const route = useRoute()
const queryClient = useQueryClient()
const modal = ref<InstanceType<typeof NewModal>>()

const step = ref<Step>('software')
const software = ref<LocalServerSoftware>('paper')
const category = ref<SoftwareCategory>('plugins')
const search = ref('')

const versions = ref<LocalGameVersion[]>([])
const versionsLoading = ref(false)
const versionsError = ref<string | null>(null)
const gameVersion = ref('')
const java = ref<LocalJavaInfo | null>(null)

const name = ref('')
const memoryMb = ref(4096)
const pcMemoryMb = ref(8192)
const who = ref<Who>('home')
const gamemode = ref<(typeof GAMEMODES)[number]>('survival')
const difficulty = ref<(typeof DIFFICULTIES)[number]>('normal')
const worldSource = ref<'new' | 'copy'>('new')
const worlds = ref<WorldWithInstance[]>([])
const worldKey = ref('')
const seed = ref('')
const port = ref<number | null>(null)
const bedrock = ref(false)
const defaultLocations = ref<LocalDefaultLocations | null>(null)
const serverLocation = ref<string | null>(null)
const backupsLocation = ref<string | null>(null)

const folderName = computed(() => name.value.trim() || 'Server name')

function storagePath(parent: string | null | undefined) {
	if (!parent) return '…'
	const separator = parent.includes('\\') ? '\\' : '/'
	return `${parent.replace(/[\\/]+$/, '')}${separator}${folderName.value}`
}

const autoBackups = ref(false)
const backupInterval = ref(24)
const backupKeep = ref(5)

function formatBackupInterval(hours: number) {
	if (hours === 168) return 'Weekly'
	if (hours > 24 && hours % 24 === 0) return `${hours / 24} days`
	return `${hours}h`
}

function backupIntervalSentence(hours: number) {
	if (hours === 168) return 'Weekly'
	if (hours > 24 && hours % 24 === 0) return `Every ${hours / 24} days`
	return `Every ${hours}h`
}

function useDefaultLocation(kind: 'server' | 'backups') {
	if (kind === 'server') serverLocation.value = null
	else backupsLocation.value = null
}

function setLocation(kind: 'server' | 'backups', value: string) {
	const fallback =
		kind === 'server' ? defaultLocations.value?.servers : defaultLocations.value?.backups
	const picked = value.trim() && value.trim() !== fallback ? value.trim() : null
	if (kind === 'server') serverLocation.value = picked
	else backupsLocation.value = picked
}

async function chooseLocation(kind: 'server' | 'backups') {
	const picked = await pickDirectory(
		kind === 'server' ? 'Where to keep the server' : 'Where to keep backups',
	).catch(() => null)
	if (!picked) return
	if (kind === 'server') serverLocation.value = picked
	else backupsLocation.value = picked
}
const bedrockSupport = ref<LocalBedrockSupport | null>(null)

const eula = ref(false)
const creating = ref(false)
const createError = ref<string | null>(null)
const existingFolder = ref<string | null>(null)
const importError = ref<string | null>(null)
const importing = ref(false)

type PackHit = {
	project_id: string
	title: string
	description: string
	icon_url: string | null
	downloads: number
}
type PackVersion = {
	id: string
	version_number: string
	game_versions: string[]
	loaders: string[]
	files: { url: string; primary: boolean; filename: string }[]
}
const packVersionsLoading = ref(false)
const pack = ref<PackHit | null>(null)
const packVersions = ref<PackVersion[]>([])
const packVersionId = ref('')

const instances = ref<GameInstance[]>([])
const instancesLoading = ref(false)
const instance = ref<GameInstance | null>(null)
const instancePlan = ref<InstancePlan | null>(null)
const instancePlanLoading = ref(false)

type InstancePlan = {
	files: string[]
	folders: string[]
	serverMods: number
	unknownMods: number
	clientOnly: string[]
}

const INSTANCE_FOLDERS = ['config', 'defaultconfigs', 'kubejs']

const entry = computed(() => softwareEntry(software.value))
const isModpack = computed(() => pack.value !== null)
const isInstance = computed(() => instance.value !== null)
const packVersion = computed(() => packVersions.value.find((v) => v.id === packVersionId.value))
const showProperties = computed(() => usesServerProperties(software.value))

const stepIndex = computed(() => {
	switch (step.value) {
		case 'version':
			return 1
		case 'settings':
			return 2
		case 'storage':
			return 3
		case 'create':
			return 4
		default:
			return 0
	}
})

const moreEntries = computed(() => {
	const query = search.value.trim().toLowerCase()
	if (query) {
		return SOFTWARE.filter(
			(s) => s.name.toLowerCase().includes(query) || s.line.toLowerCase().includes(query),
		)
	}
	return SOFTWARE.filter((s) => s.category === category.value)
})

const categoryCounts = computed(() => {
	const counts = {} as Record<SoftwareCategory, number>
	for (const key of Object.keys(CATEGORY_NAMES) as SoftwareCategory[]) {
		counts[key] = SOFTWARE.filter((s) => s.category === key).length
	}
	return counts
})

const stableVersions = computed(() => versions.value.filter((v) => v.stable))
const quickVersions = computed(() => stableVersions.value.slice(0, 6))
const newestStable = computed(() => stableVersions.value[0]?.id ?? versions.value[0]?.id)

const memoryHint = computed(() => {
	const pcGb = Math.round(pcMemoryMb.value / 1024)
	const gb = memoryMb.value / 1024
	const plenty =
		entry.value.category === 'mods' || isModpack.value
			? gb >= 6
				? `${gb} GB is plenty for most modpacks.`
				: 'Bigger modpacks often need 6 GB or more.'
			: gb >= 3
				? `${gb} GB is plenty for a few friends${entry.value.category === 'plugins' ? ' with plugins' : ''}.`
				: 'A few friends usually need 3 GB or more.'
	return `Your PC has ${pcGb} GB. ${plenty}`
})

const whoHint = computed(() => {
	switch (who.value) {
		case 'pc':
			return 'Only Minecraft on this computer can join.'
		case 'home':
			return 'People on your Wi-Fi or home network can join. Anyone outside it needs port forwarding.'
		default:
			return `Forward port ${port.value ?? 25565}${bedrock.value ? ` (and ${bedrockPortLabel.value} for Bedrock)` : ''} on your router so people outside your home can join.`
	}
})

const bedrockPortLabel = computed(() => '19132')

const worldOptions = computed<ComboboxOption<string>[]>(() =>
	singleplayerWorlds.value.map((w) => ({
		value: `${w.instance_id}/${w.path}`,
		label: w.name,
		subLabel: w.instance_id,
	})),
)

const singleplayerWorlds = computed(() =>
	worlds.value.filter(
		(w): w is WorldWithInstance & { type: 'singleplayer'; path: string } =>
			w.type === 'singleplayer',
	),
)

const nextDisabled = computed(() => {
	switch (step.value) {
		case 'modpack':
			return !packVersion.value
		case 'instance':
			return !instancePlan.value
		case 'version':
			return !gameVersion.value
		case 'settings':
			return (
				!name.value.trim() ||
				(worldSource.value === 'copy' && !worldKey.value) ||
				(bedrock.value && !bedrockSupport.value?.available)
			)
		case 'create':
			return creating.value || (needsEula(software.value) && !eula.value)
		default:
			return false
	}
})

const summary = computed(() => {
	const rows: [string, string][] = []
	if (isModpack.value && pack.value && packVersion.value) {
		rows.push(['Modpack', `${pack.value.title} ${packVersion.value.version_number}`])
	}
	if (isInstance.value && instance.value && instancePlan.value) {
		rows.push(['From instance', `${instance.value.name}, ${instancePlan.value.files.length} mods`])
	}
	rows.push(['Software', `${entry.value.name}${variantLabel.value} ${gameVersion.value}`])
	if (java.value?.major) {
		rows.push(['Java', `Java ${java.value.major} (separate from your game)`])
	}
	rows.push(['Memory', `${memoryMb.value / 1024} GB`])
	rows.push(['Who can join', `${WHO_LABELS[who.value]}, port ${port.value ?? 25565}`])
	if (existingFolder.value) {
		rows.push(['World', 'Its own world and settings'])
	} else if (showProperties.value) {
		rows.push([
			'World',
			worldSource.value === 'copy'
				? `Copy of ${selectedWorld.value?.name ?? 'a singleplayer world'}`
				: `New ${gamemode.value} world, ${difficulty.value}`,
		])
	}
	rows.push([
		'Location',
		existingFolder.value ?? storagePath(serverLocation.value ?? defaultLocations.value?.servers),
	])
	rows.push([
		'Auto backups',
		autoBackups.value
			? `${backupIntervalSentence(backupInterval.value)}, keeps ${backupKeep.value}`
			: 'Off',
	])
	rows.push([
		'Bedrock players',
		bedrock.value ? (software.value === 'pumpkin' ? 'On' : 'On, with Geyser + Floodgate') : 'Off',
	])
	return rows
})

const variantLabel = computed(() => {
	const variant = entry.value.variants?.find((v) => v.id === software.value)
	return variant ? ` (${variant.label})` : ''
})

const selectedWorld = computed(() =>
	singleplayerWorlds.value.find((w) => `${w.instance_id}/${w.path}` === worldKey.value),
)

const isWindows = navigator.userAgent.includes('Windows')

/** Adds a server that already exists on this PC, using its folder where it is. */
async function addExisting() {
	importError.value = null
	const folder = await pickDirectory('Pick your server’s folder').catch(() => null)
	if (!folder) return
	importing.value = true
	try {
		const found = await localServers.detectExisting(folder)
		pack.value = null
		instance.value = null
		instancePlan.value = null
		existingFolder.value = found.folder
		name.value = found.name
		if (found.port) port.value = found.port
		if (!found.software) {
			step.value = 'more'
			return
		}
		software.value = found.software
		step.value = 'version'
		await loadVersions()
		if (found.game_version && versions.value.some((v) => v.id === found.game_version)) {
			gameVersion.value = found.game_version
		}
	} catch (error) {
		importError.value = errorText(error)
	} finally {
		importing.value = false
	}
}

function open() {
	existingFolder.value = null
	importError.value = null
	step.value = 'software'
	software.value = 'paper'
	category.value = 'plugins'
	search.value = ''
	pack.value = null
	packVersions.value = []
	packVersionId.value = ''
	instance.value = null
	instancePlan.value = null
	name.value = ''
	who.value = 'home'
	gamemode.value = 'survival'
	difficulty.value = 'normal'
	worldSource.value = 'new'
	worldKey.value = ''
	seed.value = ''
	bedrock.value = false
	serverLocation.value = null
	backupsLocation.value = null
	autoBackups.value = false
	backupInterval.value = 24
	backupKeep.value = 5
	eula.value = false
	createError.value = null
	modal.value?.show()
	getMaxMemory()
		.then((kib) => (pcMemoryMb.value = Math.round(kib / 1024)))
		.catch(() => undefined)
	localServers
		.defaultLocations()
		.then((value) => (defaultLocations.value = value))
		.catch(() => undefined)
	localServers
		.suggestPort()
		.then((p) => (port.value = p))
		.catch(() => (port.value = 25565))
}

function pickSoftware(id: LocalServerSoftware) {
	software.value = id
	pack.value = null
	instance.value = null
	instancePlan.value = null
}

async function loadVersions() {
	versionsLoading.value = true
	versionsError.value = null
	versions.value = []
	try {
		versions.value = await localServers.versions(software.value)
		gameVersion.value = newestStable.value ?? ''
	} catch (error) {
		versionsError.value = errorText(error)
	} finally {
		versionsLoading.value = false
	}
}

const javaCache = new Map<string, Promise<LocalJavaInfo>>()
const bedrockCache = new Map<string, Promise<LocalBedrockSupport>>()

function cached<T>(cache: Map<string, Promise<T>>, key: string, load: () => Promise<T>) {
	let entry = cache.get(key)
	if (!entry) {
		entry = load()
		entry.catch(() => cache.delete(key))
		cache.set(key, entry)
	}
	return entry
}

watch([software, gameVersion], ([id, version]) => {
	if (!version) return
	const key = `${id}:${version}`
	const current = () => software.value === id && gameVersion.value === version
	cached(javaCache, key, () => localServers.javaInfo(id, version))
		.then((info) => {
			if (current()) java.value = info
		})
		.catch(() => undefined)
	cached(bedrockCache, key, () => localServers.bedrockSupport(id, version))
		.then((support) => {
			if (!current()) return
			bedrockSupport.value = support
			if (!support.available) bedrock.value = false
		})
		.catch(() => undefined)
})

const versionOptions = computed<ComboboxOption<string>[]>(() =>
	versions.value.map((version) => ({
		value: version.id,
		label: version.id,
		subLabel: version.stable ? undefined : 'Test version',
	})),
)

const PACK_LOADERS = ['neoforge', 'fabric', 'quilt', 'forge']
const LOADER_NAMES: Record<string, string> = {
	neoforge: 'NeoForge',
	fabric: 'Fabric',
	quilt: 'Quilt',
	forge: 'Forge',
}

async function pickPack(hit: PackHit) {
	pack.value = hit
	packVersions.value = []
	packVersionId.value = ''
	packVersionsLoading.value = true
	try {
		const response = await fetch(`${LABRINTH}/project/${hit.project_id}/version`)
		const list = response.ok ? ((await response.json()) as PackVersion[]) : []
		packVersions.value = list.filter(
			(v) =>
				v.loaders.some((l) => PACK_LOADERS.includes(l)) &&
				v.files.some((f) => f.filename.endsWith('.mrpack')),
		)
		packVersionId.value = packVersions.value[0]?.id ?? ''
	} catch {
		packVersions.value = []
	} finally {
		packVersionsLoading.value = false
	}
}

const packVersionOptions = computed<ComboboxOption<string>[]>(() =>
	packVersions.value.map((version) => ({
		value: version.id,
		label: version.version_number,
		subLabel: [
			version.game_versions[0] ? `Minecraft ${version.game_versions[0]}` : null,
			...version.loaders.filter((l) => PACK_LOADERS.includes(l)).map((l) => LOADER_NAMES[l]),
		]
			.filter(Boolean)
			.join(' · '),
	})),
)

function applyPackVersion() {
	const version = packVersion.value
	if (!version) return
	const loader = PACK_LOADERS.find((l) => version.loaders.includes(l)) ?? 'fabric'
	software.value = loader as LocalServerSoftware
	gameVersion.value = version.game_versions[0] ?? ''
	if (!name.value.trim()) name.value = pack.value?.title ?? ''
}

async function loadWorlds() {
	if (worlds.value.length) return
	worlds.value = await get_recent_worlds(100, ['normal', 'favorite', 'hidden']).catch(() => [])
}

function suggestedMemory() {
	if (
		isModpack.value ||
		isInstance.value ||
		software.value === 'neoforge' ||
		software.value === 'forge'
	)
		return 6144
	if (software.value === 'velocity') return 1024
	if (software.value === 'pumpkin') return 1024
	return 4096
}

function goNext() {
	switch (step.value) {
		case 'software':
		case 'more':
			step.value = 'version'
			loadVersions()
			break
		case 'modpack':
			applyPackVersion()
			memoryMb.value = Math.min(suggestedMemory(), maxMemoryMb.value)
			step.value = 'settings'
			break
		case 'instance':
			applyInstance()
			memoryMb.value = Math.min(suggestedMemory(), maxMemoryMb.value)
			step.value = 'settings'
			break
		case 'version':
			if (!name.value.trim()) name.value = `${entry.value.name} server`
			memoryMb.value = Math.min(suggestedMemory(), maxMemoryMb.value)
			step.value = 'settings'
			break
		case 'settings':
			step.value = 'storage'
			break
		case 'storage':
			step.value = 'create'
			break
		case 'create':
			create()
			break
	}
}

function goBack() {
	switch (step.value) {
		case 'more':
		case 'modpack':
		case 'instance':
			step.value = 'software'
			pack.value = null
			instance.value = null
			instancePlan.value = null
			existingFolder.value = null
			break
		case 'version':
			step.value = 'software'
			existingFolder.value = null
			break
		case 'settings':
			step.value = isModpack.value ? 'modpack' : isInstance.value ? 'instance' : 'version'
			break
		case 'storage':
			step.value = 'settings'
			break
		case 'create':
			step.value = 'storage'
			break
	}
}

async function openInstances() {
	step.value = 'instance'
	pack.value = null
	if (instances.value.length) return
	instancesLoading.value = true
	instances.value = await listInstances()
		.then((list) =>
			list
				.filter((i) => i.install_stage === 'installed')
				.sort((a, b) => String(b.last_played ?? '').localeCompare(String(a.last_played ?? ''))),
		)
		.catch(() => [])
	instancesLoading.value = false
}

async function pickInstance(picked: GameInstance) {
	instance.value = picked
	instancePlan.value = null
	instancePlanLoading.value = true
	try {
		const projects = await get_projects(picked.id)
		const mods = Object.entries(projects).filter(
			([path, file]) => path.startsWith('mods/') && file.enabled && path.endsWith('.jar'),
		)
		const ids = [
			...new Set(
				mods.map(([, file]) => file.metadata?.project_id).filter((id): id is string => !!id),
			),
		]
		const sides = new Map<string, { title: string; server_side: string }>()
		for (let i = 0; i < ids.length; i += 100) {
			const chunk = ids.slice(i, i + 100)
			const response = await fetch(
				`${LABRINTH}/projects?ids=${encodeURIComponent(JSON.stringify(chunk))}`,
			)
			if (!response.ok) continue
			for (const project of (await response.json()) as {
				id: string
				title: string
				server_side: string
			}[])
				sides.set(project.id, project)
		}
		const files: string[] = []
		const clientOnly: string[] = []
		let unknownMods = 0
		for (const [path, file] of mods) {
			const project = file.metadata ? sides.get(file.metadata.project_id) : undefined
			if (project?.server_side === 'unsupported') {
				clientOnly.push(project.title)
				continue
			}
			if (!project) unknownMods++
			files.push(path)
		}
		instancePlan.value = {
			files,
			folders: INSTANCE_FOLDERS,
			serverMods: files.length - unknownMods,
			unknownMods,
			clientOnly,
		}
	} catch (error) {
		createError.value = errorText(error)
	} finally {
		instancePlanLoading.value = false
	}
}

function applyInstance() {
	const picked = instance.value
	if (!picked) return
	software.value = picked.loader === 'vanilla' ? 'vanilla' : (picked.loader as LocalServerSoftware)
	gameVersion.value = picked.game_version
	if (!name.value.trim()) name.value = picked.name
}

function openModpacks() {
	modal.value?.hide()
	router.push(LOCAL_SETUP_BROWSE)
}

function resumeWithPickedModpack() {
	if (route.query[LOCAL_SETUP_QUERY] !== 'resume') return
	const picked = pickedModpack.value
	pickedModpack.value = null
	router.replace({ query: {} })
	if (!picked) return
	open()
	step.value = 'modpack'
	pickPack(picked)
}

const memoryGb = computed({
	get: () => memoryMb.value / 1024,
	set: (gb: number) => (memoryMb.value = Math.round(gb * 2) * 512),
})

const maxMemoryMb = computed(() =>
	Math.max(1024, Math.floor((pcMemoryMb.value * 0.75) / 512) * 512),
)

async function create() {
	creating.value = true
	createError.value = null
	try {
		const properties: Record<string, string> = {}
		if (showProperties.value) {
			properties.gamemode = gamemode.value
			properties.difficulty = difficulty.value
			if (seed.value.trim()) properties['level-seed'] = seed.value.trim()
			if (who.value === 'pc') properties['server-ip'] = '127.0.0.1'
		}
		let worldFrom: string | null = null
		if (showProperties.value && worldSource.value === 'copy' && selectedWorld.value) {
			const instanceDir = await get_full_path(selectedWorld.value.instance_id)
			worldFrom = `${instanceDir}/saves/${selectedWorld.value.path}`
		}
		const file = packVersion.value?.files.find((f) => f.primary) ?? packVersion.value?.files[0]
		const info = await localServers.create({
			name: name.value.trim(),
			software: software.value,
			game_version: gameVersion.value,
			memory_mb: memoryMb.value,
			port: port.value ?? undefined,
			accept_eula: eula.value,
			properties,
			bedrock: bedrock.value,
			world_from: worldFrom,
			instance:
				isInstance.value && instance.value && instancePlan.value
					? {
							path: await get_full_path(instance.value.id),
							files: instancePlan.value.files,
							folders: instancePlan.value.folders,
						}
					: null,
			location: serverLocation.value,
			existing: existingFolder.value,
			backups_location: autoBackups.value ? backupsLocation.value : null,
			loader_version:
				isInstance.value && instance.value?.loader !== 'vanilla'
					? (instance.value?.loader_version ?? null)
					: null,
			modpack:
				isModpack.value && file
					? {
							url: file.url,
							project_id: pack.value?.project_id,
							version_id: packVersion.value?.id,
							title: pack.value?.title,
						}
					: null,
		})
		if (autoBackups.value) {
			await localBackups
				.setAuto(info.id, backupKeep.value, backupInterval.value)
				.catch(() => undefined)
		}
		modal.value?.hide()
		await queryClient.invalidateQueries({ queryKey: ['local-servers'] })
		await router.push(`/hosting/manage/${makeLocalServerId(info.id)}`)
	} catch (error) {
		createError.value = errorText(error)
	} finally {
		creating.value = false
	}
}

function errorText(error: unknown) {
	return (
		(error as { message?: string })?.message ??
		(error instanceof Error ? error.message : String(error))
	)
}

const onRequest = () => open()
onMounted(() => {
	window.addEventListener('studio:create-local-server', onRequest)
	resumeWithPickedModpack()
})
watch(() => route.query[LOCAL_SETUP_QUERY], resumeWithPickedModpack)
onBeforeUnmount(() => window.removeEventListener('studio:create-local-server', onRequest))
</script>

<template>
	<NewModal
		ref="modal"
		width="58rem"
		max-width="calc(100vw - 2rem)"
		max-content-height="72vh"
		scrollable
	>
		<template #title>
			<div class="flex w-full min-w-0 flex-wrap items-center gap-3">
				<span
					class="inline-flex h-6 items-center gap-1.5 rounded-full border border-solid border-blue/40 bg-highlight-blue px-2.5 text-xs font-semibold text-blue"
				>
					<MonitorIcon class="size-3.5" aria-hidden="true" />
					This PC
				</span>
				<span class="text-lg font-bold text-contrast">New server on this PC</span>
			</div>
		</template>
		<template #header-actions>
			<ol class="m-0 hidden list-none items-center gap-2 p-0 lg:flex" aria-label="Steps">
				<template v-for="(label, index) in STEPS" :key="label">
					<li class="flex items-center gap-2 text-sm font-semibold">
						<span
							class="grid size-6 place-items-center rounded-full text-xs"
							:class="
								index <= stepIndex ? 'bg-brand text-brand-inverted' : 'bg-surface-4 text-secondary'
							"
						>
							<CheckIcon v-if="index < stepIndex" class="size-3.5" />
							<template v-else>{{ index + 1 }}</template>
						</span>
						<span :class="index <= stepIndex ? 'text-contrast' : 'text-secondary'">{{
							label
						}}</span>
					</li>
					<li v-if="index < STEPS.length - 1" class="h-px w-3 bg-surface-5" aria-hidden="true"></li>
				</template>
			</ol>
		</template>

		<div class="flex flex-col gap-4">
			<!-- L1: software -->
			<template v-if="step === 'software'">
				<h3 class="m-0 text-base font-bold text-contrast">What do you want to run?</h3>
				<div class="grid grid-cols-2 gap-2.5 md:grid-cols-4">
					<button
						v-for="pick in FEATURED"
						:key="pick.id"
						class="pick-card flex cursor-pointer flex-col gap-3 rounded-2xl p-4 text-left"
						:class="{ selected: software === pick.id && !isModpack }"
						@click="pickSoftware(pick.id)"
						@dblclick="goNext"
					>
						<span class="flex items-center gap-2.5">
							<SoftwareLogo :logo="softwareEntry(pick.id).logo" :size="40" />
							<span v-if="pick.tag" class="tag-chip">{{ pick.tag }}</span>
						</span>
						<span class="flex flex-col">
							<span class="text-xs font-semibold uppercase tracking-wide text-secondary">
								{{ pick.goal }}
							</span>
							<span class="text-[17px] font-bold text-contrast">{{
								softwareEntry(pick.id).name
							}}</span>
							<span class="mt-1 text-[13px] leading-snug text-secondary">
								{{ softwareEntry(pick.id).line }}
							</span>
						</span>
					</button>
				</div>
				<div class="grid gap-2.5 md:grid-cols-2">
					<div
						class="flex items-center gap-3.5 rounded-2xl border border-solid border-surface-4 bg-surface-2 px-4 py-3.5"
					>
						<span
							class="grid size-10 shrink-0 place-items-center rounded-[10px] bg-gradient-to-br from-brand to-purple text-white"
						>
							<PlusIcon class="size-5" />
						</span>
						<span class="flex min-w-0 flex-1 flex-col">
							<span class="font-bold text-contrast">From a modpack</span>
							<span class="text-[13px] text-secondary">Browse Modrinth modpacks.</span>
						</span>
						<Button @click="openModpacks">Browse modpacks</Button>
					</div>
					<div
						class="flex items-center gap-3.5 rounded-2xl border border-solid border-surface-4 bg-surface-2 px-4 py-3.5"
					>
						<span
							class="grid size-10 shrink-0 place-items-center rounded-[10px] bg-gradient-to-br from-blue to-[#1d4f8a] text-white"
						>
							<BoxIcon class="size-5" />
						</span>
						<span class="flex min-w-0 flex-1 flex-col">
							<span class="font-bold text-contrast">From one of your instances</span>
							<span class="text-[13px] text-secondary"
								>Same mods and version as an instance you play.</span
							>
						</span>
						<Button @click="openInstances">Pick instance</Button>
					</div>
				</div>
				<button
					class="mx-auto flex cursor-pointer items-center gap-2 rounded-xl border-0 bg-transparent px-3.5 py-2 text-sm font-semibold text-primary hover:bg-surface-4"
					@click="step = 'more'"
				>
					More server software
					<span class="font-medium text-secondary">
						· Purpur, Forge, Quilt, mods + plugins, Pumpkin and more
					</span>
					<ChevronDownIcon class="size-4" />
				</button>
			</template>

			<!-- L1b/L1c: all server software -->
			<template v-else-if="step === 'more'">
				<div class="flex flex-wrap items-center gap-3">
					<button
						class="flex cursor-pointer items-center gap-1 border-0 bg-transparent p-0 text-sm font-semibold text-primary hover:text-contrast"
						@click="goBack"
					>
						<ChevronLeftIcon class="size-4" /> Back
					</button>
					<h3 class="m-0 text-base font-bold text-contrast">All server software</h3>
					<Input
						v-model="search"
						:icon="SearchIcon"
						type="search"
						placeholder="Search…"
						wrapper-class="ml-auto w-60"
					/>
				</div>
				<div class="flex gap-4">
					<nav class="flex w-48 shrink-0 flex-col gap-0.5" aria-label="Categories">
						<button
							v-for="(label, key) in CATEGORY_NAMES"
							:key="key"
							class="flex cursor-pointer items-center justify-between rounded-[10px] border-0 px-3 py-2 text-left text-sm font-semibold"
							:class="
								category === key && !search
									? 'bg-surface-4 text-contrast'
									: 'bg-transparent text-secondary hover:text-primary'
							"
							@click="((category = key), (search = ''))"
						>
							<span>{{ label }}</span>
							<span class="text-xs text-secondary">{{ categoryCounts[key] }}</span>
						</button>
					</nav>
					<div class="flex min-h-[20rem] min-w-0 flex-1 flex-col gap-1">
						<button
							v-for="item in moreEntries"
							:key="item.id"
							class="software-row flex cursor-pointer items-center gap-3.5 rounded-[14px] px-3.5 py-3 text-left"
							:class="{
								selected: item.id === software || item.variants?.some((v) => v.id === software),
							}"
							@click="pickSoftware(item.id)"
							@dblclick="goNext"
						>
							<SoftwareLogo :logo="item.logo" :size="40" />
							<span class="flex min-w-0 flex-1 flex-col">
								<span class="text-[15px] font-semibold text-contrast">{{ item.name }}</span>
								<span class="mt-0.5 text-[13px] text-secondary">{{ item.line }}</span>
							</span>
							<span class="flex shrink-0 gap-1.5">
								<template v-if="item.variants">
									<span
										v-for="variant in item.variants"
										:key="variant.id"
										role="button"
										tabindex="0"
										class="variant-chip"
										:class="{ active: software === variant.id }"
										@click.stop="pickSoftware(variant.id)"
										@keydown.enter.stop="pickSoftware(variant.id)"
									>
										{{ variant.label }}
									</span>
								</template>
								<span v-for="tag in item.tags" v-else :key="tag" class="variant-chip">{{
									tag
								}}</span>
							</span>
						</button>
						<div
							v-if="category === 'hybrid' && !search"
							class="mt-2 flex items-start gap-2.5 rounded-xl bg-surface-2 px-3 py-2.5 text-[12.5px] leading-snug text-secondary"
						>
							<InfoIcon class="mt-px size-4 shrink-0" />
							Mixing mods and plugins works for most setups, but some combinations can break. Only
							pick these if you really need both.
						</div>
						<p v-if="moreEntries.length === 0" class="m-0 p-3 text-secondary">
							Nothing matches "{{ search }}".
						</p>
					</div>
				</div>
			</template>

			<!-- Modpacks -->
			<template v-else-if="step === 'instance'">
				<div class="grid gap-5 md:grid-cols-[1fr_19rem]">
					<div class="flex min-h-[18rem] flex-col gap-2">
						<h3 class="m-0 text-base font-bold text-contrast">Which instance?</h3>
						<div v-if="instancesLoading" class="flex items-center gap-2 text-secondary">
							<SpinnerIcon class="size-5 animate-spin" /> Looking up your instances...
						</div>
						<p v-else-if="!instances.length" class="m-0 text-secondary">
							You don't have any instances yet.
						</p>
						<button
							v-for="item in instances"
							:key="item.id"
							class="software-row flex cursor-pointer items-center gap-3 rounded-[14px] px-3.5 py-2.5 text-left"
							:class="{ selected: instance?.id === item.id }"
							@click="pickInstance(item)"
						>
							<img
								v-if="getInstanceIconUrl(item.icon_path)"
								:src="getInstanceIconUrl(item.icon_path) ?? undefined"
								alt=""
								class="size-10 shrink-0 rounded-[10px] object-cover"
							/>
							<span
								v-else
								class="grid size-10 shrink-0 place-items-center rounded-[10px] bg-surface-4"
							>
								<BoxIcon class="size-5 text-secondary" />
							</span>
							<span class="flex min-w-0 flex-1 flex-col">
								<span class="truncate font-semibold text-contrast">{{ item.name }}</span>
								<span class="text-[13px] capitalize text-secondary"
									>{{ item.loader }} {{ item.game_version }}</span
								>
							</span>
						</button>
					</div>
					<aside
						class="flex flex-col gap-3 rounded-2xl border border-solid border-surface-4 bg-surface-2 p-4"
					>
						<template v-if="!instance">
							<span class="font-bold text-contrast">What gets copied</span>
							<span class="text-sm text-secondary">Pick an instance to see what comes along.</span>
						</template>
						<div v-else-if="instancePlanLoading" class="flex items-center gap-2 text-secondary">
							<SpinnerIcon class="size-5 animate-spin" /> Checking its mods...
						</div>
						<template v-else-if="instancePlan">
							<span class="font-bold text-contrast">What gets copied</span>
							<ul class="m-0 flex list-none flex-col gap-2 p-0 text-sm text-primary">
								<li class="flex gap-2">
									<CheckIcon class="mt-0.5 size-4 shrink-0 text-brand" />
									<span class="capitalize">{{ instance.loader }} {{ instance.game_version }}</span>
								</li>
								<li v-if="instancePlan.files.length" class="flex gap-2">
									<CheckIcon class="mt-0.5 size-4 shrink-0 text-brand" />
									{{ instancePlan.files.length }} mods that work on servers
								</li>
								<li class="flex gap-2">
									<CheckIcon class="mt-0.5 size-4 shrink-0 text-brand" />
									Mod settings (the config folder)
								</li>
							</ul>
							<p v-if="instancePlan.unknownMods" class="m-0 text-xs text-secondary">
								{{ instancePlan.unknownMods }} of them aren't on Modrinth, so Sylvite can't check
								them. Remove them from the Content tab if the server won't start.
							</p>
							<template v-if="instancePlan.clientOnly.length">
								<hr class="m-0 border-0 border-t border-solid border-surface-4" />
								<span class="font-bold text-contrast">Left out</span>
								<span class="text-sm text-secondary"
									>{{ instancePlan.clientOnly.length }} mods only for your screen, like
									{{ instancePlan.clientOnly.slice(0, 3).join(', ') }}.</span
								>
							</template>
							<span class="text-xs text-secondary">The instance itself isn't changed.</span>
							<p v-if="instance.loader === 'vanilla'" class="m-0 text-sm text-secondary">
								No mods, so this is the same as picking Vanilla.
							</p>
						</template>
					</aside>
				</div>
			</template>

			<template v-else-if="step === 'modpack' && pack">
				<div class="flex flex-col gap-4">
					<div class="flex items-center gap-3.5 rounded-2xl bg-surface-2 px-4 py-3.5">
						<img
							v-if="pack.icon_url"
							:src="pack.icon_url"
							alt=""
							class="size-12 shrink-0 rounded-xl object-cover"
						/>
						<span class="flex min-w-0 flex-1 flex-col">
							<span class="font-bold text-contrast">{{ pack.title }}</span>
							<span class="line-clamp-2 text-[13px] text-secondary">{{ pack.description }}</span>
						</span>
						<Button @click="openModpacks">Pick another</Button>
					</div>
					<div class="flex flex-col gap-1.5">
						<span class="font-semibold text-contrast">Modpack version</span>
						<div v-if="packVersionsLoading" class="flex items-center gap-2 text-secondary">
							<SpinnerIcon class="size-5 animate-spin" /> Looking up versions...
						</div>
						<Combobox
							v-else-if="packVersions.length"
							v-model="packVersionId"
							:options="packVersionOptions"
							searchable
							search-placeholder="Search versions"
							:max-height="320"
						/>
					</div>
					<p v-if="!packVersionsLoading && !packVersions.length" class="m-0 text-secondary">
						This modpack has no version Sylvite can run as a server.
					</p>
					<p v-else class="m-0 text-sm text-secondary">
						Sylvite installs the modpack's server files and the exact loader it needs. Mods that
						only work in the game, not on servers, are left out.
					</p>
				</div>
			</template>

			<!-- L2: version -->
			<template v-else-if="step === 'version'">
				<div class="grid gap-5 md:grid-cols-[1fr_18rem]">
					<div class="flex flex-col gap-5">
						<div class="flex flex-col gap-2">
							<h3 class="m-0 text-base font-bold text-contrast">Minecraft version</h3>
							<div v-if="versionsLoading" class="flex items-center gap-2 text-secondary">
								<SpinnerIcon class="size-5 animate-spin" /> Looking up versions...
							</div>
							<p v-else-if="versionsError" class="m-0 text-red">
								Couldn't load versions: {{ versionsError }}
							</p>
							<div v-else class="flex flex-wrap items-center gap-2">
								<button
									v-for="version in quickVersions"
									:key="version.id"
									class="version-chip"
									:class="{ selected: gameVersion === version.id }"
									@click="gameVersion = version.id"
								>
									{{ version.id }}
									<span
										v-if="version.id === newestStable"
										class="text-[11px] font-semibold text-brand"
										>Latest</span
									>
								</button>
								<Combobox
									class="w-48"
									:model-value="gameVersion"
									:options="versionOptions"
									:display-value="
										quickVersions.some((v) => v.id === gameVersion) ? 'Other versions' : gameVersion
									"
									searchable
									search-placeholder="Search versions"
									:max-height="320"
									aria-label="Other versions"
									@update:model-value="(value) => value && (gameVersion = value)"
								/>
							</div>
						</div>
					</div>
					<aside
						class="flex flex-col gap-3 rounded-2xl border border-solid border-surface-4 bg-surface-2 p-4"
					>
						<div class="flex flex-col gap-1.5">
							<span class="font-bold text-contrast">Java</span>
							<template v-if="software === 'pumpkin'">
								<span class="text-sm text-secondary">Pumpkin doesn't need Java.</span>
							</template>
							<template v-else-if="java?.major">
								<span class="text-sm text-secondary">
									{{ gameVersion }} needs Java {{ java.major }}. Sylvite downloads it for this
									server and keeps it separate from your game's Java.
								</span>
								<span
									class="flex items-center gap-1.5 text-sm font-semibold"
									:class="java.installed ? 'text-green' : 'text-secondary'"
								>
									<CheckIcon v-if="java.installed" class="size-4" />
									{{
										java.installed
											? `Java ${java.major} is already installed`
											: `Java ${java.major} will be downloaded`
									}}
								</span>
							</template>
							<span v-else class="text-sm text-secondary">Checking which Java it needs…</span>
						</div>
						<hr class="m-0 border-0 border-t border-solid border-surface-4" />
						<div class="flex flex-col gap-1">
							<span class="font-bold text-contrast">Download from</span>
							<span class="text-sm text-secondary">{{ entry.source }}</span>
						</div>
					</aside>
				</div>
			</template>

			<!-- L3: settings -->
			<template v-else-if="step === 'settings'">
				<div class="grid gap-x-6 gap-y-4 md:grid-cols-2">
					<label class="flex flex-col gap-1.5">
						<span class="font-semibold text-contrast">Name</span>
						<Input
							v-model="name"
							type="text"
							placeholder="Survival with friends"
							wrapper-class="w-full"
						/>
					</label>
					<div class="flex flex-col gap-1.5">
						<span class="font-semibold text-contrast">Memory</span>
						<Slider
							v-model="memoryGb"
							:min="1"
							:max="maxMemoryMb / 1024"
							:step="0.5"
							unit="GB"
							aria-label="Memory"
						/>
						<span class="text-xs text-secondary">{{ memoryHint }}</span>
					</div>
					<div class="flex flex-col gap-1.5">
						<span class="font-semibold text-contrast">Who can join</span>
						<Chips
							v-model="who"
							:items="['pc', 'home', 'anyone'] as Who[]"
							:format-label="(item: Who) => WHO_LABELS[item]"
							:capitalize="false"
							hide-checkmark-icon
							size="small"
						/>
						<span class="text-xs text-secondary">{{ whoHint }}</span>
					</div>
					<label class="flex flex-col gap-1.5">
						<span class="font-semibold text-contrast">Port</span>
						<Input
							:model-value="port === null ? '' : String(port)"
							type="number"
							wrapper-class="w-36"
							@update:model-value="port = Number($event) || null"
						/>
						<span class="text-xs text-secondary"
							>Free. Pick another one if a program already uses it.</span
						>
					</label>
					<template v-if="showProperties && !existingFolder">
						<div class="flex flex-col gap-1.5">
							<span class="font-semibold text-contrast">Game mode</span>
							<Chips v-model="gamemode" :items="[...GAMEMODES]" hide-checkmark-icon size="small" />
						</div>
						<div class="flex flex-col gap-1.5">
							<span class="font-semibold text-contrast">Difficulty</span>
							<Chips
								v-model="difficulty"
								:items="[...DIFFICULTIES]"
								hide-checkmark-icon
								size="small"
							/>
						</div>
						<div class="flex flex-col gap-1.5">
							<span class="font-semibold text-contrast">World</span>
							<Chips
								v-model="worldSource"
								:items="['new', 'copy'] as ('new' | 'copy')[]"
								:format-label="
									(item: string) => (item === 'new' ? 'New world' : 'Copy a singleplayer world')
								"
								:capitalize="false"
								hide-checkmark-icon
								size="small"
								@update:model-value="$event === 'copy' && loadWorlds()"
							/>
							<Combobox
								v-if="worldSource === 'copy'"
								v-model="worldKey"
								:options="worldOptions"
								placeholder="Pick a world"
								searchable
								search-placeholder="Search worlds"
								:max-height="320"
							/>
						</div>
						<label v-if="worldSource === 'new'" class="flex flex-col gap-1.5">
							<span class="font-semibold text-contrast">
								Seed <span class="font-normal text-secondary">(optional)</span>
							</span>
							<Input v-model="seed" type="text" placeholder="Random" wrapper-class="w-full" />
						</label>
					</template>
				</div>
				<div
					class="flex items-center gap-3.5 rounded-2xl border border-solid p-4"
					:class="bedrock ? 'border-brand/50 bg-brand-highlight' : 'border-surface-4 bg-surface-2'"
				>
					<img :src="geyserLogo" alt="" class="size-10 shrink-0 rounded-[10px]" />
					<span class="flex min-w-0 flex-1 flex-col">
						<span class="font-bold text-contrast">
							Let Bedrock players join
							<span class="font-normal text-secondary">· phones, consoles, Windows Bedrock</span>
						</span>
						<span class="text-[13px] text-secondary">
							<template v-if="bedrockSupport && !bedrockSupport.available">
								{{ bedrockSupport.reason }}
							</template>
							<template v-else>
								{{
									software === 'pumpkin'
										? 'Uses Pumpkin’s built-in Bedrock support.'
										: 'Adds Geyser and Floodgate for you.'
								}}
								Bedrock players join on port 19132 (or the next free one), no Java account needed.
							</template>
						</span>
					</span>
					<Toggle
						v-model="bedrock"
						:disabled="!bedrockSupport?.available"
						aria-label="Let Bedrock players join"
					/>
				</div>
				<p class="m-0 text-sm text-secondary">
					<template v-if="showProperties">
						More settings (whitelist, max players, view distance...) are in the server's Properties
						tab after creating it.
					</template>
					<template v-else>More settings are in the server's files after creating it.</template>
				</p>
			</template>

			<template v-else-if="step === 'storage'">
				<div class="flex flex-col gap-2.5">
					<template v-if="existingFolder">
						<div class="flex flex-col gap-1">
							<span class="text-lg font-semibold text-contrast">Server location</span>
							<span class="text-secondary">
								The server stays where it is. You can move it later in the server's settings.
							</span>
						</div>
						<Input :model-value="existingFolder" readonly aria-label="Server location" />
					</template>
					<template v-else>
						<div class="flex flex-col gap-1">
							<span class="flex items-center gap-1.5 text-lg font-semibold text-contrast">
								Server location
								<DefaultFolderHint v-if="!serverLocation" kind="server" />
							</span>
							<span class="text-secondary">
								The server gets its own folder in here, called “{{ folderName }}”. Pick another disk
								if this one is full. You can move it later in the server's settings.
							</span>
						</div>
						<FolderLocationField
							mode="pick"
							label="Server location"
							:path="serverLocation ?? defaultLocations?.servers ?? ''"
							:custom="!!serverLocation"
							@update:path="setLocation('server', $event)"
							@browse="chooseLocation('server')"
							@reset="useDefaultLocation('server')"
						/>
					</template>
				</div>
				<div
					class="flex flex-col gap-4 rounded-2xl border border-solid border-surface-4 bg-surface-2 p-4"
				>
					<div class="flex items-center justify-between gap-4">
						<span class="flex flex-col gap-1">
							<span class="text-lg font-semibold text-contrast">Automatic backups</span>
							<span class="text-secondary">
								Backs up the server while it runs. You can always make a backup by hand.
							</span>
						</span>
						<Toggle v-model="autoBackups" aria-label="Automatic backups" />
					</div>
					<template v-if="autoBackups">
						<div class="flex flex-col gap-2.5">
							<span class="font-semibold text-contrast">How often</span>
							<SegmentedControl
								v-model="backupInterval"
								:items="BACKUP_INTERVALS"
								:format-label="formatBackupInterval"
								aria-label="How often"
								equal-width
							/>
						</div>
						<div class="flex flex-col gap-2.5">
							<span class="font-semibold text-contrast">Backups to keep</span>
							<Slider
								v-model="backupKeep"
								:min="1"
								:max="20"
								:step="1"
								:snap-points="[5, 10]"
								:snap-range="1"
								aria-label="Backups to keep"
							/>
							<span class="text-xs text-secondary">
								The oldest one is replaced when they're all used. Each one is a full copy of the
								server.
							</span>
						</div>
						<div class="flex flex-col gap-2.5">
							<span class="flex items-center gap-1.5 font-semibold text-contrast">
								Backup location
								<DefaultFolderHint v-if="!backupsLocation" kind="backups" />
							</span>
							<FolderLocationField
								mode="pick"
								label="Backup location"
								:path="backupsLocation ?? defaultLocations?.backups ?? ''"
								:custom="!!backupsLocation"
								@update:path="setLocation('backups', $event)"
								@browse="chooseLocation('backups')"
								@reset="useDefaultLocation('backups')"
							/>
						</div>
					</template>
				</div>
			</template>

			<!-- L4: create -->
			<template v-else>
				<div class="grid gap-5 md:grid-cols-[minmax(0,1fr)_20rem]">
					<div class="flex min-w-0 flex-col gap-3">
						<dl class="m-0 flex flex-col">
							<div
								v-for="[label, value] in summary"
								:key="label"
								class="flex gap-4 border-0 border-b border-solid border-surface-4 py-2.5"
							>
								<dt class="w-36 shrink-0 text-secondary">{{ label }}</dt>
								<dd class="m-0 min-w-0 font-semibold text-contrast [overflow-wrap:anywhere]">
									{{ value }}
								</dd>
							</div>
						</dl>
						<div
							v-if="needsEula(software)"
							class="rounded-xl border border-solid border-surface-4 bg-surface-2 p-3"
						>
							<div class="flex items-center gap-3">
								<Checkbox v-model="eula" description="I agree to the Minecraft EULA" />
								<span class="text-contrast">
									I agree to the
									<a
										href="https://www.minecraft.net/eula"
										target="_blank"
										rel="noopener"
										class="font-semibold text-brand hover:underline"
										>Minecraft EULA</a
									>. Every Minecraft server has to accept it.
								</span>
							</div>
						</div>
						<p v-if="createError" class="m-0 text-red">{{ createError }}</p>
					</div>
					<aside
						class="flex flex-col gap-2.5 rounded-2xl border border-solid border-surface-4 bg-surface-2 p-4"
					>
						<span class="flex items-center gap-2 font-bold text-contrast">
							<ShieldIcon class="size-4" /> Kept apart from your PC
						</span>
						<ul class="m-0 flex list-none flex-col gap-2 p-0 text-sm text-primary">
							<li class="flex gap-2">
								<CheckIcon class="mt-0.5 size-4 shrink-0 text-secondary" />
								{{
									isWindows
										? 'Its own folder for all its files'
										: 'Its own folder, nothing outside it is touched'
								}}
							</li>
							<li v-if="software !== 'pumpkin'" class="flex gap-2">
								<CheckIcon class="mt-0.5 size-4 shrink-0 text-secondary" />
								Its own Java, separate from your game
							</li>
							<li class="flex gap-2">
								<CheckIcon class="mt-0.5 size-4 shrink-0 text-secondary" />
								Can't use more memory than you gave it
							</li>
							<li class="flex gap-2">
								<CheckIcon class="mt-0.5 size-4 shrink-0 text-secondary" />
								Stops cleanly when you quit Sylvite
							</li>
							<li class="flex gap-2">
								<CheckIcon class="mt-0.5 size-4 shrink-0 text-secondary" />
								Backups whenever you want, from the Backups tab
							</li>
						</ul>
					</aside>
				</div>
			</template>
		</div>

		<template #actions>
			<div class="flex w-full flex-wrap items-center gap-2">
				<Button v-if="step !== 'software' && step !== 'more' && step !== 'modpack'" @click="goBack">
					Back
				</Button>
				<template v-else>
					<span v-if="importError" class="text-[13px] text-red">{{ importError }}</span>
					<span v-else class="text-[13px] text-secondary">
						You can add mods or plugins after the server is made.
					</span>
					<button
						v-if="step === 'software'"
						type="button"
						class="cursor-pointer border-0 bg-transparent p-0 text-[13px] font-semibold text-secondary underline-offset-2 hover:text-contrast hover:underline disabled:cursor-wait"
						:disabled="importing"
						@click="addExisting"
					>
						{{ importing ? 'Looking at the folder…' : 'Add an existing server' }}
					</button>
				</template>
				<Button class="ml-auto" @click="modal?.hide()">Cancel</Button>
				<Button type="colored" color="brand" :disabled="nextDisabled" @click="goNext">
					<SpinnerIcon v-if="creating" class="animate-spin" />
					{{ step === 'create' ? (creating ? 'Creating…' : 'Create server') : 'Next' }}
				</Button>
			</div>
		</template>
	</NewModal>
</template>

<style scoped>
.pick-card,
.software-row {
	border: 1px solid transparent;
	background: transparent;
	transition:
		border-color 0.12s,
		background-color 0.12s;
}

.pick-card {
	border-color: var(--surface-4, var(--color-button-bg));
	background: var(--surface-2, var(--color-raised-bg));
}

.pick-card:hover,
.software-row:hover {
	background: var(--surface-3, var(--color-button-bg));
}

.pick-card.selected,
.software-row.selected {
	border: 1.5px solid var(--color-brand);
	background: color-mix(in srgb, var(--color-brand) 9%, transparent);
}

.tag-chip {
	border-radius: 6px;
	padding: 2px 7px;
	font-size: 11px;
	font-weight: 600;
	color: var(--color-brand);
	background: color-mix(in srgb, var(--color-brand) 16%, transparent);
}

.variant-chip {
	border-radius: 6px;
	padding: 3px 8px;
	font-size: 11.5px;
	font-weight: 600;
	white-space: nowrap;
	color: var(--color-secondary);
	background: var(--surface-4, var(--color-button-bg));
}

.variant-chip[role='button'] {
	cursor: pointer;
}

.variant-chip.active {
	color: var(--color-brand);
	background: color-mix(in srgb, var(--color-brand) 16%, transparent);
}

.version-chip {
	display: inline-flex;
	align-items: center;
	gap: 6px;
	height: 2.25rem;
	padding: 0 12px;
	border-radius: 10px;
	border: 1px solid var(--surface-4, var(--color-button-bg));
	background: var(--surface-2, var(--color-raised-bg));
	color: var(--color-contrast);
	font-weight: 600;
	cursor: pointer;
}

.version-chip.selected {
	border: 1.5px solid var(--color-brand);
	background: color-mix(in srgb, var(--color-brand) 9%, transparent);
}
</style>

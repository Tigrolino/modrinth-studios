<!-- Disk usage of Sylvite's data: an overview bar for the whole drive, then every instance with its own bar. -->
<script setup>
import {
	ArchiveIcon,
	DatabaseIcon,
	FolderOpenIcon,
	MoreVerticalIcon,
	SettingsIcon,
	SpinnerIcon,
	TrashIcon,
} from '@modrinth/assets'
import {
	Avatar,
	Button,
	commonMessages,
	defineMessages,
	injectNotificationManager,
	SmartClickable,
	TeleportOverflowMenu,
	Toggle,
	useVIntl,
} from '@modrinth/ui'
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'

import ConfirmDeleteInstanceModal from '@/components/ui/modal/ConfirmDeleteInstanceModal.vue'
import { useStudioAppearance } from '@/composables/use-studio-appearance.ts'
import {
	fetchInstanceStorageUsage,
	fetchSystemStorageOverview,
	formatStorageSize,
} from '@/composables/use-studio-instance-storage.ts'
import { useArchivedInstances } from '@/features/library/archived-instances/use-archived-instances'
import {
	getInstanceIconUrl,
	list as listInstances,
	remove as removeInstance,
} from '@/helpers/instance'
import { openPath, showInstanceInFolder } from '@/helpers/utils.js'
import { getArchiveStats } from '@/platform/app-lib/archived-instances/commands'

const { handleError } = injectNotificationManager()
const { formatMessage } = useVIntl()
const appearance = useStudioAppearance()
const router = useRouter()

const CACHE_KEY = 'sylvite-storage-page-cache'

function readCache() {
	try {
		return JSON.parse(localStorage.getItem(CACHE_KEY) ?? 'null')
	} catch {
		return null
	}
}

const cached = readCache()
const loading = ref(!cached?.usage)
const usage = ref(cached?.usage ?? [])
const instancesById = ref(new Map(cached?.instances ?? []))
const overview = ref(cached?.overview ?? null)
const overviewLoading = ref(!cached?.overview)
const archiveStats = ref(cached?.archive ?? null)
const refreshingUsage = ref(true)
const refreshingOverview = ref(true)
const refreshing = computed(() => refreshingUsage.value || refreshingOverview.value)

/** Remembers the last numbers so the page can show them right away next
 * time, while it refreshes in the background. */
function saveCache() {
	try {
		localStorage.setItem(
			CACHE_KEY,
			JSON.stringify({
				usage: usage.value,
				overview: overview.value,
				archive: archiveStats.value,
				instances: [...instancesById.value].map(([id, instance]) => [
					id,
					{ id, name: instance.name, icon_path: instance.icon_path },
				]),
			}),
		)
	} catch {
		return
	}
}

const messages = defineMessages({
	title: {
		id: 'app.settings.storage.title',
		defaultMessage: 'Instance storage',
	},
	description: {
		id: 'app.settings.storage.description',
		defaultMessage:
			"Sorted largest first. Each bar shows what that instance's own space is made up of.",
	},
	total: {
		id: 'app.settings.storage.total',
		defaultMessage: '{size} total across {count} instances',
	},
	empty: {
		id: 'app.settings.storage.empty',
		defaultMessage: 'No instances found.',
	},
	showInFolderList: {
		id: 'app.settings.storage.show-toggle.title',
		defaultMessage: 'Show storage size next to playtime',
	},
	showInFolderListDescription: {
		id: 'app.settings.storage.show-toggle.description',
		defaultMessage: "Show each instance's storage size alongside its total playtime on its page.",
	},
	moreOptions: {
		id: 'app.settings.storage.more-options',
		defaultMessage: 'More options',
	},
	overviewTitle: {
		id: 'app.settings.storage.overview.title',
		defaultMessage: 'Overview',
	},
	overviewDescription: {
		id: 'app.settings.storage.overview.description',
		defaultMessage: 'Everything on the drive where Sylvite keeps its data, and how much is free.',
	},
	categoryArchive: {
		id: 'app.settings.storage.overview.category.archive',
		defaultMessage: 'Archive',
	},
	archiveAction: {
		id: 'app.settings.storage.archive-action',
		defaultMessage: 'Archive',
	},
	archiveLocation: {
		id: 'app.settings.storage.archive.location',
		defaultMessage: 'Stored in {folder}',
	},
	categoryInstances: {
		id: 'app.settings.storage.overview.category.instances',
		defaultMessage: 'Modrinth instances',
	},
	categoryWorlds: {
		id: 'app.settings.storage.overview.category.worlds',
		defaultMessage: 'Worlds',
	},
	categoryContent: {
		id: 'app.settings.storage.overview.category.content',
		defaultMessage: 'Mods & content',
	},
	categoryReplays: {
		id: 'app.settings.storage.overview.category.replays',
		defaultMessage: 'Replays',
	},
	categoryNonModrinth: {
		id: 'app.settings.storage.overview.category.non-modrinth',
		defaultMessage: 'Non-Modrinth',
	},
	categoryFree: {
		id: 'app.settings.storage.overview.category.free',
		defaultMessage: 'Free',
	},
	archiveTitle: {
		id: 'app.settings.storage.archive.title',
		defaultMessage: 'Archive',
	},
	archiveDescription: {
		id: 'app.settings.storage.archive.description',
		defaultMessage:
			'Archived instances are packed together, so files they share are only stored once.',
	},
	archiveSaved: {
		id: 'app.settings.storage.archive.saved',
		defaultMessage: '{saved} saved',
	},
	archiveDetails: {
		id: 'app.settings.storage.archive.details',
		defaultMessage:
			'{count, plural, one {# archived instance} other {# archived instances}} would take {original}, the archive takes {packed} ({percent}% smaller).',
	},
	archiveEmpty: {
		id: 'app.settings.storage.archive.empty',
		defaultMessage:
			'Nothing archived yet. Right-click an instance in the library and choose Archive to save space.',
	},
	refreshing: {
		id: 'app.settings.storage.refreshing',
		defaultMessage: 'Refreshing storage info',
	},
	diskUnknown: {
		id: 'app.settings.storage.overview.disk-unknown',
		defaultMessage: "Couldn't read this drive's total capacity.",
	},
})

// One color per category, shared by every bar. Modrinth instances use `--color-green-500`,
// which the accent color doesn't override.
const CATEGORY_COLOR = {
	other: 'var(--color-green-500)',
	worlds: 'var(--color-purple)',
	content: 'var(--color-orange)',
	replays: 'var(--color-red)',
	archive: 'var(--color-blue)',
	nonModrinth: 'var(--color-gray)',
	free: 'var(--surface-5)',
}

const overviewSegments = computed(() => {
	if (!overview.value) return []
	const o = overview.value
	return [
		{
			key: 'other',
			label: formatMessage(messages.categoryInstances),
			bytes: o.instances_other_bytes,
			color: CATEGORY_COLOR.other,
		},
		{
			key: 'worlds',
			label: formatMessage(messages.categoryWorlds),
			bytes: o.worlds_bytes,
			color: CATEGORY_COLOR.worlds,
		},
		{
			key: 'content',
			label: formatMessage(messages.categoryContent),
			// Mods, resource packs and shaders are one "Mods & content" segment.
			bytes: o.resourcepacks_bytes + o.shaderpacks_bytes + o.mods_bytes,
			color: CATEGORY_COLOR.content,
		},
		{
			key: 'replays',
			label: formatMessage(messages.categoryReplays),
			bytes: o.replays_bytes,
			color: CATEGORY_COLOR.replays,
		},
		{
			key: 'archive',
			label: formatMessage(messages.categoryArchive),
			bytes: archiveStats.value?.archive_bytes ?? 0,
			color: CATEGORY_COLOR.archive,
		},
		{
			key: 'nonModrinth',
			label: formatMessage(messages.categoryNonModrinth),
			bytes: Math.max(0, o.non_modrinth_bytes - (archiveStats.value?.archive_bytes ?? 0)),
			color: CATEGORY_COLOR.nonModrinth,
		},
		{
			key: 'free',
			label: formatMessage(messages.categoryFree),
			bytes: o.free_disk_bytes,
			color: CATEGORY_COLOR.free,
		},
	]
})

function instanceSegments(entry) {
	const b = entry.breakdown
	return [
		{
			key: 'worlds',
			label: formatMessage(messages.categoryWorlds),
			bytes: b.worlds_bytes,
			color: CATEGORY_COLOR.worlds,
		},
		{
			key: 'content',
			label: formatMessage(messages.categoryContent),
			bytes: b.resourcepacks_bytes + b.shaderpacks_bytes + b.mods_bytes,
			color: CATEGORY_COLOR.content,
		},
		{
			key: 'replays',
			label: formatMessage(messages.categoryReplays),
			bytes: b.replays_bytes,
			color: CATEGORY_COLOR.replays,
		},
		{
			key: 'other',
			label: formatMessage(messages.categoryInstances),
			bytes: b.other_bytes,
			color: CATEGORY_COLOR.other,
		},
	]
}

function segmentTooltip(segment) {
	return `${segment.label}: ${formatStorageSize(segment.bytes)}`
}

const totalBytes = ref(usage.value.reduce((sum, entry) => sum + entry.size_bytes, 0))

async function load() {
	refreshingUsage.value = true
	try {
		const [usageResult, instances, stats] = await Promise.all([
			fetchInstanceStorageUsage(),
			listInstances().catch(() => []),
			getArchiveStats().catch(() => null),
		])
		usage.value = usageResult
		instancesById.value = new Map(instances.map((instance) => [instance.id, instance]))
		totalBytes.value = usage.value.reduce((sum, entry) => sum + entry.size_bytes, 0)
		archiveStats.value = stats
		saveCache()
	} catch (err) {
		handleError(err)
	} finally {
		loading.value = false
		refreshingUsage.value = false
	}
}

async function loadOverview() {
	refreshingOverview.value = true
	try {
		overview.value = await fetchSystemStorageOverview()
		saveCache()
	} catch (err) {
		handleError(err)
	} finally {
		overviewLoading.value = false
		refreshingOverview.value = false
	}
}

const archiveSavedBytes = computed(() =>
	archiveStats.value
		? Math.max(0, archiveStats.value.original_bytes - archiveStats.value.archive_bytes)
		: 0,
)
const archiveSavedPercent = computed(() =>
	archiveStats.value?.original_bytes
		? Math.round((archiveSavedBytes.value / archiveStats.value.original_bytes) * 100)
		: 0,
)

// Stand-in for ConfirmDeleteInstanceModal when the row's instance was just deleted elsewhere.
function instanceFor(instanceId, name) {
	return instancesById.value.get(instanceId) ?? { id: instanceId, name }
}

function openInstanceSettings(instanceId) {
	router.push({
		path: `/instance/${encodeURIComponent(instanceId)}`,
		query: { studioOpenSettings: '1' },
	})
}

const deleteConfirmModal = ref()
const instanceToDelete = ref(null)

function confirmDeleteInstance(entry) {
	instanceToDelete.value = instanceFor(entry.instance_id, entry.name)
	deleteConfirmModal.value?.show()
}

const { archive, isBusy: isArchiveBusy } = useArchivedInstances()

async function archiveEntry(entry) {
	const instance = instanceFor(entry.instance_id, entry.name)
	const archived = await archive([
		{ id: entry.instance_id, name: entry.name, icon_path: instance.icon_path },
	])
	if (archived.length === 0) return
	usage.value = usage.value.filter((row) => row.instance_id !== entry.instance_id)
	totalBytes.value = usage.value.reduce((sum, row) => sum + row.size_bytes, 0)
	saveCache()
	load()
	loadOverview()
}

async function performDeleteInstance() {
	if (!instanceToDelete.value) return
	const id = instanceToDelete.value.id
	try {
		await removeInstance(id)
		usage.value = usage.value.filter((entry) => entry.instance_id !== id)
		instancesById.value.delete(id)
		totalBytes.value = usage.value.reduce((sum, entry) => sum + entry.size_bytes, 0)
		saveCache()
		// Best-effort: the overview bar's totals are now stale, but a failure
		// refreshing it shouldn't be treated as the delete itself failing.
		loadOverview()
	} catch (err) {
		handleError(err)
	} finally {
		instanceToDelete.value = null
	}
}

onMounted(load)
onMounted(loadOverview)
</script>

<template>
	<div class="relative flex flex-col gap-6">
		<div
			class="storage-refresh-bar pointer-events-none absolute -top-3 left-0 right-0 h-0.5 overflow-hidden rounded-full transition-opacity duration-300"
			:class="refreshing && !loading ? 'opacity-100' : 'opacity-0'"
			role="progressbar"
			:aria-hidden="!(refreshing && !loading)"
			:aria-label="formatMessage(messages.refreshing)"
		>
			<div class="storage-refresh-bar__fill h-full w-1/3 rounded-full bg-brand" />
		</div>
		<ConfirmDeleteInstanceModal
			ref="deleteConfirmModal"
			:instances="instanceToDelete ? [instanceToDelete] : []"
			@delete="performDeleteInstance"
		/>

		<div class="flex flex-col gap-2.5">
			<h2 class="m-0 text-lg font-semibold text-contrast">
				{{ formatMessage(messages.overviewTitle) }}
			</h2>
			<p class="m-0 leading-tight text-secondary">
				{{ formatMessage(messages.overviewDescription) }}
			</p>

			<div v-if="overviewLoading" class="flex items-center gap-2 text-secondary py-4">
				<SpinnerIcon class="animate-spin" />
				<span>{{ formatMessage(commonMessages.loadingLabel) }}</span>
			</div>
			<template v-else-if="overview">
				<p v-if="!overview.total_disk_bytes" class="m-0 text-sm text-secondary">
					{{ formatMessage(messages.diskUnknown) }}
				</p>
				<div class="flex h-4 w-full items-stretch gap-px overflow-hidden rounded-full bg-surface-3">
					<div
						v-for="segment in overviewSegments"
						v-show="segment.bytes > 0"
						:key="segment.key"
						v-tooltip="segmentTooltip(segment)"
						class="h-full"
						:style="{
							flexGrow: segment.bytes,
							flexBasis: '0%',
							minWidth: '2px',
							background: segment.color,
						}"
					/>
				</div>
				<div class="mt-1 flex flex-wrap gap-x-4 gap-y-1.5">
					<div
						v-for="segment in overviewSegments"
						:key="segment.key"
						class="flex items-center gap-1.5 text-sm"
					>
						<span class="size-2.5 shrink-0 rounded-full" :style="{ background: segment.color }" />
						<span class="text-secondary">{{ segment.label }}</span>
						<span class="font-semibold text-contrast">{{ formatStorageSize(segment.bytes) }}</span>
					</div>
				</div>
			</template>
		</div>

		<div class="flex flex-col gap-2.5">
			<h2 class="m-0 text-lg font-semibold text-contrast">
				{{ formatMessage(messages.archiveTitle) }}
			</h2>
			<p class="m-0 leading-tight text-secondary">
				{{ formatMessage(messages.archiveDescription) }}
			</p>
			<div
				v-if="archiveStats && archiveStats.instances > 0"
				class="flex items-center gap-3 rounded-lg bg-bg-raised p-3"
			>
				<span
					class="flex size-10 shrink-0 items-center justify-center rounded-xl bg-surface-3 text-brand"
				>
					<ArchiveIcon class="size-5" aria-hidden="true" />
				</span>
				<div class="flex min-w-0 flex-col gap-0.5">
					<span class="font-semibold text-contrast">
						{{
							formatMessage(messages.archiveSaved, { saved: formatStorageSize(archiveSavedBytes) })
						}}
					</span>
					<span class="text-sm text-secondary">
						{{
							formatMessage(messages.archiveDetails, {
								count: archiveStats.instances,
								original: formatStorageSize(archiveStats.original_bytes),
								packed: formatStorageSize(archiveStats.archive_bytes),
								percent: archiveSavedPercent,
							})
						}}
					</span>
				</div>
			</div>
			<p v-else-if="!loading" class="m-0 text-sm text-secondary">
				{{ formatMessage(messages.archiveEmpty) }}
			</p>
			<div
				v-if="archiveStats && archiveStats.instances > 0"
				class="flex items-center justify-between gap-3"
			>
				<span v-tooltip="archiveStats.folder" class="min-w-0 truncate text-sm text-secondary">
					{{ formatMessage(messages.archiveLocation, { folder: archiveStats.folder }) }}
				</span>
				<Button class="shrink-0" @click="openPath(archiveStats.folder)">
					<FolderOpenIcon aria-hidden="true" />
					{{ formatMessage(commonMessages.openFolderButton) }}
				</Button>
			</div>
		</div>

		<div class="flex items-center justify-between gap-4">
			<div>
				<h2 class="m-0 text-lg font-semibold text-contrast">
					{{ formatMessage(messages.showInFolderList) }}
				</h2>
				<p class="m-0 mt-1">
					{{ formatMessage(messages.showInFolderListDescription) }}
				</p>
			</div>
			<Toggle id="show-instance-storage-usage" v-model="appearance.showInstanceStorageUsage" />
		</div>

		<div class="flex flex-col gap-2.5">
			<h2 class="m-0 text-lg font-semibold text-contrast">
				{{ formatMessage(messages.title) }}
			</h2>
			<p class="m-0 leading-tight text-secondary">
				{{ formatMessage(messages.description) }}
			</p>

			<div v-if="loading" class="flex items-center gap-2 text-secondary py-4">
				<SpinnerIcon class="animate-spin" />
				<span>{{ formatMessage(commonMessages.loadingLabel) }}</span>
			</div>

			<template v-else>
				<p v-if="usage.length === 0" class="m-0 text-secondary">
					{{ formatMessage(messages.empty) }}
				</p>
				<template v-else>
					<p class="m-0 mb-1 text-sm font-semibold text-secondary">
						{{
							formatMessage(messages.total, {
								size: formatStorageSize(totalBytes),
								count: usage.length,
							})
						}}
					</p>
					<div class="flex flex-col gap-1.5">
						<SmartClickable
							v-for="entry in usage"
							:key="entry.instance_id"
							class="[--active-scale:0.99]"
						>
							<template #clickable>
								<router-link
									class="no-click-animation"
									:to="`/instance/${encodeURIComponent(entry.instance_id)}`"
								/>
							</template>
							<div
								class="clickable-card flex items-center gap-3 rounded-lg bg-bg-raised p-2.5 smart-clickable:highlight-on-hover transition-[filter] ease-out [--hover-brightness:0.9]"
							>
								<Avatar
									:src="getInstanceIconUrl(instanceFor(entry.instance_id, entry.name).icon_path)"
									:tint-by="entry.instance_id"
									size="40px"
									class="!rounded-xl shrink-0"
									no-shadow
								/>
								<div class="flex min-w-0 flex-1 flex-col gap-1.5">
									<div class="flex items-center justify-between gap-3">
										<span class="truncate font-semibold text-contrast">{{ entry.name }}</span>
										<span class="flex shrink-0 items-center gap-1 text-sm text-secondary">
											<DatabaseIcon class="shrink-0" aria-hidden="true" />
											{{ formatStorageSize(entry.size_bytes) }}
										</span>
									</div>
									<div
										data-no-card-click
										class="flex h-2 gap-px overflow-hidden rounded-full bg-surface-3 smart-clickable:allow-pointer-events"
									>
										<div
											v-for="segment in instanceSegments(entry)"
											v-show="segment.bytes > 0"
											:key="segment.key"
											v-tooltip="segmentTooltip(segment)"
											class="h-full"
											:style="{
												flexGrow: segment.bytes,
												flexBasis: '0%',
												minWidth: '2px',
												background: segment.color,
											}"
										/>
									</div>
								</div>
								<div data-no-card-click class="shrink-0 smart-clickable:allow-pointer-events">
									<TeleportOverflowMenu
										type="quiet"
										:label="formatMessage(messages.moreOptions)"
										:options="[
											{
												id: 'open-folder',
												label: formatMessage(commonMessages.openFolderButton),
												action: () => showInstanceInFolder(entry.instance_id),
											},
											{
												id: 'settings',
												label: formatMessage(commonMessages.settingsLabel),
												action: () => openInstanceSettings(entry.instance_id),
											},
											{
												id: 'archive',
												label: formatMessage(messages.archiveAction),
												disabled: isArchiveBusy(entry.instance_id),
												action: () => archiveEntry(entry),
											},
											{
												id: 'delete',
												label: formatMessage(commonMessages.deleteLabel),
												tone: 'red',
												action: () => confirmDeleteInstance(entry),
											},
										]"
									>
										<MoreVerticalIcon aria-hidden="true" />
										<template #open-folder>
											<FolderOpenIcon aria-hidden="true" />
											{{ formatMessage(commonMessages.openFolderButton) }}
										</template>
										<template #settings>
											<SettingsIcon aria-hidden="true" />
											{{ formatMessage(commonMessages.settingsLabel) }}
										</template>
										<template #archive>
											<ArchiveIcon aria-hidden="true" />
											{{ formatMessage(messages.archiveAction) }}
										</template>
										<template #delete>
											<TrashIcon aria-hidden="true" />
											{{ formatMessage(commonMessages.deleteLabel) }}
										</template>
									</TeleportOverflowMenu>
								</div>
							</div>
						</SmartClickable>
					</div>
				</template>
			</template>
		</div>
	</div>
</template>
<style scoped>
.storage-refresh-bar__fill {
	animation: storage-refresh-slide 1.1s ease-in-out infinite;
}

@keyframes storage-refresh-slide {
	from {
		transform: translateX(-100%);
	}
	to {
		transform: translateX(300%);
	}
}

@media (prefers-reduced-motion: reduce) {
	.storage-refresh-bar__fill {
		animation: none;
		width: 100%;
		opacity: 0.6;
	}
}

.clickable-card:has([data-no-card-click]:hover) {
	--hover-brightness: 1;
}
</style>

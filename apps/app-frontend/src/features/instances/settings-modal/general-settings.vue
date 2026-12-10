<script setup lang="ts">
import type { IconConfig } from '@modrinth/api-client'
import {
	ArchiveIcon,
	ClockIcon,
	CopyIcon,
	EditIcon,
	PaletteIcon,
	SpinnerIcon,
	TrashIcon,
	UploadIcon,
} from '@modrinth/assets'
import {
	Avatar,
	Button,
	Chips,
	defineMessages,
	injectNotificationManager,
	Input,
	TeleportOverflowMenu,
	useVIntl,
} from '@modrinth/ui'
import { useQuery, useQueryClient } from '@tanstack/vue-query'
import { open } from '@tauri-apps/plugin-dialog'
import { computed, onBeforeUnmount, type Ref, ref, watch } from 'vue'
import { useRouter } from 'vue-router'

import IconEditorModal from '@/components/ui/instance_settings/InstanceIconEditorModal.vue'
import PlaytimeCorrectionModal from '@/components/ui/instance_settings/PlaytimeCorrectionModal.vue'
import ConfirmDeleteInstanceModal from '@/components/ui/modal/ConfirmDeleteInstanceModal.vue'
import { useArchivedInstances } from '@/features/library/archived-instances/use-archived-instances'
import { archiveMessages } from '@/features/library/messages'
import { install_duplicate_instance } from '@/helpers/install'
import { edit, edit_icon, getInstanceIconUrl, remove } from '@/helpers/instance'
import type { GameInstance } from '@/helpers/types'
import { instancePlaytimeCorrectionQueryOptions } from '@/pages/instance/query-options'

import { injectInstanceSettings } from './instance-settings-context'

const { handleError } = injectNotificationManager()
const { formatMessage } = useVIntl()
const router = useRouter()
const queryClient = useQueryClient()

const deleteConfirmModal = ref()
const iconEditorModal = ref<InstanceType<typeof IconEditorModal> | null>(null)
const playtimeCorrectionModal = ref<InstanceType<typeof PlaytimeCorrectionModal> | null>(null)

const { instance } = injectInstanceSettings()

// Sylvite addition: manual playtime correction, kept apart from Modrinth's own total and added only for display.
const playtimeCorrectionQuery = useQuery(
	computed(() => instancePlaytimeCorrectionQueryOptions(instance.value.id)),
)
const correctionSeconds = computed(() => playtimeCorrectionQuery.data.value ?? 0)

const modrinthPlaytimeSeconds = computed(
	() => instance.value.recent_time_played + instance.value.submitted_time_played,
)

function formatTotalPlaytime(seconds: number): string {
	const totalMinutes = Math.floor(seconds / 60)
	const hours = Math.floor(totalMinutes / 60)
	const minutes = totalMinutes % 60
	if (hours <= 0 && minutes <= 0) return '0h'
	return minutes > 0 ? `${hours}h ${minutes}m` : `${hours}h`
}

function formatCorrection(seconds: number): string {
	const hours = Math.round((seconds / 3600) * 10) / 10
	if (hours === 0) return '0h'
	return hours > 0 ? `+${hours}h` : `${hours}h`
}

type ReleaseChannel = GameInstance['update_channel']
const releaseChannelOptions: ReleaseChannel[] = ['release', 'beta', 'alpha']

const title = ref(instance.value.name)
const icon: Ref<string | undefined> = ref(instance.value.icon_path)
const iconConfig = ref<IconConfig | null>(instance.value.icon_config ?? null)
const savingReleaseChannel = ref(false)
const selectedReleaseChannel = ref<ReleaseChannel>(instance.value.update_channel)
const releaseChannelDisabledItems = computed<ReleaseChannel[]>(() =>
	savingReleaseChannel.value ? [...releaseChannelOptions] : [],
)

const installing = computed(() => instance.value.install_stage !== 'installed')
const duplicateDisabledTooltip = computed(() => {
	if (instance.value.quarantined) return formatMessage(messages.duplicateButtonTooltipLocked)
	return installing.value ? formatMessage(messages.duplicateButtonTooltipInstalling) : null
})

watch(
	() => [instance.value.id, instance.value.icon_path, instance.value.icon_config] as const,
	() => {
		icon.value = instance.value.icon_path
		iconConfig.value = instance.value.icon_config ?? null
	},
)

async function duplicateInstance() {
	await install_duplicate_instance(instance.value.id).catch(handleError)
}

function formatReleaseChannelLabel(channel: ReleaseChannel) {
	switch (channel) {
		case 'release':
			return formatMessage(messages.updateChannelRelease)
		case 'beta':
			return formatMessage(messages.updateChannelBeta)
		case 'alpha':
			return formatMessage(messages.updateChannelAlpha)
	}
}

function formatReleaseChannelDescription(channel: ReleaseChannel) {
	switch (channel) {
		case 'release':
			return formatMessage(messages.updateChannelReleaseDescription)
		case 'beta':
			return formatMessage(messages.updateChannelBetaDescription)
		case 'alpha':
			return formatMessage(messages.updateChannelAlphaDescription)
	}
}

watch(
	() => [instance.value.id, instance.value.update_channel] as const,
	() => {
		if (!savingReleaseChannel.value) {
			selectedReleaseChannel.value = instance.value.update_channel
		}
	},
)

watch(selectedReleaseChannel, async (channel, previousChannel) => {
	const previousReleaseChannel = previousChannel ?? instance.value.update_channel
	if (channel === instance.value.update_channel) return

	savingReleaseChannel.value = true
	const instanceId = instance.value.id
	await edit(instanceId, { update_channel: channel })
		.then(() => queryClient.invalidateQueries({ queryKey: ['linkedModpackInfo', instanceId] }))
		.catch((error) => {
			selectedReleaseChannel.value = previousReleaseChannel
			handleError(error)
		})
	savingReleaseChannel.value = false
})

async function resetIcon() {
	try {
		await edit_icon(instance.value.id, null)
		icon.value = undefined
		iconConfig.value = null
	} catch (error) {
		handleError(error)
	}
}

async function setIcon() {
	const value = await open({
		multiple: false,
		filters: [
			{
				name: 'Image',
				extensions: ['png', 'jpeg', 'webp', 'gif', 'jpg'],
			},
		],
	})

	if (!value) return

	try {
		await edit_icon(instance.value.id, value)
		icon.value = value
		iconConfig.value = null
	} catch (error) {
		handleError(error)
	}
}

function openIconEditor() {
	iconEditorModal.value?.show()
}

function onGeneratedIconSaved(iconPath: string, config: IconConfig) {
	icon.value = iconPath
	iconConfig.value = config
}

const editInstanceObject = computed(() => ({
	name: title.value.trim().substring(0, 80) ?? 'Instance',
}))

// Sylvite addition: renaming also renames the folder, so it's debounced.
let saveNameTimeout: ReturnType<typeof setTimeout> | null = null
function saveName() {
	if (saveNameTimeout) clearTimeout(saveNameTimeout)
	saveNameTimeout = null
	if (removing.value) return
	edit(instance.value.id, editInstanceObject.value).catch(handleError)
}
watch(
	title,
	() => {
		if (removing.value) return
		if (saveNameTimeout) clearTimeout(saveNameTimeout)
		saveNameTimeout = setTimeout(saveName, 1000)
	},
	{ deep: true },
)
// Flush immediately if the settings modal closes (or this tab is switched
// away from) mid-debounce, rather than silently dropping a typed rename.
onBeforeUnmount(() => {
	if (saveNameTimeout) saveName()
})

const removing = ref(false)
const { archive, isBusy: isArchiveBusy } = useArchivedInstances()
const archiving = computed(() => isArchiveBusy(instance.value.id))

async function archiveThisInstance() {
	const target = {
		id: instance.value.id,
		name: instance.value.name,
		icon_path: instance.value.icon_path,
	}
	await router.push({ path: '/' })
	await archive([target])
}
async function removeInstance() {
	removing.value = true
	const path = instance.value.id

	await router.push({ path: '/' })
	await remove(path).catch(handleError)
}

const messages = defineMessages({
	name: {
		id: 'instance.settings.tabs.general.name',
		defaultMessage: 'Name',
	},
	icon: {
		id: 'instance.settings.tabs.general.icon',
		defaultMessage: 'Icon',
	},
	editIcon: {
		id: 'instance.settings.tabs.general.edit-icon',
		defaultMessage: 'Edit icon',
	},
	selectIcon: {
		id: 'instance.settings.tabs.general.edit-icon.select',
		defaultMessage: 'Select icon',
	},
	replaceIcon: {
		id: 'instance.settings.tabs.general.edit-icon.replace',
		defaultMessage: 'Replace icon',
	},
	createIcon: {
		id: 'instance.settings.tabs.general.edit-icon.create',
		defaultMessage: 'Create an icon',
	},
	editCreatedIcon: {
		id: 'instance.settings.tabs.general.edit-icon.edit-created',
		defaultMessage: 'Edit icon',
	},
	removeIcon: {
		id: 'instance.settings.tabs.general.edit-icon.remove',
		defaultMessage: 'Remove icon',
	},
	duplicateInstance: {
		id: 'instance.settings.tabs.general.duplicate-instance',
		defaultMessage: 'Duplicate instance',
	},
	duplicateInstanceDescription: {
		id: 'instance.settings.tabs.general.duplicate-instance.description',
		defaultMessage: 'Creates a copy of this instance, including worlds, configs, mods, etc.',
	},
	duplicateButtonTooltipInstalling: {
		id: 'instance.settings.tabs.general.duplicate-button.tooltip.installing',
		defaultMessage: 'Cannot duplicate while installing.',
	},
	duplicateButtonTooltipLocked: {
		id: 'instance.settings.tabs.general.duplicate-button.tooltip.locked',
		defaultMessage: 'Locked instances cannot be duplicated.',
	},
	duplicateButton: {
		id: 'instance.settings.tabs.general.duplicate-button',
		defaultMessage: 'Duplicate',
	},
	updateChannel: {
		id: 'instance.settings.tabs.general.update-channel',
		defaultMessage: 'Update channel',
	},
	updateChannelReleaseDescription: {
		id: 'instance.settings.tabs.general.update-channel.release.description',
		defaultMessage: 'Only release versions will be shown as available updates.',
	},
	updateChannelBetaDescription: {
		id: 'instance.settings.tabs.general.update-channel.beta.description',
		defaultMessage: 'Release and beta versions will be shown as available updates.',
	},
	updateChannelAlphaDescription: {
		id: 'instance.settings.tabs.general.update-channel.alpha.description',
		defaultMessage: 'Release, beta, and alpha versions will be shown as available updates.',
	},
	updateChannelRelease: {
		id: 'instance.settings.tabs.general.update-channel.release',
		defaultMessage: 'Release',
	},
	updateChannelBeta: {
		id: 'instance.settings.tabs.general.update-channel.beta',
		defaultMessage: 'Beta',
	},
	updateChannelAlpha: {
		id: 'instance.settings.tabs.general.update-channel.alpha',
		defaultMessage: 'Alpha',
	},
	selectUpdateChannelAriaLabel: {
		id: 'instance.settings.tabs.general.update-channel.select',
		defaultMessage: 'Select update channel',
	},
	archiveInstance: {
		id: 'instance.settings.tabs.general.archive',
		defaultMessage: 'Archive instance',
	},
	archiveInstanceDescription: {
		id: 'instance.settings.tabs.general.archive.description',
		defaultMessage:
			'Packs this instance into the archive to save space. Files shared with other archived instances, like the same mod in two of them, are only stored once. Nothing is lost: restore it from the library any time and it comes back exactly as it was.',
	},
	deleteInstance: {
		id: 'instance.settings.tabs.general.delete',
		defaultMessage: 'Delete instance',
	},
	deleteInstanceDescription: {
		id: 'instance.settings.tabs.general.delete.description',
		defaultMessage:
			'Permanently deletes an instance from your device, including your worlds, configs, and all installed content. Be careful, as once you delete a instance there is no way to recover it.',
	},
	deleteInstanceButton: {
		id: 'instance.settings.tabs.general.delete.button',
		defaultMessage: 'Delete instance',
	},
	deletingInstanceButton: {
		id: 'instance.settings.tabs.general.deleting.button',
		defaultMessage: 'Deleting...',
	},
	playtimeCorrectionHeading: {
		id: 'instance.settings.tabs.general.playtime-correction.heading',
		defaultMessage: 'Playtime correction',
	},
	playtimeCorrectionSectionDescription: {
		id: 'instance.settings.tabs.general.playtime-correction.section-description',
		defaultMessage:
			"Credit hours from another launcher (like Prism) that Modrinth never tracked. Kept separate from Modrinth's own count, and only added to it for display.",
	},
	modrinthPlaytime: {
		id: 'instance.settings.tabs.general.playtime-correction.modrinth-playtime',
		defaultMessage: 'Modrinth playtime: {hours}',
	},
	correctedPlaytime: {
		id: 'instance.settings.tabs.general.playtime-correction.corrected-playtime',
		defaultMessage: 'Corrected playtime: {hours}',
	},
	playtimeCorrectionButton: {
		id: 'instance.settings.tabs.general.playtime-correction.button',
		defaultMessage: 'Playtime correction',
	},
})
</script>

<template>
	<ConfirmDeleteInstanceModal
		ref="deleteConfirmModal"
		:instances="[instance]"
		@delete="removeInstance"
	/>
	<IconEditorModal
		ref="iconEditorModal"
		:instance-id="instance.id"
		:config="iconConfig"
		@saved="onGeneratedIconSaved"
	/>
	<PlaytimeCorrectionModal ref="playtimeCorrectionModal" :instance-id="instance.id" />
	<div class="block">
		<div class="float-end ml-10 relative group w-fit">
			<div class="flex flex-col gap-1">
				<span class="text-lg font-semibold text-contrast">
					{{ formatMessage(messages.icon) }}
				</span>
				<div class="group relative w-fit">
					<TeleportOverflowMenu
						:label="formatMessage(messages.editIcon)"
						:icon-only="false"
						type="quiet"
						interaction="none"
						class="m-0 !h-auto cursor-pointer appearance-none border-none bg-transparent !p-0 transition-transform group-active:scale-95"
						:options="[
							{
								id: 'select',
								label: icon
									? formatMessage(messages.replaceIcon)
									: formatMessage(messages.selectIcon),
								action: () => setIcon(),
							},
							{
								id: 'create',
								action: () => openIconEditor(),
							},
							{
								id: 'remove',
								label: formatMessage(messages.removeIcon),
								action: () => resetIcon(),
								shown: !!icon,
							},
						]"
					>
						<Avatar
							:src="getInstanceIconUrl(icon)"
							size="108px"
							class="transition-[filter] group-hover:brightness-75"
							:tint-by="instance.id"
							no-shadow
							pad-transparent-corners
						/>
						<div
							class="absolute top-0 h-full w-full flex items-center justify-center opacity-0 transition-all group-hover:opacity-100"
						>
							<EditIcon aria-hidden="true" class="h-10 w-10 text-white opacity-70" />
						</div>
						<template #select>
							<UploadIcon />
							{{ icon ? formatMessage(messages.replaceIcon) : formatMessage(messages.selectIcon) }}
						</template>
						<template #create>
							<PaletteIcon />
							{{ formatMessage(iconConfig ? messages.editCreatedIcon : messages.createIcon) }}
						</template>
						<template #remove> <TrashIcon /> {{ formatMessage(messages.removeIcon) }} </template>
					</TeleportOverflowMenu>
				</div>
			</div>
		</div>
		<label for="instance-name" class="m-0 text-lg font-semibold text-contrast block">
			{{ formatMessage(messages.name) }}
		</label>
		<div class="flex">
			<Input
				id="instance-name"
				v-model="title"
				autocomplete="off"
				:maxlength="80"
				wrapper-class="flex-grow"
			/>
		</div>
		<template v-if="instance.install_stage == 'installed'">
			<div class="flex flex-col gap-2.5 mt-6">
				<h2 id="duplicate-instance-label" class="m-0 text-lg font-semibold text-contrast block">
					{{ formatMessage(messages.duplicateInstance) }}
				</h2>
				<Button
					v-tooltip="duplicateDisabledTooltip"
					aria-labelledby="duplicate-instance-label"
					:disabled="installing || instance.quarantined"
					class="w-max"
					@click="duplicateInstance"
				>
					<CopyIcon /> {{ formatMessage(messages.duplicateButton) }}
				</Button>
				<p class="m-0">
					{{ formatMessage(messages.duplicateInstanceDescription) }}
				</p>
			</div>
		</template>
		<div class="flex flex-col gap-2.5 mt-6">
			<h2 class="m-0 text-lg font-semibold text-contrast block">
				{{ formatMessage(messages.updateChannel) }}
			</h2>
			<Chips
				v-model="selectedReleaseChannel"
				:items="releaseChannelOptions"
				:format-label="formatReleaseChannelLabel"
				:capitalize="false"
				:disabled-items="releaseChannelDisabledItems"
				:aria-label="formatMessage(messages.selectUpdateChannelAriaLabel)"
			/>
			<p class="m-0">
				{{ formatReleaseChannelDescription(selectedReleaseChannel) }}
			</p>
		</div>

		<div class="flex flex-col gap-2.5 mt-6">
			<h2 class="m-0 text-lg font-semibold text-contrast block">
				{{ formatMessage(messages.playtimeCorrectionHeading) }}
			</h2>
			<div class="flex flex-col gap-0.5 text-sm text-secondary">
				<span>
					{{
						formatMessage(messages.modrinthPlaytime, {
							hours: formatTotalPlaytime(modrinthPlaytimeSeconds),
						})
					}}
				</span>
				<span>
					{{
						formatMessage(messages.correctedPlaytime, {
							hours: formatCorrection(correctionSeconds),
						})
					}}
				</span>
			</div>
			<Button type="outlined" class="w-fit" @click="playtimeCorrectionModal?.show()">
				<ClockIcon /> {{ formatMessage(messages.playtimeCorrectionButton) }}
			</Button>
			<p class="m-0">
				{{ formatMessage(messages.playtimeCorrectionSectionDescription) }}
			</p>
		</div>

		<div class="flex flex-col gap-2.5 mt-6">
			<h2 id="archive-instance-label" class="m-0 text-lg font-semibold text-contrast block">
				{{ formatMessage(messages.archiveInstance) }}
			</h2>
			<Button
				type="outlined"
				aria-labelledby="archive-instance-label"
				:disabled="archiving || removing"
				class="w-fit"
				@click="archiveThisInstance"
			>
				<SpinnerIcon v-if="archiving" class="animate-spin" />
				<ArchiveIcon v-else />
				{{
					archiving
						? formatMessage(archiveMessages.archiving)
						: formatMessage(messages.archiveInstance)
				}}
			</Button>
			<p class="m-0">
				{{ formatMessage(messages.archiveInstanceDescription) }}
			</p>
		</div>

		<div class="flex flex-col gap-2.5 mt-6">
			<h2 id="delete-instance-label" class="m-0 text-lg font-semibold text-contrast block">
				{{ formatMessage(messages.deleteInstance) }}
			</h2>
			<Button
				type="colored"
				color="red"
				aria-labelledby="delete-instance-label"
				:disabled="removing"
				class="w-fit"
				@click="deleteConfirmModal.show()"
			>
				<SpinnerIcon v-if="removing" class="animate-spin" />
				<TrashIcon v-else />
				{{
					removing
						? formatMessage(messages.deletingInstanceButton)
						: formatMessage(messages.deleteInstanceButton)
				}}
			</Button>
			<p class="m-0">
				{{ formatMessage(messages.deleteInstanceDescription) }}
			</p>
		</div>
	</div>
</template>
<style scoped lang="scss">
.hovering-icon-shadow {
	box-shadow: var(--shadow-inset-sm), var(--shadow-raised);
}
</style>

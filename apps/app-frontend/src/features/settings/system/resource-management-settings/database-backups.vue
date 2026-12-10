<!-- Sylvite: deletes old copies of the app database made before updates, keeping the newest. -->
<script setup>
import { DatabaseIcon, SpinnerIcon, TrashIcon } from '@modrinth/assets'
import {
	Button,
	ConfirmModal,
	defineMessages,
	injectNotificationManager,
	useVIntl,
} from '@modrinth/ui'
import { onMounted, ref } from 'vue'

import {
	cleanDatabaseBackups,
	fetchDatabaseBackups,
	formatStorageSize,
} from '@/composables/use-studio-instance-storage.ts'

const { formatMessage } = useVIntl()
const { addNotification, handleError } = injectNotificationManager()

const dbBackups = ref(null)
const cleaningBackups = ref(false)
const cleanBackupsModal = ref()

const messages = defineMessages({
	backupsTitle: {
		id: 'app.settings.db-backups.title',
		defaultMessage: 'Database backups',
	},
	backupsDescription: {
		id: 'app.settings.db-backups.description',
		defaultMessage:
			'Before an update changes your launcher data, Sylvite and the Modrinth App save a copy of it. The newest copy is always kept, just in case.',
	},
	backupsRemovable: {
		id: 'app.settings.db-backups.removable',
		defaultMessage: '{size} in old backups',
	},
	backupsRemovableDetails: {
		id: 'app.settings.db-backups.removable-details',
		defaultMessage:
			'{count, plural, one {# old backup} other {# old backups}} can be deleted. The newest one stays.',
	},
	backupsNothing: {
		id: 'app.settings.db-backups.nothing',
		defaultMessage: 'No old backups to clean up',
	},
	backupsNothingDetails: {
		id: 'app.settings.db-backups.nothing-details',
		defaultMessage: 'Only the newest backup ({size}) is left, as a safety copy.',
	},
	backupsCleanButton: {
		id: 'app.settings.db-backups.clean',
		defaultMessage: 'Clean up',
	},
	backupsConfirmTitle: {
		id: 'app.settings.db-backups.confirm-title',
		defaultMessage: 'Delete old database backups?',
	},
	backupsConfirmDescription: {
		id: 'app.settings.db-backups.confirm-description',
		defaultMessage:
			'This deletes {count, plural, one {# old backup} other {# old backups}} and frees {size}. The newest backup is kept. Deleted backups can’t be brought back.',
	},
	backupsCleaned: {
		id: 'app.settings.db-backups.cleaned',
		defaultMessage: 'Freed {size} of old backups',
	},
})

async function cleanBackups() {
	cleaningBackups.value = true
	try {
		const freed = await cleanDatabaseBackups()
		addNotification({
			type: 'success',
			title: formatMessage(messages.backupsCleaned, { size: formatStorageSize(freed) }),
		})
		dbBackups.value = await fetchDatabaseBackups()
	} catch (err) {
		handleError(err)
	} finally {
		cleaningBackups.value = false
	}
}

onMounted(async () => {
	dbBackups.value = await fetchDatabaseBackups().catch(() => null)
})
</script>

<template>
	<div v-if="dbBackups && dbBackups.count > 0" class="flex flex-col gap-2.5">
		<h2 class="m-0 text-lg font-semibold text-contrast">
			{{ formatMessage(messages.backupsTitle) }}
		</h2>
		<p class="m-0 leading-tight text-secondary">
			{{ formatMessage(messages.backupsDescription) }}
		</p>
		<div class="flex items-center gap-3 rounded-lg bg-bg-raised p-3">
			<span
				class="flex size-10 shrink-0 items-center justify-center rounded-xl bg-surface-3 text-brand"
			>
				<DatabaseIcon class="size-5" aria-hidden="true" />
			</span>
			<div v-if="dbBackups.removable_count > 0" class="flex min-w-0 flex-1 flex-col gap-0.5">
				<span class="font-semibold text-contrast">
					{{
						formatMessage(messages.backupsRemovable, {
							size: formatStorageSize(dbBackups.removable_bytes),
						})
					}}
				</span>
				<span class="text-sm text-secondary">
					{{
						formatMessage(messages.backupsRemovableDetails, { count: dbBackups.removable_count })
					}}
				</span>
			</div>
			<div v-else class="flex min-w-0 flex-1 flex-col gap-0.5">
				<span class="font-semibold text-contrast">
					{{ formatMessage(messages.backupsNothing) }}
				</span>
				<span class="text-sm text-secondary">
					{{
						formatMessage(messages.backupsNothingDetails, {
							size: formatStorageSize(dbBackups.total_bytes),
						})
					}}
				</span>
			</div>
			<Button
				class="shrink-0"
				:disabled="cleaningBackups || dbBackups.removable_count === 0"
				@click="cleanBackupsModal?.show()"
			>
				<SpinnerIcon v-if="cleaningBackups" class="animate-spin" aria-hidden="true" />
				<TrashIcon v-else aria-hidden="true" />
				{{ formatMessage(messages.backupsCleanButton) }}
			</Button>
		</div>
		<ConfirmModal
			ref="cleanBackupsModal"
			:title="formatMessage(messages.backupsConfirmTitle)"
			:description="
				formatMessage(messages.backupsConfirmDescription, {
					count: dbBackups.removable_count,
					size: formatStorageSize(dbBackups.removable_bytes),
				})
			"
			:proceed-icon="TrashIcon"
			:proceed-label="formatMessage(messages.backupsCleanButton)"
			:markdown="false"
			@proceed="cleanBackups"
		/>
	</div>
</template>

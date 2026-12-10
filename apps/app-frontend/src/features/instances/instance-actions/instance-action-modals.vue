<script setup lang="ts">
import { ArrowLeftRightIcon } from '@modrinth/assets'
import { ConfirmModal, injectNotificationManager, useVIntl } from '@modrinth/ui'
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from 'vue'

import IconEditorModal from '@/components/ui/instance_settings/InstanceIconEditorModal.vue'
import ConfirmDeleteInstanceModal from '@/components/ui/modal/ConfirmDeleteInstanceModal.vue'
import type { ArchivedLibraryInstance } from '@/features/library/archived-instances/types'
import {
	setRestoreSwapConfirm,
	useArchivedInstances,
} from '@/features/library/archived-instances/use-archived-instances'
import { archiveMessages } from '@/features/library/messages'
import { toError } from '@/helpers/errors'
import { remove } from '@/helpers/instance'
import type { GameInstance } from '@/helpers/types'

const { handleError } = injectNotificationManager()
const { formatMessage } = useVIntl()
const { removeArchived } = useArchivedInstances()

const deleteModal = ref<InstanceType<typeof ConfirmDeleteInstanceModal>>()
const iconEditorModal = ref<InstanceType<typeof IconEditorModal>>()
const instanceToDelete = ref<GameInstance | null>(null)
const iconEditorInstance = ref<GameInstance | null>(null)
const instancesToDelete = computed(() => (instanceToDelete.value ? [instanceToDelete.value] : []))

function confirmDelete(instance: GameInstance) {
	instanceToDelete.value = instance
	deleteModal.value?.show()
}

async function deleteInstance() {
	if (!instanceToDelete.value) return

	await remove(instanceToDelete.value.id).catch((error) => handleError(toError(error)))
	instanceToDelete.value = null
}

const archiveDeleteModal = ref<InstanceType<typeof ConfirmDeleteInstanceModal>>()
const archivedToDelete = ref<ArchivedLibraryInstance[]>([])
const archivedToDeleteAsInstances = computed(
	() => archivedToDelete.value as unknown as GameInstance[],
)

function confirmDeleteArchived(instances: ArchivedLibraryInstance[]) {
	archivedToDelete.value = instances
	archiveDeleteModal.value?.show()
}

async function deleteArchived() {
	const ids = archivedToDelete.value.map((instance) => instance.id)
	archivedToDelete.value = []
	await removeArchived(ids)
}

const swapModal = ref<InstanceType<typeof ConfirmModal>>()
const swapName = ref('')
let answerSwap: ((swap: boolean) => void) | null = null

function settleSwap(swap: boolean) {
	answerSwap?.(swap)
	answerSwap = null
}

/** The dialog closes before it reports Swap, so a close only counts as Cancel once that had its chance. */
function onSwapHidden() {
	setTimeout(() => settleSwap(false))
}

onMounted(() =>
	setRestoreSwapConfirm((instance) => {
		settleSwap(false)
		swapName.value = instance.name
		swapModal.value?.show()
		return new Promise((resolve) => {
			answerSwap = resolve
		})
	}),
)
onBeforeUnmount(() => {
	settleSwap(false)
	setRestoreSwapConfirm(null)
})

async function editIcon(instance: GameInstance) {
	iconEditorInstance.value = instance
	await nextTick()
	iconEditorModal.value?.show()
}

defineExpose({ confirmDelete, confirmDeleteArchived, editIcon })
</script>

<template>
	<ConfirmDeleteInstanceModal
		ref="deleteModal"
		:instances="instancesToDelete"
		@delete="deleteInstance"
	/>
	<ConfirmDeleteInstanceModal
		ref="archiveDeleteModal"
		:instances="archivedToDeleteAsInstances"
		@delete="deleteArchived"
	/>
	<ConfirmModal
		ref="swapModal"
		:title="formatMessage(archiveMessages.swapTitle)"
		:description="formatMessage(archiveMessages.swapDescription, { name: swapName })"
		:proceed-label="formatMessage(archiveMessages.swapButton)"
		:proceed-icon="ArrowLeftRightIcon"
		:danger="false"
		:markdown="false"
		:on-hide="onSwapHidden"
		@proceed="settleSwap(true)"
	/>
	<IconEditorModal
		ref="iconEditorModal"
		:instance-id="iconEditorInstance?.id"
		:config="iconEditorInstance?.icon_config"
	/>
</template>

<script setup lang="ts">
/** Modrinth Studios addition: the "are you sure" step before deleting a server on this PC. */
import { TrashIcon, XIcon } from '@modrinth/assets'
import { Admonition, Button, NewModal } from '@modrinth/ui'
import { ref } from 'vue'

defineProps<{ name: string }>()

const emit = defineEmits<{ (e: 'delete'): void }>()

const modal = ref<InstanceType<typeof NewModal>>()

function confirm() {
	modal.value?.hide()
	emit('delete')
}

defineExpose({ show: () => modal.value?.show() })
</script>

<template>
	<NewModal ref="modal" header="Delete server" fade="danger" max-width="500px">
		<Admonition type="critical" header="This action cannot be undone">
			<strong>{{ name }}</strong> and everything in it will be permanently deleted from this PC,
			including the world, configs, installed content and backups.
		</Admonition>
		<template #actions>
			<div class="flex justify-end gap-2">
				<Button type="outlined" @click="modal?.hide()">
					<XIcon />
					Cancel
				</Button>
				<Button type="colored" color="red" @click="confirm">
					<TrashIcon />
					Delete server
				</Button>
			</div>
		</template>
	</NewModal>
</template>

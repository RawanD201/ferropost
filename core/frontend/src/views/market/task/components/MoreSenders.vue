<template>
	<n-select
		v-model:value="senders"
		multiple
		filterable
		clearable
		max-tag-count="responsive"
		:options="options"
		:placeholder="$t('market.task.edit.moreSendersPlaceholder')">
	</n-select>
</template>

<script lang="ts" setup>
import type { MailBox } from '@/views/mailbox/interface'

const { sender, mailboxes } = defineProps<{ sender: string | null; mailboxes: MailBox[] }>()

const senders = defineModel<string[]>('value', { required: true })

const options = computed(() =>
	mailboxes
		.filter(item => item.active === 1 && item.username !== sender)
		.map(item => ({ label: item.username, value: item.username }))
)
</script>

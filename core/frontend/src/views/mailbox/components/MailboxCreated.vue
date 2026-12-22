<template>
	<n-modal
		v-model:show="show"
		preset="card"
		class="w-560px!"
		:title="t('mailbox.created.title')"
		:mask-closable="false">
		<n-alert type="warning" :show-icon="false">{{ t('mailbox.created.once') }}</n-alert>
		<n-data-table
			class="mt-16px"
			size="small"
			:columns="columns"
			:data="rows"
			:max-height="320"
			:row-key="(row: CreatedMailbox) => row.username">
		</n-data-table>
		<template #footer>
			<n-flex justify="end">
				<n-button @click="download">{{ t('mailbox.created.download') }}</n-button>
				<n-button type="primary" @click="copyText(asText())">
					{{ t('common.actions.copy') }}
				</n-button>
			</n-flex>
		</template>
	</n-modal>
</template>

<script lang="ts" setup>
import { DataTableColumns } from 'naive-ui'
import { useCopy } from '@/hooks/useCopy'
import type { CreatedMailbox } from '../interface'

const { t } = useI18n()

const { copyText } = useCopy()

const show = ref(false)

const rows = ref<CreatedMailbox[]>([])

const columns: DataTableColumns<CreatedMailbox> = [
	{ key: 'username', title: t('mailbox.columns.username') },
	{ key: 'password', title: t('mailbox.form.password'), className: 'font-mono' },
]

const asText = () => rows.value.map(row => `${row.username}\t${row.password}`).join('\n')

const download = () => {
	const cell = (value: string) => `"${value.replace(/"/g, '""')}"`
	const lines = rows.value.map(row => `${cell(row.username)},${cell(row.password)}`)
	const url = URL.createObjectURL(new Blob([['username,password', ...lines].join('\n')]))
	const link = document.createElement('a')
	link.href = url
	link.download = 'new-mailboxes.csv'
	link.click()
	URL.revokeObjectURL(url)
}

const open = (created: CreatedMailbox[]) => {
	rows.value = created
	show.value = true
}

// The server does not show these passwords again; do not keep them here
watch(show, val => {
	if (!val) rows.value = []
})

defineExpose({
	open,
})
</script>

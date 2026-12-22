<template>
	<bt-table-layout>
		<template #toolsLeft>
			<n-button :loading="tableProps.loading" @click="fetchTable()">
				{{ t('overview.sendQueue.buttons.refresh') }}
			</n-button>
			<n-button :disabled="tableProps.data.length === 0" @click="onClear">
				{{ t('overview.sendQueue.buttons.quickClear') }}
			</n-button>
		</template>
		<template #toolsRight>
			<n-button @click="onShowConfig">
				{{ t('overview.sendQueue.buttons.paramConfig') }}
			</n-button>
		</template>
		<template #table>
			<n-data-table v-bind="tableProps" max-height="calc(100vh - 340px)" :scroll-x="980" :columns="columns">
				<template #empty>
					<bt-table-help
						:title="t('overview.sendQueue.empty.title')"
						:text="t('overview.sendQueue.empty.text')">
					</bt-table-help>
				</template>
			</n-data-table>
		</template>
		<template #pageLeft>
			<bt-table-batch v-bind="batchProps" :options="batchOptions" @select="onSelectBatch">
			</bt-table-batch>
		</template>
		<template #modal>
			<param-config-modal ref="configModalRef"></param-config-modal>
			<queue-logs-modal ref="logsModalRef"></queue-logs-modal>
		</template>
	</bt-table-layout>
</template>

<script lang="tsx" setup>
import { DataTableColumns, NButton, SelectOption } from 'naive-ui'
import { confirm, formatTime, getByteUnit } from '@/utils'
import { useDataTable } from '@/hooks/useDataTable'
import {
	getSendQueueList,
	deleteSendQueue,
	resendQueue,
	clearSendQueue,
} from '@/api/modules/overview'
import RowActions from '@/components/base/bt-row-actions/index.vue'
import type { SendQueue } from './types'

import ParamConfigModal from './components/param-config.vue'
import QueueLogsModal from './components/queue-logs.vue'

const { t } = useI18n()

const configModalRef = useTemplateRef('configModalRef')
const logsModalRef = useTemplateRef('logsModalRef')

const onShowConfig = () => {
	configModalRef.value?.open()
}

const onClear = () => {
	confirm({
		title: t('overview.sendQueue.confirm.quickClear.title'),
		content: t('overview.sendQueue.confirm.quickClear.content'),
		confirmText: t('overview.sendQueue.buttons.quickClear'),
		confirmType: 'error',
		onConfirm: async () => {
			await clearSendQueue()
			fetchTable()
		},
	})
}

const { tableProps, batchProps, fetchTable } = useDataTable<SendQueue>({
	params: {},
	fetchFn: getSendQueueList,
	// A mail with several recipients has one row for each of them
	rowKey: row => `${row.queue_id} ${row.recipient}`,
})

const columns: DataTableColumns<SendQueue> = [
	{
		width: 40,
		type: 'selection',
	},
	{
		key: 'queue_id',
		title: 'ID',
		width: 130,
		render: row => (
			<NButton
				class="font-mono"
				type="primary"
				text
				onClick={() => {
					logsModalRef.value?.open(row.queue_id)
				}}>
				{row.queue_id}
			</NButton>
		),
	},
	{
		key: 'recipient',
		title: t('overview.sendQueue.table.columns.recipient'),
		ellipsis: {
			tooltip: true,
		},
	},
	{
		key: 'sender',
		title: t('overview.sendQueue.table.columns.sender'),
		ellipsis: {
			tooltip: true,
		},
	},
	{
		key: 'delay_reason',
		title: t('overview.sendQueue.table.columns.delayReason'),
		ellipsis: {
			tooltip: { width: 480 },
		},
	},
	{
		key: 'arrival_time',
		title: t('overview.sendQueue.table.columns.arrivalTime'),
		width: 170,
		render: row => formatTime(row.arrival_time),
	},
	{
		key: 'message_size',
		title: t('overview.sendQueue.table.columns.messageSize'),
		align: 'right',
		width: 100,
		render: row => getByteUnit(row.message_size || 0),
	},
	{
		key: 'action',
		title: t('overview.sendQueue.table.columns.action'),
		align: 'right',
		width: 160,
		render: row => (
			<RowActions
				actions={[
					{
						key: 'resend',
						label: t('overview.sendQueue.buttons.resend'),
						onClick: () => handleResend(row),
					},
					{
						key: 'delete',
						label: t('common.actions.delete'),
						danger: true,
						onClick: () => handleDelete(row),
					},
				]}
			/>
		),
	},
]

const handleResend = (row: SendQueue) => {
	confirm({
		title: t('overview.sendQueue.confirm.resend.title'),
		content: t('overview.sendQueue.confirm.resend.content'),
		onConfirm: async () => {
			await resendQueue({ queue_ids: [row.queue_id] })
			fetchTable()
		},
	})
}

const handleDelete = (row: SendQueue) => {
	confirm({
		title: t('overview.sendQueue.confirm.delete.title'),
		content: t('overview.sendQueue.confirm.delete.content'),
		confirmText: t('common.actions.delete'),
		confirmType: 'error',
		onConfirm: async () => {
			await deleteSendQueue({ queue_ids: [row.queue_id] })
			fetchTable()
		},
	})
}

const batchOptions: SelectOption[] = [
	{
		label: t('overview.sendQueue.buttons.batchResend'),
		value: 'resend',
	},
	{
		label: t('overview.sendQueue.buttons.batchDelete'),
		value: 'delete',
	},
]

const onSelectBatch = (key: string, rowKeys: string[]) => {
	const keys = [...new Set(rowKeys.map(rowKey => rowKey.split(' ')[0]))]
	switch (key) {
		case 'delete':
			handleBatchDelete(keys)
			break
		case 'resend':
			handleBatchResend(keys)
			break
	}
}

const handleBatchDelete = (keys: string[]) => {
	confirm({
		title: t('overview.sendQueue.confirm.batchDelete.title'),
		content: t('overview.sendQueue.confirm.batchDelete.content', { count: keys.length }),
		confirmText: t('common.actions.delete'),
		confirmType: 'error',
		onConfirm: async () => {
			await deleteSendQueue({ queue_ids: keys })
			fetchTable()
		},
	})
}

const handleBatchResend = (keys: string[]) => {
	confirm({
		title: t('overview.sendQueue.confirm.batchResend.title'),
		content: t('overview.sendQueue.confirm.batchResend.content', { count: keys.length }),
		onConfirm: async () => {
			await resendQueue({ queue_ids: keys })
			fetchTable()
		},
	})
}
</script>

<template>
	<bt-table-layout>
		<template #toolsLeft>
			<div class="w-160px">
				<n-select
					v-model:value="tableParams.result"
					:options="filterOptions"
					@update:value="() => resetTable()">
				</n-select>
			</div>
			<bt-search
				v-model:value="tableParams.keyword"
				:width="240"
				:placeholder="t('market.task.recipients.search')"
				@search="() => resetTable()">
			</bt-search>
		</template>
		<template #toolsRight>
			<n-button
				:disabled="tableTotal === 0"
				:title="t('market.task.recipients.exportHint')"
				@click="handleExport">
				{{ t('common.actions.export') }}
			</n-button>
		</template>
		<template #table>
			<n-data-table v-bind="tableProps" :columns="columns" :scroll-x="860">
				<template #empty>
					<bt-table-help :title="t('market.task.recipients.empty')" text=""></bt-table-help>
				</template>
			</n-data-table>
		</template>
		<template #pageRight>
			<bt-table-page v-bind="pageProps" @refresh="fetchTable"> </bt-table-page>
		</template>
	</bt-table-layout>
</template>

<script lang="tsx" setup>
import type { DataTableColumns } from 'naive-ui'
import { formatTime } from '@/utils'
import { useDataTable } from '@/hooks/useDataTable'
import { exportTaskRecipients, getTaskRecipients } from '@/api/modules/market/task'
import type { TaskRecipient } from '../interface'

const { taskId } = defineProps<{ taskId: number }>()

const { t } = useI18n()

const filterOptions = computed(() =>
	['all', 'delivered', 'opened', 'not_opened', 'clicked', 'bounced', 'not_sent'].map(value => ({
		value,
		label: t(`market.task.recipients.filters.${value}`),
	}))
)

const { tableParams, tableProps, tableTotal, pageProps, fetchTable, resetTable } =
	useDataTable<TaskRecipient>({
		params: {
			task_id: taskId,
			result: 'all',
			keyword: '',
			page: 1,
			page_size: 10,
		},
		rowKey: row => row.recipient,
		fetchFn: getTaskRecipients,
	})

const statusColor: Partial<Record<TaskRecipient['status'], string>> = {
	delivered: 'text-success',
	bounced: 'text-error',
	failed: 'text-error',
}

/** Why a message was refused, or what a status without an answer means */
const getHint = (row: TaskRecipient) => {
	if (row.status === 'skipped') return t('market.task.recipients.skippedHint')
	if (row.status === 'sent') return t('market.task.recipients.sentHint')
	return row.reason
}

/** First time, and how often when more than once */
const renderEvent = (time: number, count: number) => {
	if (!count) return '--'
	return count > 1 ? `${formatTime(time)} (${count})` : formatTime(time)
}

const columns = computed<DataTableColumns<TaskRecipient>>(() => [
	{
		key: 'recipient',
		title: t('market.task.failures.recipient'),
		minWidth: 200,
		ellipsis: { tooltip: true },
	},
	{
		key: 'status',
		title: t('market.task.recipients.result'),
		width: 220,
		ellipsis: { tooltip: { contentStyle: { maxWidth: '480px', wordBreak: 'break-word' } } },
		render: row => {
			const hint = getHint(row)
			return (
				<span>
					<span class={statusColor[row.status]}>
						{t(`market.task.recipients.results.${row.status}`)}
					</span>
					{hint && <span class="text-desc ml-8px">{hint}</span>}
				</span>
			)
		},
	},
	{
		key: 'sent_time',
		title: t('market.task.recipients.sent'),
		width: 170,
		render: row => (row.sent_time ? formatTime(row.sent_time) : '--'),
	},
	{
		key: 'opens',
		title: t('market.task.recipients.opens'),
		width: 200,
		render: row => renderEvent(row.opened_time, row.opens),
	},
	{
		key: 'clicks',
		title: t('market.task.recipients.clicks'),
		width: 200,
		render: row => renderEvent(row.clicked_time, row.clicks),
	},
])

const handleExport = () => {
	const { task_id, result, keyword } = tableParams.value
	return exportTaskRecipients({ task_id, result, keyword })
}
</script>

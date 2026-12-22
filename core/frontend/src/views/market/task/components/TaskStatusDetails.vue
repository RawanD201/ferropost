<template>
	<modal :title="title" :width="1000" :footer="false">
		<bt-table-layout>
			<template #table>
				<n-data-table
					:loading="loading"
					:columns="columns"
					:data="tableList"
					:scroll-x="940">
				</n-data-table>
			</template>
			<template #pageRight>
				<bt-table-page
					v-model:page="tableParams.page"
					v-model:page-size="tableParams.page_size"
					:item-count="tableTotal"
					@refresh="getTableData">
				</bt-table-page>
			</template>
		</bt-table-layout>
	</modal>
</template>

<script lang="tsx" setup>
import { DataTableColumns } from 'naive-ui'
import { useModal } from '@/hooks/modal/useModal'
import { useTableData } from '@/hooks/useTableData'
import { getMailProviderLogs } from '@/api/modules/market/task'
import type { TaskStatus, TaskStatusDetails } from '../interface'

interface TaskStatusDetailsParams {
	page: number
	page_size: number
	task_id: number
	status: number
	domain: string
}

const { t } = useI18n()

const title = ref('')

const { loading, tableParams, tableList, tableTotal, getTableData } = useTableData<
	TaskStatusDetails,
	TaskStatusDetailsParams
>({
	loading: true,
	immediate: false,
	params: {
		page: 1,
		page_size: 10,
		task_id: 0,
		status: 0,
		domain: '',
	},
	fetchFn: getMailProviderLogs,
})

const columns = ref<DataTableColumns<TaskStatusDetails>>([
	{
		key: 'recipient',
		title: t('market.task.failures.recipient'),
		width: 200,
		ellipsis: { tooltip: true },
	},
	{
		key: 'dsn',
		title: t('market.task.failures.code'),
		width: 70,
	},
	{
		key: 'description',
		title: t('market.task.failures.answer'),
		ellipsis: { tooltip: { contentStyle: { maxWidth: '480px', wordBreak: 'break-word' } } },
	},
	{
		key: 'relay',
		title: t('market.task.failures.relay'),
		width: 190,
		ellipsis: { tooltip: true },
	},
	{
		key: 'delay',
		title: t('market.task.failures.delay'),
		align: 'right',
		width: 90,
	},
	{
		key: 'delays',
		title: t('market.task.failures.delays'),
		width: 140,
		ellipsis: { tooltip: true },
	},
])

const [Modal, modalApi] = useModal({
	onChangeState: isOpen => {
		if (isOpen) {
			const state = modalApi.getState<{ status: number; taskId: number; row: TaskStatus }>()
			const { status, taskId, row } = state
			if (row) {
				title.value = t('market.task.failures.detailTitle', { provider: row.domain })
				tableParams.value.page = 1
				tableParams.value.status = status
				tableParams.value.task_id = taskId
				tableParams.value.domain = row.domain
				getTableData()
			}
		} else {
			tableList.value = []
		}
	},
})
</script>

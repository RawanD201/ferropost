<template>
	<modal :title="title" :width="600" :footer="false">
		<n-data-table
			class="pt-8px"
			:loading="loading"
			:columns="columns"
			:data="tableList"
			:max-height="420">
			<template #empty>
				<bt-table-help :title="t('market.task.failures.empty')"></bt-table-help>
			</template>
		</n-data-table>
		<details-modal />
	</modal>
</template>

<script lang="tsx" setup>
import { DataTableColumns, NButton } from 'naive-ui'
import { isArray } from '@/utils'
import { useModal } from '@/hooks/modal/useModal'
import { getMailProvider } from '@/api/modules/market/task'
import type { Task, TaskStatus } from '../interface'

import TaskStatusDetails from './TaskStatusDetails.vue'

const { t } = useI18n()

const title = ref('')

const loading = ref(false)

const search = reactive({
	status: 0,
	task_id: 0,
})

const tableList = ref<TaskStatus[]>([])

const columns = ref<DataTableColumns<TaskStatus>>([
	{
		key: 'domain',
		title: t('market.task.failures.provider'),
		ellipsis: { tooltip: true },
	},
	{
		key: 'count',
		title: t('market.task.failures.count'),
		align: 'right',
		width: 120,
	},
	{
		key: 'active',
		title: t('common.columns.actions'),
		align: 'right',
		width: 120,
		render: row => {
			return (
				<NButton
					text
					type="primary"
					onClick={() => {
						handleShowDetails(row)
					}}>
					{t('market.task.failures.reasons')}
				</NButton>
			)
		},
	},
])

const [DetailsModal, detailsModalApi] = useModal({
	component: TaskStatusDetails,
})

const handleShowDetails = (row: TaskStatus) => {
	detailsModalApi.setState({ taskId: search.task_id, status: search.status, row })
	detailsModalApi.open()
}

const getTableData = async () => {
	try {
		loading.value = true
		const res = await getMailProvider(toRaw(search))
		if (isArray<TaskStatus>(res)) {
			tableList.value = res
		}
	} finally {
		loading.value = false
	}
}

const [Modal, modalApi] = useModal({
	onChangeState: isOpen => {
		if (isOpen) {
			const state = modalApi.getState<{ row: Pick<Task, 'id' | 'subject'> }>()
			const { row } = state
			if (row) {
				tableList.value = []
				search.task_id = row.id
				title.value = t('market.task.failures.title', { subject: row.subject })
				getTableData()
			}
		} else {
			tableList.value = []
		}
	},
})
</script>

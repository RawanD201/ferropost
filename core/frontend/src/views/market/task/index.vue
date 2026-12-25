<template>
	<div>
		<bt-table-layout>
			<template #toolsLeft>
				<n-button type="primary" @click="handleAdd">
					{{ t('market.task.actions.add') }}
				</n-button>
			</template>
			<template #toolsRight>
				<bt-search
					v-model:value="tableParams.keyword"
					:width="280"
					:placeholder="t('market.task.search.subjectPlaceholder')"
					@search="() => getTableData(true)">
				</bt-search>
			</template>
			<template #table>
				<n-data-table
					:loading="loading"
					:columns="columns"
					:data="tableList"
					:row-key="(row: Task) => row.id"
					:scroll-x="scrollX">
					<template #empty>
						<bt-table-help
							:title="t(tableParams.keyword ? 'market.task.empty.noMatch' : 'market.task.empty.title')"
							:text="tableParams.keyword ? '' : t('market.task.empty.text')">
						</bt-table-help>
					</template>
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
			<template #modal>
				<status-modal />
				<detail-modal />
			</template>
		</bt-table-layout>
	</div>
</template>

<script lang="tsx" setup>
import { DataTableColumns, NButton, NProgress, NTag } from 'naive-ui'
import { useModal } from '@/hooks/modal/useModal'
import { useTableData } from '@/hooks/useTableData'
import { confirm, formatDurationHighest, formatTime } from '@/utils'
import { deleteTask, getTaskList, pauseTask, resumeTask } from '@/api/modules/market/task'
import { TaskProcess } from './interface'
import type { Task, TaskParams } from './interface'

import BtRowActions from '@/components/base/bt-row-actions/index.vue'
import type { RowAction } from '@/components/base/bt-row-actions/index.vue'
import TaskDetail from './components/TaskDetail.vue'
import TaskStatus from './components/TaskStatus.vue'

const { t } = useI18n()

const { loading, tableParams, tableList, tableTotal, getTableData } = useTableData<
	Task,
	TaskParams
>({
	loading: true,
	immediate: true,
	params: {
		page: 1,
		page_size: 10,
		keyword: '',
	},
	fetchFn: getTaskList,
})

// A finished campaign is complete; its counters may still be on their way
const renderStatus = (row: Task) => {
	if (row.task_process === TaskProcess.Done) {
		return (
			<NTag size="small" bordered={false} type="success">
				{t('market.task.status.done')}
			</NTag>
		)
	}
	const sending = row.task_process === TaskProcess.Sending
	return (
		<div class="flex items-center gap-8px">
			<NTag size="small" bordered={false} type={sending ? 'info' : 'warning'}>
				{t(
					sending
						? 'market.task.status.processing'
						: row.task_process === TaskProcess.Paused
							? 'market.task.status.paused'
							: 'market.task.status.pending'
				)}
			</NTag>
			<NProgress
				class="flex-1"
				type="line"
				height={4}
				percentage={row.progress}
				processing={sending}
				showIndicator={false}
			/>
			<span class="text-desc">{row.progress}%</span>
		</div>
	)
}

const getActions = (row: Task): RowAction[] => {
	const analytics = {
		key: 'analytics',
		label: t('market.task.actions.analytics'),
		onClick: () => handleGoAnalytics(row),
	}
	const detail = {
		key: 'detail',
		label: t('market.task.actions.detail'),
		onClick: () => handleDetail(row),
	}
	const common = [
		{ key: 'copy', label: t('common.actions.copy'), onClick: () => handleCopy(row) },
		{
			key: 'delete',
			label: t('common.actions.delete'),
			danger: true,
			onClick: () => handleDelete(row),
		},
	]
	if (row.task_process === TaskProcess.Done) return [analytics, detail, ...common]

	const paused = row.task_process === TaskProcess.Paused
	const status = {
		key: 'status',
		label: t(paused ? 'market.task.actions.send' : 'market.task.actions.pause'),
		onClick: () => handleSetStatus(row),
	}
	const edit = { key: 'edit', label: t('common.actions.edit'), onClick: () => handleEdit(row) }
	if (row.task_process === TaskProcess.Sending) return [status, analytics, detail, ...common]
	// One that waits for its time has nothing to pause yet
	return [...(paused ? [status] : []), edit, analytics, detail, ...common]
}

// This column only takes space when there is something to show in it
const hasEstimate = computed(() =>
	tableList.value.some(
		row => row.task_process !== TaskProcess.Done && row.estimated_time_with_warmup >= 0
	)
)

const scrollX = computed(() => 1000 + (hasEstimate.value ? 100 : 0))

// Table columns
const columns = computed<DataTableColumns<Task>>(() => [
	{
		key: 'subject',
		title: t('market.task.columns.subject'),
		ellipsis: { tooltip: true },
		render: row => <span class="font-500 text-basic">{row.subject}</span>,
	},
	{
		key: 'addresser',
		title: t('market.task.columns.sender'),
		width: 170,
		ellipsis: { tooltip: true },
	},
	{
		key: 'active',
		title: t('market.task.columns.status'),
		width: 170,
		render: renderStatus,
	},
	{
		key: 'recipient_count',
		title: t('market.task.columns.recipients'),
		align: 'right',
		width: 90,
	},
	{
		key: 'success_count',
		title: t('market.task.columns.success'),
		align: 'right',
		width: 90,
	},
	{
		key: 'error_count',
		title: t('market.task.columns.failed'),
		align: 'right',
		width: 106,
		render: row =>
			row.error_count > 0 ? (
				<NButton
					type="error"
					text
					title={t('market.task.failures.open')}
					onClick={() => handleShowError(row)}>
					{row.error_count}
				</NButton>
			) : (
				0
			),
	},
	...(hasEstimate.value
		? [
				{
					key: 'estimated_time_with_warmup',
					title: t('market.task.columns.estimatedTime'),
					width: 100,
					render: (row: Task) =>
						row.task_process !== TaskProcess.Done && row.estimated_time_with_warmup >= 0
							? formatDurationHighest(row.estimated_time_with_warmup)
							: '--',
				},
			]
		: []),
	{
		key: 'create_time',
		title: t('market.task.columns.time'),
		width: 106,
		render: row => formatTime(row.create_time, 'yyyy-MM-dd'),
	},
	{
		title: t('common.columns.actions'),
		key: 'actions',
		align: 'right',
		fixed: 'right',
		width: 184,
		render: row => <BtRowActions actions={getActions(row)} />,
	},
])

const router = useRouter()

const handleAdd = () => {
	router.push('/market/task/edit')
}

const handleGoAnalytics = (row: Task) => {
	router.push(`/market/task/analytics/${row.id}`)
}

const handleCopy = (row: Task) => {
	router.push(`/market/task/edit?task_id=${row.id}`)
}

const handleSetStatus = (row: Task) => {
	confirm({
		title: t('market.task.changeStatus.title', { subject: row.subject }),
		content:
			row.task_process === TaskProcess.Paused
				? t('market.task.changeStatus.startConfirm')
				: t('market.task.changeStatus.pauseConfirm'),
		onConfirm: async () => {
			if (row.task_process === TaskProcess.Paused) {
				await resumeTask({ task_id: row.id })
			} else {
				await pauseTask({ task_id: row.id })
			}
			getTableData()
		},
	})
}

const [StatusModal, statusModalApi] = useModal({
	component: TaskStatus,
})

const handleShowError = (row: Task) => {
	statusModalApi.setState({ row })
	statusModalApi.open()
}

const [DetailModal, detailModalApi] = useModal({
	component: TaskDetail,
})

const handleDetail = (row: Task) => {
	detailModalApi.setState({ row })
	detailModalApi.open()
}

const handleDelete = (row: Task) => {
	confirm({
		title: t('market.task.delete.title'),
		content: t('market.task.delete.confirm', { subject: row.subject }),
		confirmText: t('common.actions.delete'),
		confirmType: 'error',
		onConfirm: async () => {
			await deleteTask({ id: row.id })
			getTableData()
		},
	})
}

const handleEdit = (row: Task) => {
	router.push(`/market/task/edit?task_id=${row.id}&type=edit`)
}
</script>

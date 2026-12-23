<template>
	<bt-table-layout>
		<template #toolsLeft>
			<div class="w-200px">
				<n-select
					v-model:value="tableParams.state"
					:options="stateOptions"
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
		<template #table>
			<n-data-table v-bind="tableProps" :columns="columns" :scroll-x="760">
				<template #empty>
					<bt-table-help :title="t('series.people.empty')" text=""></bt-table-help>
				</template>
			</n-data-table>
		</template>
		<template #pageRight>
			<bt-table-page v-bind="pageProps" @refresh="fetchTable"></bt-table-page>
		</template>
	</bt-table-layout>
</template>

<script lang="ts" setup>
import type { DataTableColumns } from 'naive-ui'
import { formatTime } from '@/utils'
import { useDataTable } from '@/hooks/useDataTable'
import { getSeriesPeople } from '@/api/modules/market/series'
import type { SeriesPerson, SeriesStep } from '../interface'

const { id, steps } = defineProps<{ id: number; steps: SeriesStep[] }>()

const { t } = useI18n()

const { tableParams, tableProps, pageProps, fetchTable, resetTable } = useDataTable<SeriesPerson>({
	params: { id, state: '', keyword: '', page: 1, page_size: 10 },
	rowKey: row => row.email,
	fetchFn: getSeriesPeople,
})

const stateOptions = computed(() => [
	{ value: '', label: t('series.people.all') },
	...['running', 'done', 'left'].map(value => ({ value, label: t(`series.columns.${value}`) })),
])

/** The mail they are waiting for */
const next = (row: SeriesPerson) => {
	if (row.state !== 'running') return '--'
	const at = steps.findIndex(step => step.id === row.after_step) + 1
	const step = steps[at]
	return step ? `${at + 1}. ${step.subject}` : '--'
}

const columns = computed<DataTableColumns<SeriesPerson>>(() => [
	{
		key: 'email',
		title: t('market.task.failures.recipient'),
		minWidth: 200,
		ellipsis: { tooltip: true },
	},
	{
		key: 'state',
		title: t('market.task.columns.status'),
		width: 140,
		render: row => t(`series.columns.${row.state}`),
	},
	{
		key: 'start_time',
		title: t('series.people.entered'),
		width: 170,
		render: row => formatTime(row.start_time),
	},
	{ key: 'next', title: t('series.people.next'), minWidth: 180, ellipsis: { tooltip: true }, render: next },
	{
		key: 'due_at',
		title: t('series.people.due'),
		width: 170,
		render: row => (row.state === 'running' ? formatTime(row.due_at) : '--'),
	},
])

defineExpose({ refresh: fetchTable })
</script>

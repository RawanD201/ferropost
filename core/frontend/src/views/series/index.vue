<template>
	<div class="p-24px">
		<div class="bt-title">{{ t('layout.menu.series') }}</div>
		<bt-table-layout>
			<template #toolsLeft>
				<n-button type="primary" @click="router.push('/series/edit')">
					{{ t('series.add') }}
				</n-button>
			</template>
			<template #toolsRight>
				<bt-search
					v-model:value="tableParams.keyword"
					:width="280"
					:placeholder="t('series.search')"
					@search="() => resetTable()">
				</bt-search>
			</template>
			<template #table>
				<n-data-table v-bind="tableProps" :columns="columns" :scroll-x="980">
					<template #empty>
						<bt-table-help
							:title="t(tableParams.keyword ? 'series.empty.noMatch' : 'series.empty.title')"
							:text="tableParams.keyword ? '' : t('series.empty.text')">
						</bt-table-help>
					</template>
				</n-data-table>
			</template>
			<template #pageRight>
				<bt-table-page v-bind="pageProps" @refresh="fetchTable"></bt-table-page>
			</template>
			<template #modal>
				<start-modal />
			</template>
		</bt-table-layout>
	</div>
</template>

<script lang="tsx" setup>
import type { DataTableColumns } from 'naive-ui'
import { confirm } from '@/utils'
import { useDataTable } from '@/hooks/useDataTable'
import { deleteSeries, getSeriesList } from '@/api/modules/market/series'
import { useSeriesSwitch } from './useSeriesSwitch'
import type { Series } from './interface'

import BtRowActions from '@/components/base/bt-row-actions/index.vue'
import SeriesState from './components/SeriesState.vue'

const { t } = useI18n()

const router = useRouter()

const { tableParams, tableProps, pageProps, fetchTable, resetTable } = useDataTable<Series>({
	params: { page: 1, page_size: 10, keyword: '' },
	fetchFn: getSeriesList,
})

const { StartModal, start, pause } = useSeriesSwitch(fetchTable)

const handleDelete = (row: Series) => {
	confirm({
		title: t('series.delete.title'),
		content: t('series.delete.text', { name: row.name }),
		confirmText: t('common.actions.delete'),
		confirmType: 'error',
		onConfirm: async () => {
			await deleteSeries(row.id)
			fetchTable()
		},
	})
}

const columns = computed<DataTableColumns<Series>>(() => [
	{
		key: 'name',
		title: t('series.columns.name'),
		minWidth: 200,
		ellipsis: { tooltip: true },
		render: row => <span class="font-500 text-basic">{row.name}</span>,
	},
	{
		key: 'group_name',
		title: t('series.columns.group'),
		width: 200,
		ellipsis: { tooltip: true },
		render: row => {
			if (!row.group_id) return <span class="text-error">{t('series.groupDeleted')}</span>
			return row.starts_on === 'tagged' ? `${row.group_name} · ${row.tag_name || '--'}` : row.group_name
		},
	},
	{
		key: 'active',
		title: t('market.task.columns.status'),
		width: 130,
		render: row => <SeriesState series={row} />,
	},
	{ key: 'step_count', title: t('series.columns.mails'), align: 'right', width: 90 },
	{ key: 'running', title: t('series.columns.running'), align: 'right', width: 110 },
	{ key: 'done', title: t('series.columns.done'), align: 'right', width: 110 },
	{
		title: t('common.columns.actions'),
		key: 'actions',
		align: 'right',
		fixed: 'right',
		width: 190,
		render: row => (
			<BtRowActions
				actions={[
					row.active
						? { key: 'pause', label: t('market.task.actions.pause'), onClick: () => pause(row) }
						: { key: 'start', label: t('series.start.action'), onClick: () => start(row) },
					{
						key: 'results',
						label: t('series.results.action'),
						onClick: () => router.push(`/series/${row.id}`),
					},
					{
						key: 'edit',
						label: t('common.actions.edit'),
						onClick: () => router.push(`/series/edit?id=${row.id}`),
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
])
</script>

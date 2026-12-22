<template>
	<bt-table-layout>
		<template #toolsLeft>
			<div class="w-200px">
				<n-select
					v-model:value="tableParams.type"
					:filterable="true"
					:options="typeOptions"
					@update:value="() => resetTable()">
				</n-select>
			</div>
			<bt-search
				v-model:value="tableParams.keyword"
				:width="260"
				:placeholder="$t('logs.search.placeholder')"
				@search="() => resetTable()">
			</bt-search>
		</template>
		<template #table>
			<n-data-table v-bind="tableProps" :columns="columns" :scroll-x="860">
				<template #empty>
					<bt-table-help :title="$t('logs.empty.title')" :text="$t('logs.empty.text')"></bt-table-help>
				</template>
			</n-data-table>
		</template>
		<template #pageRight>
			<bt-table-page v-bind="pageProps" @refresh="fetchTable"> </bt-table-page>
		</template>
	</bt-table-layout>
</template>

<script lang="ts" setup>
import { DataTableColumns, SelectOption } from 'naive-ui'
import { formatTime, isObject } from '@/utils'
import { useDataTable } from '@/hooks/useDataTable'
import { getLogsList, getLogsType } from './controller'
import type { Logs } from './types'

const { t } = useI18n()

const columns: DataTableColumns<Logs> = [
	{
		key: 'addtime',
		title: t('logs.table.columns.operatingTime'),
		width: 170,
		render: row => formatTime(row.addtime),
	},
	{
		key: 'username',
		title: t('logs.table.columns.username'),
		width: 140,
		ellipsis: {
			tooltip: true,
		},
	},
	{
		key: 'type',
		title: t('logs.table.columns.type'),
		width: 200,
		ellipsis: {
			tooltip: true,
		},
	},
	{
		key: 'log',
		title: t('logs.table.columns.details'),
		ellipsis: {
			tooltip: true,
		},
	},
	{
		key: 'ip',
		title: 'IP',
		width: 150,
		className: 'font-mono',
		ellipsis: {
			tooltip: true,
		},
	},
]

const { tableParams, tableProps, pageProps, fetchTable, resetTable } = useDataTable<Logs>({
	params: {
		type: '',
		keyword: '',
		page: 1,
		page_size: 10,
	},
	immediate: true,
	fetchFn: getLogsList,
})

const typeOptions = ref<SelectOption[]>([])

const getTypeOptions = async () => {
	const res = await getLogsType()
	if (isObject<Record<string, string>>(res)) {
		typeOptions.value = Object.entries(res).map(([, value]) => ({
			label: value,
			value: value,
		}))
		typeOptions.value.unshift({
			label: t('logs.filter.all'),
			value: '',
		})
	}
}

getTypeOptions()
</script>

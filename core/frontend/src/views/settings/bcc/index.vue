<template>
	<bt-table-layout>
		<template #toolsLeft>
			<n-button type="primary" @click="handleAdd">{{ $t('settings.bcc.add') }}</n-button>
		</template>
		<template #toolsRight>
			<n-button @click="handleRefresh">
				{{ $t('common.actions.refresh') }}
			</n-button>
		</template>
		<template #table>
			<n-data-table :loading="loading" :columns="columns" :data="tableList">
				<template #empty>
					<bt-table-help
						:title="t('settings.bcc.empty.title')"
						:text="t('settings.bcc.empty.text')">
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
			<form-modal />
		</template>
	</bt-table-layout>
</template>

<script lang="tsx" setup>
import { DataTableColumns, NTag } from 'naive-ui'
import { confirm } from '@/utils'
import { useTableData } from '@/hooks/useTableData'
import { useModal } from '@/hooks/modal/useModal'
import { deleteBcc, getBccList } from '@/api/modules/settings/bcc'
import RowActions from '@/components/base/bt-row-actions/index.vue'
import type { Bcc, BccParams } from './types/base'
import BccForm from './components/BccForm.vue'

const { t } = useI18n()

const { tableParams, tableList, loading, tableTotal, getTableData } = useTableData<Bcc, BccParams>({
	loading: true,
	immediate: true,
	params: {
		page: 1,
		page_size: 10,
		domain: '',
		keyword: '',
	},
	fetchFn: getBccList,
})

const columns: DataTableColumns<Bcc> = [
	{
		key: 'address',
		title: () => t('settings.bcc.needCopy'),
		ellipsis: {
			tooltip: true,
		},
	},
	{
		key: 'goto',
		title: () => t('settings.bcc.copyTo'),
		ellipsis: {
			tooltip: true,
		},
	},
	{
		key: 'type',
		title: () => t('settings.bcc.type'),
		width: 170,
		render: row =>
			row.type === 'recipient' ? t('settings.bcc.types.recipient') : t('settings.bcc.types.sender'),
	},
	{
		key: 'active',
		title: () => t('settings.bcc.status'),
		width: 110,
		render: row => (
			<NTag size="small" bordered={false} type={row.active === 1 ? 'success' : 'default'}>
				{row.active === 1 ? t('settings.bcc.active') : t('settings.bcc.inactive')}
			</NTag>
		),
	},
	{
		title: t('common.columns.actions'),
		key: 'actions',
		align: 'right',
		width: 150,
		render: row => (
			<RowActions
				actions={[
					{ key: 'edit', label: t('common.actions.edit'), onClick: () => handleEdit(row) },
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

const [FormModal, formModalApi] = useModal({
	component: BccForm,
	state: {
		isEdit: false,
		refresh: getTableData,
	},
})

const handleAdd = () => {
	formModalApi.setState({ isEdit: false, row: null })
	formModalApi.open()
}

const handleRefresh = () => {
	getTableData(true)
}

const handleEdit = (row: Bcc) => {
	formModalApi.setState({ isEdit: true, row })
	formModalApi.open()
}

const handleDelete = (row: Bcc) => {
	confirm({
		title: t('settings.bcc.delete.title'),
		content: t('settings.bcc.delete.content', { address: row.address, goto: row.goto }),
		confirmText: t('common.actions.delete'),
		confirmType: 'error',
		onConfirm: async () => {
			await deleteBcc({ id: row.id })
			getTableData()
		},
	})
}
</script>

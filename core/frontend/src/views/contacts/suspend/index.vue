<template>
	<div>
		<bt-table-layout>
			<template #toolsLeft>
				<n-button type="primary" @click="handleShowScan">
					{{ $t('contacts.suspend.buttons.scanInvalidDomains') }}
				</n-button>
				<n-button @click="handleShowScanLogs">
					{{ $t('contacts.suspend.buttons.scanLogs') }}
				</n-button>
				<n-button :disabled="tableTotal === 0" @click="handleClear">
					{{ $t('contacts.suspend.buttons.clear') }}
				</n-button>
			</template>
			<template #toolsRight>
				<label class="flex items-center gap-8px mr-8px cursor-pointer">
					<span>{{ $t('contacts.suspend.buttons.autoBlockFailedEmails') }}</span>
					<n-switch
						:value="autoScan"
						:loading="savingAutoScan"
						size="small"
						@update:value="handleUpdateAutoScan">
					</n-switch>
				</label>
				<bt-search
					v-model:value="tableParams.keyword"
					:width="220"
					:placeholder="$t('contacts.suspend.search.emailPlaceholder')"
					@search="resetTable">
				</bt-search>
			</template>
			<template #table>
				<n-data-table v-bind="tableProps" :columns="columns">
					<template #empty>
						<bt-table-help
							:title="t(`contacts.suspend.empty.${tableParams.keyword ? 'noMatch' : 'title'}`)"
							:text="tableParams.keyword ? '' : t('contacts.suspend.empty.text')">
						</bt-table-help>
					</template>
				</n-data-table>
			</template>
			<template #pageRight>
				<bt-table-page v-bind="pageProps" @refresh="fetchTable"> </bt-table-page>
			</template>
			<template #modal>
				<scan-modal></scan-modal>
				<scan-logs-modal></scan-logs-modal>
			</template>
		</bt-table-layout>
	</div>
</template>

<script lang="tsx" setup>
import { DataTableColumns, NTag } from 'naive-ui'
import { confirm, formatTime, isNumber } from '@/utils'
import { useDataTable } from '@/hooks/useDataTable'
import { useModal } from '@/hooks/modal/useModal'
import {
	clearSuspend,
	deleteSuspend,
	getAutoScan,
	getSuspendList,
	setAutoScan,
} from '@/api/modules/contacts/suspend'
import type { Suspend, SuspendParams } from './types/base'

import BtRowActions from '@/components/base/bt-row-actions/index.vue'
import Scan from './components/Scan.vue'
import ScanLogs from './components/ScanLogs.vue'

const { t } = useI18n()

const autoScan = ref(false)

const savingAutoScan = ref(false)

const getScanStatus = async () => {
	const res = await getAutoScan()
	if (isNumber(res)) {
		autoScan.value = res === 1
	}
}

getScanStatus()

const handleUpdateAutoScan = async (value: boolean) => {
	try {
		savingAutoScan.value = true
		await setAutoScan({ oper: value ? 1 : 0 })
		autoScan.value = value
	} finally {
		savingAutoScan.value = false
	}
}

const [ScanModal, scanModalApi] = useModal({
	component: Scan,
	state: {
		showLogs: () => {
			scanLogsModalApi.open()
		},
	},
})

const handleShowScan = () => {
	scanModalApi.open()
}

const [ScanLogsModal, scanLogsModalApi] = useModal({
	component: ScanLogs,
})

const handleShowScanLogs = () => {
	scanLogsModalApi.open()
}

const handleClear = () => {
	confirm({
		title: t('contacts.suspend.confirm.clear.title'),
		content: t('contacts.suspend.confirm.clear.content'),
		confirmText: t('contacts.suspend.buttons.clear'),
		confirmType: 'error',
		onConfirm: async () => {
			await clearSuspend()
			fetchTable()
		},
	})
}

const { tableParams, tableTotal, tableProps, pageProps, fetchTable, resetTable } = useDataTable<
	Suspend,
	SuspendParams
>({
	params: {
		page: 1,
		page_size: 10,
		status: 1,
		keyword: '',
	},
	fetchFn: getSuspendList,
})

const columns = ref<DataTableColumns<Suspend>>([
	{
		key: 'recipient',
		title: t('contacts.suspend.columns.email'),
		width: '28%',
		ellipsis: { tooltip: true },
	},
	{
		key: 'description',
		title: t('contacts.suspend.columns.description'),
		ellipsis: { tooltip: { contentStyle: { maxWidth: '480px' } } },
		render: row => row.description || '--',
	},
	{
		key: 'state',
		title: t('contacts.suspend.columns.status'),
		width: 120,
		render: row => {
			const blocked = row.state || row.count >= 3
			return (
				<NTag size="small" bordered={false} type={blocked ? 'error' : 'warning'}>
					{t(`contacts.suspend.status.${blocked ? 'invalid' : 'checking'}`)}
				</NTag>
			)
		},
	},
	{
		key: 'create_time',
		title: t('contacts.suspend.columns.addTime'),
		width: 160,
		render: row => formatTime(row.create_time, 'yyyy-MM-dd HH:mm'),
	},
	{
		title: t('common.columns.actions'),
		key: 'actions',
		align: 'right',
		width: 100,
		render: row => (
			<BtRowActions
				actions={[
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

const handleDelete = (row: Suspend) => {
	confirm({
		title: t('contacts.suspend.confirm.delete.title'),
		content: t('contacts.suspend.confirm.delete.content', { email: row.recipient }),
		confirmText: t('common.actions.delete'),
		confirmType: 'error',
		onConfirm: async () => {
			await deleteSuspend({ id: row.id })
			fetchTable()
		},
	})
}
</script>

<template>
	<div class="p-24px">
		<div class="bt-title">{{ t('layout.menu.mailboxes') }}</div>
		<bt-table-layout>
			<template #toolsLeft>
				<n-button type="primary" @click="handleAdd">{{ t('mailbox.actions.add') }}</n-button>
				<n-button @click="handleBatchAdd">{{ $t('mailbox.actions.batchAdd') }}</n-button>
				<n-button @click="handleImport">{{ $t('common.actions.import') }}</n-button>
				<n-button @click="handleExport">{{ t('mailbox.actions.exportAll') }}</n-button>
			</template>
			<template #toolsRight>
				<div class="w-200px">
					<domain-select v-model:value="tableParams.domain" @update:value="() => resetTable()">
					</domain-select>
				</div>
				<bt-search
					v-model:value="tableParams.keyword"
					:width="240"
					:placeholder="t('mailbox.search.usernamePlaceholder')"
					@search="() => resetTable()">
				</bt-search>
			</template>
			<template #table>
				<n-data-table v-bind="tableProps" :columns="columns" :scroll-x="860">
					<template #empty>
						<bt-table-help
							v-if="!tableProps.loading"
							:title="t(filtered ? 'mailbox.empty.noMatch' : 'mailbox.empty.title')"
							:text="filtered ? '' : t('mailbox.empty.text')">
						</bt-table-help>
						<div v-else class="h-120px"></div>
					</template>
				</n-data-table>
			</template>
			<template #pageLeft>
				<bt-table-batch v-bind="batchProps" :options="batchOptions" @select="handleBatchSelect">
				</bt-table-batch>
			</template>
			<template #pageRight>
				<bt-table-page v-bind="pageProps" @refresh="fetchTable"> </bt-table-page>
			</template>
			<template #modal>
				<form-modal></form-modal>
				<batch-add-modal ref="batchAddRef" @refresh="fetchTable" @created="showCreated">
				</batch-add-modal>
				<created-modal ref="createdRef"></created-modal>
				<import-modal ref="importRef" @refresh="fetchTable"></import-modal>
				<copy-modal></copy-modal>
				<export-modal ref="exportRef"></export-modal>
			</template>
		</bt-table-layout>
	</div>
</template>

<script lang="tsx" setup>
import { DataTableColumns, NSwitch } from 'naive-ui'
import { useBrowserLocation } from '@vueuse/core'
import { confirm, getByteUnit } from '@/utils'
import { useModal } from '@/hooks/modal/useModal'
import { useCopy } from '@/hooks/useCopy'
import { useDataTable } from '@/hooks/useDataTable'
import { deleteMailbox, getMailboxList, updateMailbox } from '@/api/modules/mailbox'
import { CreatedMailbox, MailBox, MailBoxParams } from './interface'

import RowActions from '@/components/base/bt-row-actions/index.vue'
import DomainSelect from './components/DomainSelect.vue'
import MailboxCopy from './components/MailboxCopy.vue'
import MailboxForm from './components/MailboxForm.vue'
import BatchAddModal from './components/MailboxBatchAdd.vue'
import CreatedModal from './components/MailboxCreated.vue'
import ImportModal from './components/MailboxImport.vue'
import ExportModal from './components/MailboxExport.vue'

const location = useBrowserLocation()

const { t } = useI18n()

const { copyText } = useCopy()

const batchAddRef = useTemplateRef('batchAddRef')

const handleBatchAdd = () => {
	batchAddRef.value?.open()
}

const createdRef = useTemplateRef('createdRef')

const showCreated = (created: CreatedMailbox[]) => {
	createdRef.value?.open(created)
}

const importRef = useTemplateRef('importRef')

const handleImport = () => {
	importRef.value?.open()
}

const exportRef = useTemplateRef('exportRef')

const handleExport = () => {
	exportRef.value?.open(tableParams.value.domain)
}

const { tableParams, tableProps, pageProps, batchProps, fetchTable, resetTable } = useDataTable<
	MailBox,
	MailBoxParams
>({
	loading: true,
	immediate: true,
	params: {
		page: 1,
		page_size: 10,
		domain: location.value.state?.domain || '',
		keyword: '',
	},
	rowKey: row => row.username,
	fetchFn: getMailboxList,
})

const filtered = computed(() => !!(tableParams.value.domain || tableParams.value.keyword))

const copyLogin = (row: MailBox) =>
	copyText(
		t('mailbox.loginInfo.template', {
			webmail: `${window.location.origin}/roundcube`,
			username: row.username,
			mx: row.mx,
			apple: `${window.location.origin}/mail/apple.mobileconfig?emailaddress=${encodeURIComponent(row.username)}`,
		})
	)

const columns: DataTableColumns<MailBox> = [
	{
		type: 'selection',
		width: 40,
	},
	{
		key: 'username',
		title: t('mailbox.columns.username'),
		minWidth: 220,
		ellipsis: {
			tooltip: true,
		},
		render: row => <span class="text-basic">{row.username}</span>,
	},
	{
		key: 'is_admin',
		title: t('mailbox.columns.type'),
		width: 120,
		render: row => t(row.is_admin === 1 ? 'mailbox.userType.admin' : 'mailbox.userType.general'),
	},
	{
		key: 'quota',
		title: t('mailbox.columns.storage'),
		width: 180,
		align: 'right',
		render: row => {
			const limit = row.quota_active === 1 ? getByteUnit(row.quota) : t('mailbox.noLimit')
			return `${getByteUnit(row.used_quota)} / ${limit}`
		},
	},
	{
		key: 'status',
		title: t('mailbox.columns.status'),
		width: 130,
		render: row => (
			<NSwitch
				value={row.active}
				checkedValue={1}
				uncheckedValue={0}
				size="small"
				aria-label={`${t('mailbox.columns.status')}: ${row.username}`}
				onUpdateValue={(val: number) => handleStatusChange(row, val)}
			/>
		),
	},
	{
		title: t('common.columns.actions'),
		key: 'actions',
		align: 'right',
		width: 200,
		render: row => (
			<RowActions
				actions={[
					{ key: 'copy', label: t('mailbox.actions.copyLogin'), onClick: () => copyLogin(row) },
					{ key: 'edit', label: t('common.actions.edit'), onClick: () => handleEdit(row) },
					{
						key: 'copy-mail',
						label: t('mailbox.copy.action'),
						onClick: () => handleCopyMail(row),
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

const [FormModal, formModalApi] = useModal({
	component: MailboxForm,
	state: {
		isEdit: false,
		refresh: fetchTable,
		created: showCreated,
	},
})

const [CopyModal, copyModalApi] = useModal({
	component: MailboxCopy,
	state: { mailbox: '' },
})

const handleCopyMail = (row: MailBox) => {
	copyModalApi.setState({ mailbox: row.username })
	copyModalApi.open()
}

const handleAdd = () => {
	formModalApi.setState({ isEdit: false, row: null })
	formModalApi.open()
}

const handleStatusChange = async (row: MailBox, val: number) => {
	await updateMailbox({
		full_name: row.full_name,
		local_part: row.local_part,
		domain: row.domain,
		password: '',
		quota: row.quota,
		quota_active: row.quota_active,
		isAdmin: row.is_admin,
		active: val,
	})
	row.active = val
}

const handleEdit = (row: MailBox) => {
	formModalApi.setState({ isEdit: true, row })
	formModalApi.open()
}

const handleDelete = (row: MailBox) => {
	confirm({
		title: t('mailbox.delete.title'),
		content: t('mailbox.delete.confirm', { name: row.username }),
		confirmText: t('common.actions.delete'),
		confirmType: 'error',
		onConfirm: async () => {
			await deleteMailbox({ emails: [row.username] })
			fetchTable()
		},
	})
}

const batchOptions = [
	{
		label: t('common.actions.delete'),
		value: 'delete',
	},
]

const handleBatchSelect = (key: string, keys: string[]) => {
	switch (key) {
		case 'delete':
			handleBatchDelete(keys)
			break
	}
}

const handleBatchDelete = (keys: string[]) => {
	confirm({
		title: t('mailbox.actions.batchDelete'),
		content: t('mailbox.delete.batchConfirm', { count: keys.length }),
		confirmText: t('common.actions.delete'),
		confirmType: 'error',
		onConfirm: async () => {
			await deleteMailbox({ emails: keys })
			fetchTable()
		},
	})
}
</script>

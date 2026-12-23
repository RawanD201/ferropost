<template>
	<div class="p-24px">
		<div class="bt-title mb-4px!">{{ $t('smtp.title') }}</div>
		<p class="mb-20px text-default">{{ $t('smtp.description') }}</p>
		<bt-table-layout>
			<template #toolsLeft>
				<n-dropdown
					placement="bottom-start"
					trigger="click"
					:options="addDropdownOptions"
					@select="handleSelectAdd">
					<n-button type="primary" icon-placement="right">
						{{ $t('smtp.add') }}
						<template #icon>
							<i class="i-lucide-chevron-down"></i>
						</template>
					</n-button>
				</n-dropdown>
			</template>
			<template #table>
				<n-data-table
					:loading="loading"
					:columns="columns"
					:data="smtpServices"
					:row-key="(row: SmtpService) => row.id"
					:scroll-x="1170">
					<template #empty>
						<bt-table-help
							v-if="!loading"
							:title="$t('smtp.empty.title')"
							:text="$t('smtp.empty.text')">
						</bt-table-help>
						<div v-else class="h-120px"></div>
					</template>
				</n-data-table>
			</template>
			<template #modal>
				<form-modal></form-modal>
				<smtp-dns-modal></smtp-dns-modal>
				<ses-modal></ses-modal>
			</template>
		</bt-table-layout>
	</div>
</template>

<script lang="tsx" setup>
import { DataTableColumns, DropdownOption, NButton, NSwitch } from 'naive-ui'
import { confirm, isArray, isObject } from '@/utils'
import { useModal } from '@/hooks/modal/useModal'
import { deleteSmtp, editSmtp, getSmtpList } from '@/api/modules/smtp'
import { providerLogo } from './providers'
import type { SmtpService } from './types/base'

import RowActions from '@/components/base/bt-row-actions/index.vue'
import SmtpForm from './components/SmtpForm.vue'
import SmtpDns from './components/SmtpDns.vue'
import SesReports from './components/SesReports.vue'
import SmtpStatus from './components/SmtpStatus.vue'

const { t } = useI18n()

const loading = ref(false)

const smtpServices = ref<SmtpService[]>([])

const addDropdownOptions: DropdownOption[] = [
	{ label: 'Gmail', key: 'gmail' },
	{ label: 'Mailgun', key: 'mailgun' },
	{ label: 'AWS SES', key: 'aws' },
	{ label: 'SendGrid', key: 'sendgrid' },
	{ label: 'Brevo', key: 'brevo' },
	{ label: 'Resend', key: 'resend' },
	{ label: 'Postmark', key: 'postmark' },
	{ label: t('smtp.providers.custom'), key: 'custom' },
]

const renderDomains = (row: SmtpService) => (
	<div class="flex items-center gap-10px">
		<span class="truncate" title={row.sender_domains.join(', ')}>
			{row.sender_domains.join(', ') || '–'}
		</span>
		{row.check_spf === 1 && (
			<NButton text type="warning" class="shrink-0" onClick={() => handleShowDns(row)}>
				{t('smtp.card.dnsUpdateRequired')}
			</NButton>
		)}
	</div>
)

const columns: DataTableColumns<SmtpService> = [
	{
		key: 'name',
		title: t('smtp.columns.name'),
		minWidth: 170,
		render: row => (
			<div class="flex items-center gap-10px">
				{providerLogo(row.smtp_name) ? (
					<img src={providerLogo(row.smtp_name)} alt="" class="w-20px h-20px shrink-0" />
				) : (
					<i
						class={[
							row.smtp_name === 'local' ? 'i-lucide-server' : 'i-lucide-mail',
							'text-20px text-desc shrink-0',
						]}></i>
				)}
				<span class="truncate text-basic" title={`${row.smtp_name}: ${row.remark}`}>
					{row.remark || row.smtp_name}
				</span>
			</div>
		),
	},
	{
		key: 'server',
		title: t('smtp.card.server'),
		width: 260,
		ellipsis: { tooltip: true },
		render: row => <span class="font-mono text-12px">{`${row.relay_host}:${row.relay_port}`}</span>,
	},
	{
		key: 'auth_user',
		title: t('smtp.card.username'),
		width: 170,
		ellipsis: { tooltip: true },
		render: row => row.auth_user || '–',
	},
	{
		key: 'domains',
		title: t('smtp.card.domain'),
		width: 200,
		render: renderDomains,
	},
	{
		key: 'status',
		title: t('smtp.columns.connection'),
		width: 130,
		render: row => (
			<SmtpStatus
				value={row.smtp_status.status}
				active={row.active === 1}
				message={row.smtp_status.msg}
			/>
		),
	},
	{
		key: 'active',
		title: t('smtp.columns.active'),
		width: 130,
		render: row => (
			<NSwitch
				value={row.active}
				checkedValue={1}
				uncheckedValue={0}
				size="small"
				aria-label={`${t('smtp.columns.active')}: ${row.remark || row.smtp_name}`}
				onUpdateValue={(val: number) => handleUpdateActive(row, val)}
			/>
		),
	},
	{
		key: 'actions',
		title: t('common.columns.actions'),
		align: 'right',
		fixed: 'right',
		width: 140,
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
					...(isSes(row)
						? [{ key: 'ses', label: t('smtp.ses.title'), onClick: () => sesModalApi.open() }]
						: []),
				]}
			/>
		),
	},
]

const getRelays = async () => {
	try {
		loading.value = true
		const res = await getSmtpList()
		if (isObject<{ list: SmtpService[] }>(res)) {
			smtpServices.value = isArray<SmtpService>(res.list) ? res.list : []
		}
	} finally {
		loading.value = false
	}
}

const [FormModal, formModalApi] = useModal({
	component: SmtpForm,
	state: {
		isEdit: false,
		type: 'custom',
		refresh: getRelays,
	},
})

const handleSelectAdd = (key: string) => {
	formModalApi.setState({ isEdit: false, type: key, row: null })
	formModalApi.open()
}

const handleEdit = (row: SmtpService) => {
	formModalApi.setState({ isEdit: true, row })
	formModalApi.open()
}

const handleUpdateActive = async (row: SmtpService, val: number) => {
	await editSmtp({ id: row.id, active: val })
	getRelays()
}

const [SmtpDnsModal, smtpDnsModalApi] = useModal({
	component: SmtpDns,
})

const handleShowDns = (row: SmtpService) => {
	smtpDnsModalApi.setState({ smtp: row })
	smtpDnsModalApi.open()
}

const isSes = (row: SmtpService) => /\.amazonaws\.com(\.cn)?$/i.test(row.relay_host)

const [SesModal, sesModalApi] = useModal({
	component: SesReports,
})

const handleDelete = (row: SmtpService) => {
	confirm({
		title: t('smtp.delete.title'),
		content: t('smtp.delete.confirm', { name: row.remark || row.smtp_name }),
		confirmText: t('common.actions.delete'),
		confirmType: 'error',
		onConfirm: async () => {
			await deleteSmtp({ id: row.id })
			getRelays()
		},
	})
}

getRelays()
</script>

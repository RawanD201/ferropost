<template>
	<div class="p-24px">
		<div class="bt-title mb-4px!">{{ t('layout.menu.domain') }}</div>
		<p class="mb-20px text-default">{{ t('domain.help') }}</p>
		<bt-table-layout>
			<template #toolsLeft>
				<n-button type="primary" @click="handleAddDomain">{{ t('domain.addDomain') }}</n-button>
			</template>
			<template #table>
				<n-data-table
					:loading="loading"
					:columns="columns"
					:data="tableList"
					:row-key="(row: MailDomain) => row.domain"
					:scroll-x="985">
					<template #empty>
						<bt-table-help
							v-if="!loading"
							:title="t('domain.empty.title')"
							:text="t('domain.empty.text')">
						</bt-table-help>
						<div v-else class="h-120px"></div>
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
				<ssl-modal />
				<dns-modal />
				<domain-ip-set-modal />
				<blacklist-modal />
			</template>
		</bt-table-layout>
	</div>
</template>

<script lang="tsx" setup>
import { DataTableColumns, NButton, NTag } from 'naive-ui'
import { confirm, getByteUnit } from '@/utils'
import { useModal } from '@/hooks/modal/useModal'
import { useTableData } from '@/hooks/useTableData'
import { deleteDomain, getDomainList, setDefaultDomain } from '@/api/modules/domain'
import { certDaysLeft } from './certificate'
import { countMissingRecords } from './dns'
import type { MailDomain, MailDomainParams } from './interface'

import RowActions from '@/components/base/bt-row-actions/index.vue'
import DomainForm from './components/DomainForm.vue'
import DomainSsl from './components/DomainSsl.vue'
import DomainDns from './components/DomainDns.vue'
import DomainIpSet from './components/DomainIpSet.vue'
import IpStatus from './components/IpStatus.vue'
import BlacklistDetection from './components/BlacklistDetection.vue'

const { t } = useI18n()

const { tableParams, tableList, loading, tableTotal, getTableData } = useTableData<
	MailDomain,
	MailDomainParams
>({
	immediate: true,
	params: {
		page: 1,
		page_size: 10,
		keyword: '',
	},
	fetchFn: getDomainList,
})

const route = useRoute()
const router = useRouter()

const renderDns = (row: MailDomain) => {
	const missing = countMissingRecords(row.dns_records, row.receives_mail !== 0)
	return (
		<NButton text type={missing ? 'warning' : 'success'} onClick={() => handleDNSRecord(row)}>
			{missing ? t('domain.dns.missing', { count: missing }) : t('domain.dns.verified')}
		</NButton>
	)
}

const renderCertificate = (row: MailDomain) => {
	const endtime = row.cert_info?.endtime
	const days = endtime ? certDaysLeft(endtime) : 0
	const expired = !!endtime && days < 0
	let text = t('domain.ssl.notSet')
	if (endtime) text = expired ? t('domain.ssl.expired') : t('domain.ssl.daysLeft', { days })
	return (
		<NButton
			text
			type={expired ? 'error' : endtime ? 'default' : 'warning'}
			onClick={() => handleShowSsl(row)}>
			{text}
		</NButton>
	)
}

const renderBlocklists = (row: MailDomain) => {
	const result = row.black_check_result
	const listed = result?.blacklisted || 0
	let text = t('domain.notSpam.notChecked')
	if (result?.time) {
		text = listed ? t('domain.notSpam.listed', { count: listed }) : t('domain.notSpam.clean')
	}
	return (
		<NButton text type={listed ? 'error' : 'default'} onClick={() => handleShowBlocklists(row)}>
			{text}
		</NButton>
	)
}

const renderDedicatedIp = (row: MailDomain) => {
	const dedicated = row.multi_ip_domains
	if (!dedicated) return <span class="text-desc">–</span>
	return (
		<NButton text onClick={() => handleMultiIpDomains(row)}>
			<span class="mr-6px font-mono text-12px">{dedicated.outbound_ip}</span>
			<IpStatus status={dedicated.status}></IpStatus>
		</NButton>
	)
}

const columns: DataTableColumns<MailDomain> = [
	{
		key: 'domain',
		title: t('domain.columns.domain'),
		minWidth: 185,
		fixed: 'left',
		render: row => (
			<div class="flex items-center">
				<NButton
					text
					type="primary"
					class="min-w-0"
					title={row.domain}
					onClick={() => handleEdit(row)}>
					<span class="truncate">{row.domain}</span>
				</NButton>
				{row.default === 1 && (
					<NTag size="small" class="ml-8px shrink-0" bordered={false}>
						{t('domain.status.default')}
					</NTag>
				)}
				{row.hasbrandinfo === 1 && (
					<i
						class="i-lucide-palette ml-8px shrink-0 text-14px text-desc"
						title={t('domain.status.brand')}></i>
				)}
			</div>
		),
	},
	{
		key: 'dns',
		title: t('domain.columns.dns'),
		width: 95,
		render: renderDns,
	},
	{
		key: 'ssl',
		title: t('domain.columns.certificate'),
		width: 105,
		render: renderCertificate,
	},
	{
		key: 'not_in_spam_list',
		title: t('domain.columns.blocklists'),
		width: 105,
		render: renderBlocklists,
	},
	{
		key: 'multi_ip_domains',
		title: t('domain.columns.dedicatedIp'),
		width: 130,
		render: renderDedicatedIp,
	},
	{
		key: 'mailboxes',
		title: t('domain.columns.mailboxes'),
		width: 115,
		align: 'right',
		render: row => (
			<span
				title={t('domain.mailboxLimit', {
					count: row.mailboxes,
					size: getByteUnit(row.mailbox_quota),
				})}>
				{row.mailboxes} × {getByteUnit(row.mailbox_quota)}
			</span>
		),
	},
	{
		key: 'quota',
		title: t('domain.columns.storage'),
		width: 160,
		align: 'right',
		render: row => `${getByteUnit(row.current_usage)} / ${getByteUnit(row.quota)}`,
	},
	{
		key: 'actions',
		title: t('domain.columns.actions'),
		align: 'right',
		fixed: 'right',
		width: 90,
		render: row => (
			<RowActions
				visible={1}
				actions={[
					{ key: 'edit', label: t('common.actions.edit'), onClick: () => handleEdit(row) },
					{
						key: 'dns',
						label: t('domain.actions.dnsRecord'),
						onClick: () => handleDNSRecord(row),
					},
					{
						key: 'default',
						label: t('domain.actions.setDefault'),
						disabled: row.default === 1,
						onClick: () => handleSetDefault(row),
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
	component: DomainForm,
	state: {
		refresh: getTableData,
	},
})

const handleAddDomain = () => {
	formModalApi.open()
}

const [SslModal, sslModalApi] = useModal({
	component: DomainSsl,
	state: {
		refresh: getTableData,
	},
})

const handleShowSsl = (row: MailDomain) => {
	sslModalApi.setState({ row })
	sslModalApi.open()
}

const [DnsModal, dnsModalApi] = useModal({
	component: DomainDns,
	state: {
		refresh: getTableData,
	},
})

const handleDNSRecord = (row: MailDomain) => {
	dnsModalApi.setState({ row })
	dnsModalApi.open()
}

const handleSetDefault = (row: MailDomain) => {
	confirm({
		title: t('domain.setDefault.title', { domain: row.domain }),
		content: t('domain.setDefault.confirm'),
		onConfirm: async () => {
			await setDefaultDomain({ domain: row.domain })
			getTableData()
		},
	})
}

const handleEdit = (row: MailDomain) => {
	router.push({
		name: 'EditDomain',
		params: {
			domain: row.domain,
		},
	})
}

const [DomainIpSetModal, domainIpSetModalApi] = useModal({
	component: DomainIpSet,
})

const handleMultiIpDomains = (row: MailDomain) => {
	domainIpSetModalApi.setState({ row })
	domainIpSetModalApi.open()
}

const handleDelete = (row: MailDomain) => {
	confirm({
		title: t('domain.delete.title'),
		content: t('domain.delete.confirm', { domain: row.domain }),
		confirmText: t('common.actions.delete'),
		confirmType: 'error',
		onConfirm: async () => {
			await deleteDomain({ domain: row.domain })
			getTableData()
		},
	})
}

const [BlacklistModal, blacklistModalApi] = useModal({
	component: BlacklistDetection,
	state: {
		reload: async (domain: string) => {
			await getTableData()
			return tableList.value.find(item => item.domain === domain)
		},
	},
})

const handleShowBlocklists = (row: MailDomain) => {
	blacklistModalApi.setState({ row })
	blacklistModalApi.open()
}

// Other pages link here with ?init=init-domain to add the first domain
onMounted(() => {
	if (route.query.init === 'init-domain') {
		handleAddDomain()
	}
})
</script>

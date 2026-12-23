<template>
	<div class="provider-table">
		<n-data-table :columns="columns" :data="tableData"> </n-data-table>
	</div>
</template>

<script setup lang="ts">
import { DataTableColumns, NDataTable } from 'naive-ui'
import { providerName } from '../providers'
import { MailProvider } from '../types'

const { t } = useI18n()

const tableData = defineModel<MailProvider[]>('value')

const otherName = (group: string) => {
	if (group === 'other') return t('overview.provider.other')
	return group === 'local' ? t('overview.provider.local') : group
}

const getRate = (val: number) => {
	return val >= 0 ? `${val}%` : '--'
}

const columns = ref<DataTableColumns<MailProvider>>([
	{
		key: 'mail_provider',
		title: t('overview.provider.mailProvider'),
		className: 'provider-name',
		render: row => providerName(row.mail_provider) || otherName(row.mail_provider),
	},
	{
		key: 'delivery_rate',
		align: 'right',
		title: t('overview.provider.delivered'),
		render: row => {
			return getRate(row.delivery_rate)
		},
	},
	{
		key: 'open_rate',
		align: 'right',
		title: t('overview.provider.open'),
		render: row => {
			return getRate(row.open_rate)
		},
	},
	{
		key: 'click_rate',
		align: 'right',
		title: t('overview.provider.click'),
		render: row => {
			return getRate(row.click_rate)
		},
	},
	{
		key: 'bounce_rate',
		align: 'right',
		title: t('overview.provider.bounce'),
		render: row => {
			return getRate(row.bounce_rate)
		},
	},
])
</script>

<style lang="scss" scoped>
.provider-table {
	max-height: 360px;
	overflow: auto;
}

.provider-table :deep(.n-data-table-td),
.provider-table :deep(.n-data-table-th) {
	padding-inline: 6px;
	white-space: nowrap;
}

.provider-table :deep(.n-data-table-th) {
	position: sticky;
	top: 0;
	z-index: 1;
}

.provider-table :deep(.provider-name) {
	white-space: normal;
	word-break: normal;
	overflow-wrap: normal;
}
</style>

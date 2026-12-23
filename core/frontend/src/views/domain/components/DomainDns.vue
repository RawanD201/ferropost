<template>
	<modal :title="t('domain.dns.titleWithDomain', { domain })" :width="860" :footer="false">
		<div class="summary">
			<div>
				<div class="summary-count" :class="missing === 0 ? 'text-success' : 'text-warning'">
					<i :class="missing === 0 ? 'i-lucide-circle-check' : 'i-lucide-circle-alert'"></i>
					{{ t('domain.dns.count', { done: total - missing, total }) }}
				</div>
				<div class="mt-4px text-default">
					{{ missing === 0 ? t('domain.dns.allSet') : t('domain.dns.intro') }}
				</div>
			</div>
			<n-button type="primary" :loading="checking" @click="onVerify">
				{{ t('domain.dns.verify') }}
			</n-button>
		</div>
		<domain-cloudflare v-if="settable" :key="opened" :domain="domain"></domain-cloudflare>
		<div>
			<dns-record-item
				v-for="item in items"
				:key="item.name"
				:title="item.title"
				:help="item.help"
				:type="item.type"
				:host="item.host"
				:value="item.value"
				:valid="item.valid"
				:priority="item.priority">
				<div v-if="item.name === 'dkim'" class="mt-12px">
					<n-radio-group
						v-model:value="dkimKeySize"
						size="small"
						:aria-label="t('domain.dns.dkim.formatLabel')">
						<n-radio-button value="2048">
							{{ t('domain.dns.dkim.keySize.option2048') }}
						</n-radio-button>
						<n-radio-button value="1024">
							{{ t('domain.dns.dkim.keySize.option1024') }}
						</n-radio-button>
					</n-radio-group>
				</div>
			</dns-record-item>
		</div>
		<template v-if="appItems.length">
			<div class="apps">
				<h3 class="apps-title">{{ t('domain.dns.apps.title') }}</h3>
				<p class="apps-help">{{ t('domain.dns.apps.help') }}</p>
			</div>
			<dns-record-item v-for="item in appItems" :key="item.name" v-bind="item" optional>
			</dns-record-item>
		</template>
	</modal>
</template>

<script lang="ts" setup>
import { isObject } from '@/utils'
import { useModal } from '@/hooks/modal/useModal'
import { freshDnsRecord } from '@/api/modules/domain'
import { appRecordNames, countMissingRecords, isRecordValid, neededRecords } from '../dns'
import type { DomainDnsRecords, MailDomain } from '../interface'

import DnsRecordItem from './DnsRecordItem.vue'
import DomainCloudflare from './DomainCloudflare.vue'

const { t } = useI18n()

const domain = ref('')

const records = ref<DomainDnsRecords>({})

// Some DNS providers cannot store the longer key
const dkimKeySize = ref('2048')

const receivesMail = ref(true)

const needed = computed(() => neededRecords(records.value, receivesMail.value))

const total = computed(() => needed.value.length)

const missing = computed(() => countMissingRecords(records.value, receivesMail.value))

const appItems = computed(() =>
	appRecordNames.flatMap(name => {
		const record = records.value[name]
		if (!record) return []
		return {
			...record,
			name,
			title: t(`domain.dns.records.${name}.title`),
			help: t(`domain.dns.records.${name}.help`),
		}
	})
)

// The PTR record is not in the domain's DNS
const settable = computed(() =>
	[...needed.value, ...appItems.value.map(item => item.name)].some(
		name => name !== 'ptr' && !isRecordValid(records.value, name)
	)
)

// Starts the Cloudflare part afresh each time
const opened = ref(0)

const items = computed(() =>
	needed.value.map(name => {
		const key = name === 'dkim' && dkimKeySize.value === '1024' ? 'dkim_short' : name
		const record = records.value[key]
		return {
			name,
			title: t(`domain.dns.records.${name}.title`),
			help: t(`domain.dns.records.${name}.help`),
			type: record?.type || '',
			host: record?.host || '',
			value: record?.value || '',
			valid: isRecordValid(records.value, name),
			priority: name === 'mx' ? '10' : undefined,
		}
	})
)

const checking = ref(false)

const onVerify = async () => {
	checking.value = true
	try {
		const res = await freshDnsRecord({ domain: domain.value })
		if (isObject<DomainDnsRecords>(res)) {
			records.value = res
		}
		modalApi.getState<{ refresh: () => void }>().refresh()
	} finally {
		checking.value = false
	}
}

const [Modal, modalApi] = useModal({
	onChangeState: isOpen => {
		if (!isOpen) return
		const { row } = modalApi.getState<{ row: MailDomain }>()
		opened.value += 1
		domain.value = row.domain
		receivesMail.value = row.receives_mail !== 0
		records.value = row.dns_records || {}
		// Show the key the domain already uses
		const onlyShort = !records.value.dkim?.valid && records.value.dkim_short?.valid
		dkimKeySize.value = onlyShort ? '1024' : '2048'
	},
})
</script>

<style lang="scss" scoped>
// Stays in view while the dialog scrolls
.summary {
	position: sticky;
	top: 0;
	z-index: 1;
	display: flex;
	align-items: center;
	justify-content: space-between;
	gap: 32px;
	padding: 4px 0 16px;
	background: var(--color-bg-1);
	border-bottom: 1px solid var(--color-border-1);
}

.summary-count {
	display: flex;
	align-items: center;
	gap: 6px;
	font-size: 14px;
	font-weight: 600;
}

.apps {
	padding-top: 20px;
	border-top: 1px solid var(--color-border-1);
}

.apps-title {
	margin: 0;
	font-size: 14px;
	font-weight: 600;
	color: var(--color-text-1);
}

.apps-help {
	margin: 4px 0 0;
	color: var(--color-text-2);
}
</style>

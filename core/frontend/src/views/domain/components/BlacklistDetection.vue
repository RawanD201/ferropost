<template>
	<modal
		:title="$t('domain.blacklistDetection.titleWithDomain', { domain: row?.domain })"
		:footer="false"
		:width="760">
		<bt-tabs v-model:value="tab" @update:value="onChangeTab">
			<n-tab-pane name="result" :tab="$t('domain.blacklistDetection.result')">
				<div class="state">
					<div>
						<div class="state-title" :class="state.color">
							<i :class="state.icon"></i>
							{{ state.title }}
						</div>
						<div class="mt-4px text-default">
							<template v-if="result.time">
								{{
									$t('domain.blacklistDetection.checked', {
										host: result.results,
										ip: result.ip,
										count: result.tested,
										time: formatTime(result.time),
									})
								}}
							</template>
							<template v-else>{{ $t('domain.blacklistDetection.intro') }}</template>
						</div>
					</div>
					<n-button type="primary" :loading="checking" @click="onCheck">
						{{ $t('domain.notSpam.checkNow') }}
					</n-button>
				</div>
				<n-data-table
					v-if="result.blacklisted"
					class="mt-16px"
					:max-height="280"
					:columns="columns"
					:data="result.black_list">
				</n-data-table>
			</n-tab-pane>
			<n-tab-pane name="log" :tab="$t('domain.notSpam.logs')">
				<div class="flex items-center justify-between mb-12px">
					<span class="text-default">{{ $t('domain.blacklistDetection.logHint') }}</span>
					<n-button :loading="loadingLog" @click="refreshLog">
						{{ $t('common.actions.refresh') }}
					</n-button>
				</div>
				<div class="h-400px">
					<bt-logs :code="log" :scroll-to-bottom="true"></bt-logs>
				</div>
			</n-tab-pane>
		</bt-tabs>
	</modal>
</template>

<script lang="ts" setup>
import { DataTableColumns } from 'naive-ui'
import { formatTime, isString } from '@/utils'
import { useModal } from '@/hooks/modal/useModal'
import { checkDomainBlacklist, getCheckLogs } from '@/api/modules/domain'
import { DomainBlackCheckResult, MailDomain } from '../interface'

const { t } = useI18n()

const tab = ref('result')

const row = ref<MailDomain | null>(null)

const result = computed<Partial<DomainBlackCheckResult>>(() => row.value?.black_check_result || {})

const state = computed(() => {
	if (!result.value.time) {
		return {
			icon: 'i-lucide-circle-help',
			color: 'text-desc',
			title: t('domain.notSpam.notChecked'),
		}
	}
	if (result.value.blacklisted) {
		return {
			icon: 'i-lucide-circle-x',
			color: 'text-error',
			title: t('domain.notSpam.listed', { count: result.value.blacklisted }),
		}
	}
	return {
		icon: 'i-lucide-circle-check',
		color: 'text-success',
		title: t('domain.blacklistDetection.success'),
	}
})

const columns: DataTableColumns<{ blacklist: string; response: string; time: number }> = [
	{
		key: 'blacklist',
		title: t('domain.blacklistDetection.columns.blacklist'),
	},
	{
		key: 'response',
		title: t('domain.blacklistDetection.columns.responseIp'),
		width: 160,
	},
	{
		key: 'time',
		title: t('domain.blacklistDetection.columns.checkTime'),
		width: 170,
		render: item => formatTime(item.time),
	},
]

const checking = ref(false)

// The server answers at once and checks in the background: follow it in the log
const onCheck = async () => {
	if (!row.value) return
	checking.value = true
	try {
		await checkDomainBlacklist({ a_record: row.value.a_record })
		tab.value = 'log'
		await getLog()
	} finally {
		checking.value = false
	}
}

const log = ref('')

const loadingLog = ref(false)

const getLog = async () => {
	if (!row.value) return
	loadingLog.value = true
	try {
		const res = await getCheckLogs({ path: row.value.black_check_log })
		log.value = isString(res) ? res : ''
	} finally {
		loadingLog.value = false
	}
}

const onChangeTab = (name?: string | number) => {
	if (name === 'log') getLog()
}

// Also brings in the result once the check is done
const refreshLog = async () => {
	await getLog()
	const { reload } = modalApi.getState<{
		// eslint-disable-next-line no-unused-vars
		reload: (domain: string) => Promise<MailDomain | undefined>
	}>()
	if (row.value) row.value = (await reload(row.value.domain)) ?? row.value
}

const [Modal, modalApi] = useModal({
	onChangeState: isOpen => {
		if (!isOpen) return
		row.value = modalApi.getState<{ row: MailDomain }>().row
		tab.value = 'result'
		log.value = ''
	},
})
</script>

<style lang="scss" scoped>
.state {
	display: flex;
	align-items: center;
	justify-content: space-between;
	gap: 32px;
	padding-bottom: 4px;
}

.state-title {
	display: flex;
	align-items: center;
	gap: 6px;
	font-size: 14px;
	font-weight: 600;
}
</style>

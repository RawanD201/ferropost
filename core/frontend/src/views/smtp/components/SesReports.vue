<template>
	<modal :title="t('smtp.ses.title')" :width="640" :footer="false">
		<p class="help">{{ t('smtp.ses.help') }}</p>
		<n-spin :show="loading">
			<div class="status">
				<div class="flex items-center gap-8px">
					<i
						:class="
							reports.topic
								? 'i-lucide-circle-check text-success'
								: 'i-lucide-circle-alert text-warning'
						"></i>
					{{ reports.topic ? t('smtp.ses.connected') : t('smtp.ses.notConnected') }}
				</div>
				<n-button size="small" @click="load">{{ t('common.actions.refresh') }}</n-button>
			</div>
			<p v-if="reports.topic" class="topic">{{ reports.topic }}</p>
			<p v-if="reports.last_time" class="text-desc">
				{{ t('smtp.ses.counts', { bounces: reports.bounces, complaints: reports.complaints }) }}
				{{ t('smtp.ses.last', { time: formatTime(reports.last_time, 'yyyy-MM-dd HH:mm') }) }}
			</p>
			<ol class="steps">
				<li>{{ t('smtp.ses.stepTopic') }}</li>
				<li>
					{{ t('smtp.ses.stepSubscribe') }}
					<copy-value :value="reports.url" :label="t('smtp.ses.address')"></copy-value>
				</li>
				<li>{{ t('smtp.ses.stepIdentity') }}</li>
			</ol>
			<p class="text-desc">{{ t('smtp.ses.certificate') }}</p>
		</n-spin>
	</modal>
</template>

<script lang="ts" setup>
import { formatTime, isObject } from '@/utils'
import { useModal } from '@/hooks/modal/useModal'
import { getSesReports } from '@/api/modules/smtp'
import CopyValue from '@/views/domain/components/CopyValue.vue'
import type { SesReports } from '../types/base'

const { t } = useI18n()

const loading = ref(false)

const reports = ref<SesReports>({ url: '', topic: '', bounces: 0, complaints: 0, last_time: 0 })

const load = async () => {
	loading.value = true
	try {
		const res = await getSesReports()
		if (isObject<SesReports>(res)) reports.value = res
	} finally {
		loading.value = false
	}
}

const [Modal] = useModal({
	onChangeState: isOpen => {
		if (isOpen) load()
	},
})
</script>

<style lang="scss" scoped>
.help {
	padding: 4px 0 16px;
	line-height: 20px;
	color: var(--color-text-2);
}

.status {
	display: flex;
	align-items: center;
	justify-content: space-between;
	padding-top: 16px;
	border-top: 1px solid var(--color-border-1);
	font-weight: 500;
}

.topic {
	margin-top: 4px;
	overflow-wrap: anywhere;
	font-family: var(--font-mono);
	font-size: 12px;
	color: var(--color-text-2);
}

.steps {
	display: flex;
	flex-direction: column;
	gap: 12px;
	margin: 20px 0;
	padding-left: 20px;
	line-height: 20px;
	list-style: decimal;
}
</style>

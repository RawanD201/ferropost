<template>
	<bt-modal
		v-model:show="show"
		:width="560"
		:title="t('overview.sendQueue.paramConfig.title')"
		:confirm-text="t('common.actions.save')"
		:on-confirm="onConfirm">
		<p class="mb-16px text-desc">{{ t('overview.sendQueue.paramConfig.help') }}</p>
		<bt-form ref="formRef" :model="form" :rules="rules">
			<div class="grid grid-cols-2 gap-x-16px">
				<n-form-item v-for="field in fields" :key="field.key" :label="t(field.label)" :path="field.key">
					<n-input v-model:value="form[field.key]" class="font-mono" />
				</n-form-item>
			</div>
		</bt-form>
	</bt-modal>
</template>

<script lang="ts" setup>
import type { FormRules } from 'naive-ui'
import { isObject } from '@/utils'
import { getSendQueueConfig, setSendQueueConfig } from '@/api/modules/overview'

const { t } = useI18n()

const show = ref(false)

const formRef = useTemplateRef('formRef')

const form = reactive({
	maximal_queue_lifetime: '',
	bounce_queue_lifetime: '',
	minimal_backoff_time: '',
	maximal_backoff_time: '',
	queue_run_delay: '',
	trigger_timeout: '',
})

type Field = keyof typeof form

const fields: { key: Field; label: string }[] = [
	{ key: 'maximal_queue_lifetime', label: 'overview.sendQueue.paramConfig.fields.maximalQueueLifetime' },
	{ key: 'bounce_queue_lifetime', label: 'overview.sendQueue.paramConfig.fields.bounceQueueLifetime' },
	{ key: 'minimal_backoff_time', label: 'overview.sendQueue.paramConfig.fields.minimalBackoffTime' },
	{ key: 'maximal_backoff_time', label: 'overview.sendQueue.paramConfig.fields.maximalBackoffTime' },
	{ key: 'queue_run_delay', label: 'overview.sendQueue.paramConfig.fields.queueRunDelay' },
	{ key: 'trigger_timeout', label: 'overview.sendQueue.paramConfig.fields.triggerTimeout' },
]

// Empty fields keep their value on the server
const rules: FormRules = Object.fromEntries(
	fields.map(({ key }) => [
		key,
		{
			trigger: ['input', 'blur'],
			validator: () =>
				/^(\d{1,9}[smhdw]?)?$/.test(form[key]) || new Error(t('overview.sendQueue.paramConfig.invalid')),
		},
	])
)

const getConfig = async () => {
	const res = await getSendQueueConfig()
	if (isObject(res)) {
		Object.assign(form, res)
	}
}

const onConfirm = async () => {
	await formRef.value?.validate()
	await setSendQueueConfig(toRaw(form))
}

const open = () => {
	show.value = true
	getConfig()
}

defineExpose({
	open,
})
</script>

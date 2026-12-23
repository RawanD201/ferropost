<template>
	<modal :title="title" :width="560" :confirm-text="t('common.actions.save')">
		<bt-form ref="formRef" class="pt-8px" :model="form" :rules="rules">
			<n-form-item :label="t('settings.webhooks.name')" path="name">
				<n-input
					v-model:value="form.name"
					:maxlength="100"
					:placeholder="t('settings.webhooks.namePlaceholder')">
				</n-input>
			</n-form-item>
			<n-form-item :label="t('settings.webhooks.url')" path="url">
				<n-input v-model:value="form.url" :placeholder="t('settings.webhooks.urlPlaceholder')">
				</n-input>
			</n-form-item>
			<n-form-item :label="t('settings.webhooks.events')" path="events">
				<n-checkbox-group v-model:value="form.events">
					<div class="events">
						<n-checkbox
							v-for="event in events"
							:key="event"
							:value="event"
							:label="t(`settings.webhooks.names.${event.replace('.', '_')}`)">
						</n-checkbox>
					</div>
				</n-checkbox-group>
			</n-form-item>
			<n-form-item v-if="secret" :label="t('settings.webhooks.secret')" :show-feedback="false">
				<div class="mb-16px">
					<copy-value :value="secret" :label="t('settings.webhooks.secret')"></copy-value>
					<div class="text-desc">{{ t('settings.webhooks.secretHint') }}</div>
				</div>
			</n-form-item>
			<n-form-item :label="t('settings.webhooks.active')" :show-feedback="false">
				<n-switch v-model:value="form.active"></n-switch>
			</n-form-item>
		</bt-form>
	</modal>
</template>

<script lang="ts" setup>
import { FormRules } from 'naive-ui'
import { useModal } from '@/hooks/modal/useModal'
import { addWebhook, editWebhook } from '@/api/modules/settings/webhooks'
import CopyValue from '@/views/domain/components/CopyValue.vue'
import type { Webhook } from '../types/base'

const { t } = useI18n()

const formRef = useTemplateRef('formRef')

const id = ref(0)

const secret = ref('')

const events = ref<string[]>([])

const title = computed(() =>
	id.value ? t('settings.webhooks.edit') : t('settings.webhooks.add')
)

const form = reactive({
	name: '',
	url: '',
	events: [] as string[],
	active: true,
})

const rules: FormRules = {
	name: {
		trigger: 'blur',
		validator: () => form.name.trim() !== '' || new Error(t('settings.webhooks.validation.name')),
	},
	url: {
		trigger: 'blur',
		validator: () =>
			/^https?:\/\/[^\s/]+/i.test(form.url.trim()) ||
			new Error(t('settings.webhooks.validation.url')),
	},
	events: {
		trigger: 'change',
		validator: () =>
			form.events.length > 0 || new Error(t('settings.webhooks.validation.events')),
	},
}

const [Modal, modalApi] = useModal({
	onChangeState: isOpen => {
		if (!isOpen) return
		const { row, events: known } = modalApi.getState<{ row: Webhook | null; events: string[] }>()
		events.value = known
		id.value = row?.id ?? 0
		secret.value = row?.secret ?? ''
		form.name = row?.name ?? ''
		form.url = row?.url ?? ''
		form.events = [...(row?.events ?? [])]
		form.active = row?.active ?? true
	},
	onConfirm: async () => {
		await formRef.value?.validate()
		const params = { ...toRaw(form), name: form.name.trim(), url: form.url.trim() }
		if (id.value) {
			await editWebhook({ id: id.value, ...params })
		} else {
			await addWebhook(params)
		}
		const state = modalApi.getState<{ refresh: () => void }>()
		state.refresh()
	},
})
</script>

<style lang="scss" scoped>
.events {
	display: grid;
	grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
	gap: 8px 16px;
	width: 500px;
	max-width: 100%;

	@media (max-width: 760px) {
		width: 100%;
	}
}
</style>

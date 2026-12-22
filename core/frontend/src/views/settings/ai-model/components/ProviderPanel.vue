<template>
	<div class="panel">
		<div class="panel-head">
			<h2 class="name">{{ provider.supplierTitle }}</h2>
			<label class="flex items-center gap-10px text-default">
				<n-switch :value="provider.status" :loading="switching" @update:value="handleStatus"></n-switch>
				{{ t('settings.aiModel.use', { name: provider.supplierTitle }) }}
			</label>
			<n-button
				class="ml-auto"
				quaternary
				:aria-label="t('settings.aiModel.removeProvider')"
				:title="t('settings.aiModel.removeProvider')"
				@click="handleRemove">
				<i class="i-lucide-trash-2 text-16px"></i>
			</n-button>
		</div>

		<n-form class="block-part" @submit.prevent="handleSave">
			<n-form-item :label="t('settings.aiModel.aPIKey')">
				<div class="w-full">
					<n-input
						v-model:value="form.apiKey"
						class="font-mono"
						placeholder=""
						:input-props="{ autocomplete: 'off', spellcheck: false }">
					</n-input>
					<a v-if="provider.help" class="hint" :href="provider.help" target="_blank" rel="noopener">
						{{ t('settings.aiModel.getKey') }}
					</a>
				</div>
			</n-form-item>
			<n-form-item :label="t('settings.aiModel.apiPath')" :show-feedback="false">
				<div class="w-full">
					<n-input v-model:value="form.baseUrl" class="font-mono" placeholder="" :input-props="{ spellcheck: false }">
					</n-input>
					<div class="hint">{{ t('settings.aiModel.example', { url: example }) }}</div>
				</div>
			</n-form-item>
			<div class="flex gap-8px mt-16px">
				<n-button
					attr-type="submit"
					:type="changed ? 'primary' : 'default'"
					:disabled="!changed || !complete">
					{{ t('common.actions.save') }}
				</n-button>
				<n-button :disabled="!complete" @click="handleTest">{{ t('settings.aiModel.check') }}</n-button>
				<n-button v-if="changed" quaternary @click="handleUndo">
					{{ t('settings.aiModel.undo') }}
				</n-button>
			</div>
		</n-form>

		<div class="block-part">
			<div class="flex items-start justify-between gap-16px mb-12px">
				<div>
					<h3 class="part-title">{{ t('settings.aiModel.model') }}</h3>
					<p class="text-desc">{{ t('settings.aiModel.byDefault') }}</p>
				</div>
				<n-button @click="handleAddModel">{{ t('settings.aiModel.addModel') }}</n-button>
			</div>
			<n-spin :show="loadingModels">
				<ul v-if="models.length > 0" class="models">
					<li v-for="item in models" :key="item.modelId" class="model">
						<div class="min-w-0 flex-1">
							<div class="truncate">{{ item.title || item.modelId }}</div>
							<div v-if="item.title && item.title !== item.modelId" class="model-id truncate">
								{{ item.modelId }}
							</div>
						</div>
						<n-switch
							size="small"
							:value="item.status"
							:disabled="!provider.status"
							:aria-label="item.title || item.modelId"
							@update:value="status => handleModelStatus(item, status)">
						</n-switch>
						<n-button
							size="small"
							quaternary
							:aria-label="t('settings.aiModel.removeModel')"
							:title="t('settings.aiModel.removeModel')"
							@click="handleRemoveModel(item)">
							<i class="i-lucide-trash-2 text-15px"></i>
						</n-button>
					</li>
				</ul>
				<div v-else class="py-16px text-desc">
					{{ loadingModels ? '&nbsp;' : t('settings.aiModel.noModels') }}
				</div>
			</n-spin>
		</div>

		<model-modal />
	</div>
</template>

<script setup lang="ts">
import { confirm, isArray } from '@/utils'
import { useModal } from '@/hooks/modal/useModal'
import type { Model, Provider } from '../types'
import {
	getModelList,
	getProviderConfig,
	removeModel,
	removeProvider,
	setModelStatus,
	setProviderConfig,
	setProviderStatus,
	testProvider,
} from '../controller'
import AddModel from './AddModel.vue'

// The parent makes a new panel for each provider
const props = defineProps<{ provider: Provider }>()

const emit = defineEmits<{
	/** Something about the provider changed on the server */
	change: []
	removed: []
}>()

const { t } = useI18n()

const name = props.provider.supplierName

const form = reactive({
	apiKey: props.provider.apiKey,
	baseUrl: props.provider.baseUrl,
})

const example = computed(() => props.provider.baseUrlExample || 'https://api.example.com/v1')

const complete = computed(() => form.apiKey.trim() !== '' && form.baseUrl.trim() !== '')

const changed = computed(
	() => form.apiKey !== props.provider.apiKey || form.baseUrl !== props.provider.baseUrl
)

const params = () => ({ supplierName: name, baseUrl: form.baseUrl.trim(), apiKey: form.apiKey.trim() })

const models = ref<Model[]>([])

const loadingModels = ref(false)

const loadModels = async () => {
	loadingModels.value = true
	try {
		const res = await getModelList(name)
		models.value = isArray<Model>(res) ? res : []
	} catch {
		// The request layer has shown the message
	} finally {
		loadingModels.value = false
	}
}

loadModels()

const switching = ref(false)

const handleStatus = async (status: boolean) => {
	switching.value = true
	try {
		await setProviderStatus(name, status)
		emit('change')
		await loadModels()
	} finally {
		switching.value = false
	}
}

const reloadForm = async () => {
	const saved = await getProviderConfig(name)
	form.apiKey = saved.apiKey
	form.baseUrl = saved.baseUrl
	emit('change')
}

// A provider with a new key is meant to be used, so it is turned on as well
const handleSave = async () => {
	await setProviderConfig(params())
	await setProviderStatus(name, true)
	// The key comes back masked
	await reloadForm()
	loadModels()
}

const handleTest = () => testProvider(params())

const handleUndo = () => reloadForm()

const handleRemove = () => {
	confirm({
		title: t('settings.aiModel.removeProvider'),
		content: t('settings.aiModel.removeProviderText', { name: props.provider.supplierTitle }),
		confirmText: t('common.actions.delete'),
		confirmType: 'error',
		onConfirm: async () => {
			await removeProvider(name)
			emit('removed')
		},
	})
}

const [ModelModal, modelModalApi] = useModal({
	component: AddModel,
	state: { supplierName: name, refresh: loadModels },
})

const handleAddModel = () => {
	modelModalApi.open()
}

const handleModelStatus = async (model: Model, status: boolean) => {
	await setModelStatus(name, model.modelId, status)
	model.status = status
}

const handleRemoveModel = (model: Model) => {
	confirm({
		title: t('settings.aiModel.removeModel'),
		content: t('settings.aiModel.removeModelText', { name: model.title || model.modelId }),
		confirmText: t('common.actions.delete'),
		confirmType: 'error',
		onConfirm: async () => {
			await removeModel(name, model.modelId)
			loadModels()
		},
	})
}
</script>

<style lang="scss" scoped>
.panel-head {
	display: flex;
	align-items: center;
	gap: 24px;
	padding: 16px 24px;
}

.name {
	margin: 0;
	font-size: 16px;
	font-weight: 600;
}

.block-part {
	padding: 20px 24px 24px;
	border-top: 1px solid var(--color-border-1);
}

.hint {
	display: inline-block;
	margin-top: 6px;
	font-size: 12px;
}

div.hint {
	color: var(--color-text-3);
}

.part-title {
	margin: 0 0 2px;
	font-size: 14px;
	font-weight: 600;
}

.models {
	list-style: none;
}

.model {
	display: flex;
	align-items: center;
	gap: 12px;
	min-height: 48px;
	padding: 6px 0;

	& + & {
		border-top: 1px solid var(--color-border-1);
	}
}

.model-id {
	font-family: var(--font-mono);
	font-size: 12px;
	color: var(--color-text-3);
}
</style>

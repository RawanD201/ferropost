<template>
	<n-modal
		v-model:show="show"
		preset="card"
		draggable
		:close-on-esc="false"
		:mask-closable="false"
		class="w-480px"
		:title="$t('template.createTpl.title')">
		<div v-if="!onlyAi" class="methods" role="radiogroup" :aria-label="$t('template.createTpl.title')">
			<button
				v-for="item in methods"
				:key="item.value"
				type="button"
				role="radio"
				class="method"
				:class="{ active: method === item.value }"
				:aria-checked="method === item.value"
				@click="method = item.value">
				<i :class="[item.icon, 'method-icon']"></i>
				<span>
					<span class="method-title">{{ item.title }}</span>
					<span class="method-text">{{ item.text }}</span>
				</span>
			</button>
		</div>
		<p v-else class="only-ai">{{ $t('template.createTpl.aiText') }}</p>

		<div v-if="method === 'AI'" class="ai">
			<template v-if="notice !== 'domain-list-empty'">
				<div class="ai-label">{{ $t('template.createTpl.sourceUrl') }}</div>
				<n-select
					v-model:value="sourceDomain"
					label-field="domain"
					value-field="domain"
					:options="domains"
					:render-label="renderLabel">
				</n-select>
			</template>
			<div v-if="notice === 'domain-list-empty'" class="notice">
				{{ $t('template.createTpl.notices.domainListEmpty') }}
				<n-button text type="primary" @click="jumpToDomainCreate">
					{{ $t('template.createTpl.buttons.addDomain') }}
				</n-button>
			</div>
			<div v-else-if="notice === 'ai-configuration-invalid'" class="notice">
				{{ $t('template.createTpl.notices.aiConfigurationInvalid') }}
				<n-button text type="primary" @click="jumpToAiSettings">
					{{ $t('template.createTpl.buttons.configureNow') }}
				</n-button>
			</div>
			<div v-else-if="notice === 'invalid-brand-domain'" class="notice">
				{{ $t('template.createTpl.notices.invalidBrandDomain') }}
				<n-button text type="primary" @click="jumpToDomainEdit">
					{{ $t('template.createTpl.buttons.addBrand') }}
				</n-button>
			</div>
		</div>

		<template #footer>
			<div class="flex justify-end gap-12px">
				<n-button secondary @click="close">{{ $t('common.actions.cancel') }}</n-button>
				<n-button type="primary" :disabled="!canCreate" :loading="creating" @click="createTemplate">
					{{ $t('template.createTpl.create') }}
				</n-button>
			</div>
		</template>
	</n-modal>
</template>

<script setup lang="tsx">
import { SelectOption } from 'naive-ui'
import { instance } from '@/api'
import { checkAiConfiguration, initAiConfiguration } from '@/api/modules/domain'
import { useGlobalStore } from '@/store'
import { isObject, Message } from '@/utils'
import { MailDomain } from '@/views/domain/interface'
import { updateHasBrandInfo } from '@/views/domain/pages/editDomain/controller/domainConfiguration.controller'
import { createAiTemplate } from '../pages/AITemplate/controller'

type Method = 'Drag' | 'HTML' | 'AI'

const props = defineProps<{
	onlyAi?: boolean
}>()

const emit = defineEmits<{
	confirmType: [type: string]
}>()

const { t } = useI18n()

const globalStore = useGlobalStore()

const router = useRouter()

const show = ref(false)

const creating = ref(false)

const loaded = ref(false)

const method = ref<Method>(props.onlyAi ? 'AI' : 'Drag')

const methods: { value: Method; icon: string; title: string; text: string }[] = [
	{
		value: 'Drag',
		icon: 'i-lucide-layout-template',
		title: t('market.template.types.drag'),
		text: t('template.createTpl.dragText'),
	},
	{
		value: 'HTML',
		icon: 'i-lucide-code-xml',
		title: t('market.template.types.html'),
		text: t('template.createTpl.htmlText'),
	},
	{
		value: 'AI',
		icon: 'i-lucide-message-square-text',
		title: t('market.template.types.ai'),
		text: t('template.createTpl.aiText'),
	},
]

const sourceDomain = ref('')

const domainList = ref<MailDomain[]>([])

const aiConfigured = ref(false)

// Domains with brand information come first
const domains = computed(() => {
	return [...domainList.value].sort((a, b) => b.hasbrandinfo - a.hasbrandinfo)
})

const currentDomain = computed(() => {
	return domainList.value.find(item => item.domain === sourceDomain.value)
})

/**
 * @description What is still missing for an AI template
 */
const notice = computed(() => {
	if (!loaded.value) return ''
	if (domainList.value.length === 0) return 'domain-list-empty'
	if (!aiConfigured.value) return 'ai-configuration-invalid'
	if (currentDomain.value && currentDomain.value.hasbrandinfo !== 1) return 'invalid-brand-domain'
	return ''
})

const canCreate = computed(() => {
	if (method.value !== 'AI') return true
	return loaded.value && ['', 'invalid-brand-domain'].includes(notice.value)
})

async function open() {
	show.value = true
	try {
		await Promise.all([getAiConfiguration(), getDomainList()])
	} finally {
		loaded.value = true
	}
}

function close() {
	show.value = false
}

async function createTemplate() {
	if (method.value !== 'AI') {
		emit('confirmType', method.value)
		return
	}

	creating.value = true
	try {
		if (notice.value === 'invalid-brand-domain' && !(await collectBrandInfo())) return
		const chatId = await createAiTemplate(sourceDomain.value)
		if (chatId) {
			globalStore.domainSource = sourceDomain.value
			close()
			router.push({ name: 'ai-template', params: { chatId } })
		}
	} finally {
		creating.value = false
	}
}

/**
 * @description Read the brand information from the website of the domain
 */
async function collectBrandInfo() {
	try {
		await initAiConfiguration({
			domain: sourceDomain.value,
			urls: currentDomain.value?.urls ?? [],
		})
		await updateHasBrandInfo(sourceDomain.value, 1)
		return true
	} catch (error) {
		Message.error(t('template.createTpl.notices.initFailed'))
		console.warn(error)
		return false
	}
}

function jumpToDomainCreate() {
	router.push({ name: 'Domain', query: { init: 'init-domain' } })
}

function jumpToAiSettings() {
	router.push({ name: 'AiModel' })
}

function jumpToDomainEdit() {
	router.push({ name: 'EditDomain', params: { domain: sourceDomain.value } })
}

function renderLabel(option: SelectOption) {
	return (
		<span class="flex items-center gap-6px">
			{option.hasbrandinfo ? <i class="i-domain:brand-info w-4 h-4"></i> : null}
			{option.domain}
		</span>
	)
}

async function getAiConfiguration() {
	const res = await checkAiConfiguration()
	if (isObject<{ is_configured: boolean }>(res)) {
		aiConfigured.value = res.is_configured
	}
}

async function getDomainList() {
	const res = await instance.get('/domains/list', {
		params: {
			page: 1,
			page_size: 100,
		},
	})
	if (isObject<{ list: MailDomain[] }>(res)) {
		domainList.value = res.list || []
	}
	// Keep the domain used last, as long as it still exists
	const last = domainList.value.find(item => item.domain === globalStore.domainSource)
	sourceDomain.value = (last ?? domains.value[0])?.domain ?? ''
	globalStore.domainSource = sourceDomain.value
}

defineExpose({
	open,
	close,
})
</script>

<style scoped lang="scss">
.methods {
	display: flex;
	flex-direction: column;
	gap: 8px;
}

.method {
	display: flex;
	align-items: flex-start;
	gap: 12px;
	width: 100%;
	padding: 12px 14px;
	border: 1px solid var(--color-border-1);
	border-radius: 8px;
	background: var(--color-bg-1);
	color: var(--color-text-1);
	font: inherit;
	text-align: left;
	cursor: pointer;

	&:hover {
		border-color: var(--color-border-2);
	}

	&.active {
		border-color: var(--color-primary-1);
		background: var(--color-primary-2);

		.method-icon {
			color: var(--color-primary-1);
		}

		.method-text {
			color: var(--color-text-2);
		}
	}
}

.method-icon {
	flex: none;
	margin-top: 1px;
	font-size: 18px;
	color: var(--color-text-3);
}

.method-title,
.method-text {
	display: block;
}

.method-title {
	font-weight: 500;
}

.method-text {
	margin-top: 2px;
	color: var(--color-text-3);
}

.only-ai {
	color: var(--color-text-2);
}

.ai {
	margin-top: 16px;
}

.ai-label {
	margin-bottom: 6px;
	font-weight: 500;
}

.notice {
	margin-top: 8px;
	color: var(--color-text-2);
}
</style>

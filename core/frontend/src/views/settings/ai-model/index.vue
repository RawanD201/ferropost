<template>
	<n-spin :show="loading">
		<div v-if="current" class="sheet">
			<div class="side">
				<button
					v-for="item in providers"
					:key="item.supplierName"
					type="button"
					class="provider"
					:class="{ active: item.supplierName === current.supplierName }"
					:aria-current="item.supplierName === current.supplierName ? 'true' : undefined"
					@click="currentName = item.supplierName">
					<img v-if="item.icon" class="icon" :src="item.icon" alt="" />
					<i v-else class="icon i-lucide-sparkles"></i>
					<span class="truncate">{{ item.supplierTitle }}</span>
					<span class="state" :class="{ on: item.status }">
						{{ item.status ? t('settings.aiModel.enabled') : t('settings.aiModel.disabled') }}
					</span>
				</button>
				<n-button class="m-12px" @click="handleAdd">{{ t('settings.aiModel.addProvider') }}</n-button>
			</div>
			<provider-panel
				:key="current.supplierName"
				:provider="current"
				@change="loadProviders"
				@removed="loadProviders">
			</provider-panel>
		</div>
		<div v-else class="sheet empty">
			<bt-table-help
				v-if="!loading"
				:title="t('settings.aiModel.empty.title')"
				:text="t('settings.aiModel.empty.text')">
				<n-button class="mt-12px" type="primary" @click="handleAdd">
					{{ t('settings.aiModel.addProvider') }}
				</n-button>
			</bt-table-help>
		</div>
		<provider-modal />
	</n-spin>
</template>

<script setup lang="ts">
import { isArray } from '@/utils'
import { useModal } from '@/hooks/modal/useModal'
import type { Provider } from './types'
import { getProviderList } from './controller'
import AddProvider from './components/AddProvider.vue'
import ProviderPanel from './components/ProviderPanel.vue'

const { t } = useI18n()

const loading = ref(true)

const providers = ref<Provider[]>([])

const currentName = ref('')

const current = computed(
	() => providers.value.find(item => item.supplierName === currentName.value) || providers.value[0]
)

const loadProviders = async () => {
	try {
		const res = await getProviderList()
		providers.value = isArray<Provider>(res) ? res : []
	} catch {
		// The request layer has shown the message
	} finally {
		loading.value = false
	}
}

loadProviders()

const [ProviderModal, providerModalApi] = useModal({
	component: AddProvider,
	state: {
		refresh: (name: string) => {
			currentName.value = name
			loadProviders()
		},
	},
})

const handleAdd = () => {
	providerModalApi.open()
}
</script>

<style lang="scss" scoped>
.sheet {
	display: grid;
	grid-template-columns: 232px minmax(0, 1fr);
	max-width: 1080px;
	min-height: 360px;
	border: 1px solid var(--color-border-1);
	border-radius: 8px;
	background: var(--color-bg-1);

	@media (max-width: 760px) {
		grid-template-columns: minmax(0, 1fr);
	}

	&.empty {
		display: flex;
		align-items: center;
		justify-content: center;
	}
}

.side {
	display: flex;
	flex-direction: column;
	border-right: 1px solid var(--color-border-1);
	padding: 8px 0;

	@media (max-width: 760px) {
		border-right: none;
		border-bottom: 1px solid var(--color-border-1);
	}
}

.provider {
	display: flex;
	align-items: center;
	gap: 10px;
	margin: 0 8px 2px;
	padding: 9px 10px;
	border: none;
	border-radius: var(--radius);
	background: none;
	color: var(--color-text-1);
	font: inherit;
	text-align: left;
	cursor: pointer;

	&:hover {
		background: var(--color-bg-3);
	}

	&.active {
		background: var(--color-primary-2);
		font-weight: 500;
	}
}

.icon {
	flex-shrink: 0;
	width: 20px;
	height: 20px;
	border-radius: 4px;
}

.state {
	margin-left: auto;
	font-size: 12px;
	font-weight: 400;
	color: var(--color-text-3);

	&.on {
		color: var(--color-success-1);
	}
}
</style>

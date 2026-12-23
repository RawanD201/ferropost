<template>
	<div class="layout">
		<nav class="nav">
			<button
				v-for="item in sections"
				:key="item.key"
				type="button"
				class="nav-item"
				:class="{ active: item.key === current.key }"
				:aria-current="item.key === current.key ? 'true' : undefined"
				@click="handleSelect(item.key)">
				<i :class="item.icon"></i>
				{{ t(`settings.common.groups.${item.key}`) }}
			</button>
		</nav>

		<n-spin class="sheet" :show="loading">
			<template v-if="loaded">
				<component :is="part" v-for="(part, index) in current.parts" :key="`${current.key}-${index}`" />
			</template>
			<div v-else class="placeholder">
				<template v-if="!loading">
					<div class="mb-12px">{{ t('settings.common.loadFailed') }}</div>
					<n-button @click="loadConfig">{{ t('settings.common.tryAgain') }}</n-button>
				</template>
			</div>
		</n-spin>
	</div>
</template>

<script lang="ts" setup>
import { useSettingsConfig } from './hooks/useSettingsConfig'

import UsernameSettings from './components/UsernameSettings.vue'
import PasswordSettings from './components/PasswordSettings.vue'
import TwoStepSettings from './components/TwoStepSettings.vue'
import SecurityPathSettings from './components/SecurityPathSettings.vue'
import IpWhitelistSettings from './components/IpWhitelistSettings.vue'
import DomainSettings from './components/DomainSettings.vue'
import SSLSettings from './components/SSLSettings.vue'
import CloudflareSettings from './components/CloudflareSettings.vue'
import ProxySettings from './components/ProxySettings.vue'
import PortSettings from './components/PortSettings.vue'
import TimezoneSettings from './components/TimezoneSettings.vue'
import RetentionSettings from './components/RetentionSettings.vue'
import MailCleanupSettings from './components/MailCleanupSettings.vue'
import StatisticsSettings from './components/StatisticsSettings.vue'
import ApiSettings from './components/ApiSettings.vue'
import BlocklistScanSettings from './components/BlocklistScanSettings.vue'
import BlocklistAlertSettings from './components/BlocklistAlertSettings.vue'

const { t } = useI18n()

const route = useRoute()

const router = useRouter()

const sections = [
	{
		key: 'security',
		icon: 'i-lucide-key-round',
		parts: [
			UsernameSettings,
			PasswordSettings,
			TwoStepSettings,
			SecurityPathSettings,
			IpWhitelistSettings,
		],
	},
	{
		key: 'network',
		icon: 'i-lucide-globe-lock',
		parts: [DomainSettings, SSLSettings, CloudflareSettings, ProxySettings],
	},
	{
		key: 'system',
		icon: 'i-lucide-server-cog',
		parts: [
			PortSettings,
			TimezoneSettings,
			MailCleanupSettings,
			StatisticsSettings,
			RetentionSettings,
			ApiSettings,
		],
	},
	{
		key: 'alerts',
		icon: 'i-lucide-bell',
		parts: [BlocklistScanSettings, BlocklistAlertSettings],
	},
]

// The open section is part of the address, so it survives a reload
const current = computed(() => sections.find(item => item.key === route.query.section) || sections[0])

const handleSelect = (key: string) => {
	router.replace({ query: { section: key } })
}

const { loading, loaded, loadConfig } = useSettingsConfig()

loadConfig()
</script>

<style lang="scss" scoped>
.layout {
	display: grid;
	grid-template-columns: 184px minmax(0, 1fr);
	align-items: start;
	gap: 24px;
	max-width: 1080px;

	@media (max-width: 760px) {
		grid-template-columns: minmax(0, 1fr);
		gap: 16px;
	}
}

.nav {
	display: flex;
	flex-direction: column;
	gap: 2px;
}

.nav-item {
	display: flex;
	align-items: center;
	gap: 10px;
	padding: 9px 10px;
	border: none;
	border-radius: var(--radius);
	background: none;
	color: var(--color-text-2);
	font: inherit;
	line-height: 18px;
	text-align: left;
	cursor: pointer;

	i {
		flex-shrink: 0;
		font-size: 16px;
	}

	&:hover {
		color: var(--color-text-1);
	}

	&.active {
		background: var(--color-bg-4);
		color: var(--color-text-1);
		font-weight: 500;
	}
}

.sheet {
	border: 1px solid var(--color-border-1);
	border-radius: 8px;
	background: var(--color-bg-1);
}

.placeholder {
	display: flex;
	flex-direction: column;
	align-items: center;
	justify-content: center;
	min-height: 320px;
}
</style>

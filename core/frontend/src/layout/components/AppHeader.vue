<template>
	<header class="app-header">
		<n-button
			v-if="isPhone"
			quaternary
			class="menu-btn"
			:aria-label="t('layout.header.toggleSidebar')"
			:title="t('layout.header.toggleSidebar')"
			@click="globalStore.setCollapse()">
			<i class="i-lucide-menu"></i>
		</n-button>
		<div v-if="isPhone" class="here">{{ crumbs[crumbs.length - 1] }}</div>
		<n-breadcrumb v-else>
			<n-breadcrumb-item v-for="(item, index) in crumbs" :key="index" :clickable="false">
				{{ item }}
			</n-breadcrumb-item>
		</n-breadcrumb>

		<div class="actions">
			<n-tag v-if="userStore.account?.role === 'viewer'" size="small" :bordered="false">
				{{ t('layout.account.viewOnly') }}
			</n-tag>
			<n-button v-if="!isPhone" quaternary :title="t('layout.header.submit')" @click="handleGoIssues">
				<template #icon><i class="i-lucide-life-buoy"></i></template>
				{{ t('layout.header.submit') }}
			</n-button>
			<n-button
				quaternary
				class="icon-btn"
				:aria-label="t('layout.header.theme')"
				:title="t('layout.header.theme')"
				@click="handleSetTheme">
				<i :class="theme === 'light' ? 'i-lucide-moon' : 'i-lucide-sun'"></i>
			</n-button>
			<n-dropdown
				v-if="langOptions.length > 0"
				size="large"
				:options="langOptions"
				@select="handleLangAction">
				<n-button
					quaternary
					class="icon-btn"
					:aria-label="t('layout.header.language')"
					:title="t('layout.header.language')">
					<i class="i-lucide-languages"></i>
				</n-button>
			</n-dropdown>
			<instance-switcher />
			<account-dialog />
			<n-button
				quaternary
				class="icon-btn"
				:aria-label="t('layout.menu.logout')"
				:title="t('layout.menu.logout')"
				@click="userStore.logout()">
				<i class="i-lucide-log-out"></i>
			</n-button>
		</div>
	</header>
</template>

<script lang="ts" setup>
import { storeToRefs } from 'pinia'
import { useUserStore, useGlobalStore, useThemeStore } from '@/store'
import { useIsPhone } from '@/hooks/useIsPhone'
import { REPOSITORY_URL } from '@/config/links'
import { navGroups } from '../navigation'
import AccountDialog from './AccountDialog.vue'
import InstanceSwitcher from './InstanceSwitcher.vue'

const { t } = useI18n()

const route = useRoute()

const isPhone = useIsPhone()

const userStore = useUserStore()

const globalStore = useGlobalStore()
const { langList } = storeToRefs(globalStore)

const themeStore = useThemeStore()
const { theme } = storeToRefs(themeStore)

// Group, page and, where there is one, the tab
const crumbs = computed(() => {
	const group = navGroups.find(item => item.keys.includes(String(route.meta?.key || '')))
	const titles = route.matched
		.filter(item => item.meta.title)
		.map(item => (item.meta.titleKey ? t(String(item.meta.titleKey)) : String(item.meta.title)))
	const names = [group?.titleKey ? t(group.titleKey) : '', ...titles].filter(Boolean)
	return names.filter((name, index) => name !== names[index - 1])
})

const langOptions = computed(() =>
	langList.value.map(item => ({
		label: item.cn,
		key: item.name,
	}))
)

const handleGoIssues = () => {
	window.open(`${REPOSITORY_URL}/issues`)
}

const handleSetTheme = () => {
	themeStore.setTheme(theme.value === 'dark' ? 'light' : 'dark')
}

const handleLangAction = async (key: string) => {
	await globalStore.setLang(key)
	window.location.reload()
}
</script>

<style lang="scss" scoped>
.app-header {
	position: absolute;
	inset: 0 0 auto;
	z-index: 1000;
	display: flex;
	align-items: center;
	justify-content: space-between;
	height: var(--header-height);
	padding: 0 16px 0 24px;
	background: var(--color-bg-1);
	border-bottom: 1px solid var(--color-border-1);
}

.menu-btn {
	--n-padding: 0 9px !important;
	font-size: 19px;
}

.here {
	flex: 1;
	min-width: 0;
	margin: 0 8px 0 4px;
	overflow: hidden;
	text-overflow: ellipsis;
	white-space: nowrap;
	font-size: 15px;
	font-weight: 600;
}

@media (max-width: 760px) {
	.app-header {
		padding: 0 6px;
	}
}

.actions {
	display: flex;
	align-items: center;
	gap: 2px;

	:deep(.icon-btn) {
		--n-padding: 0 9px !important;
		font-size: 17px;
	}
}
</style>

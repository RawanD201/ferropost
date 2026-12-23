<template>
	<n-layout-sider
		collapse-mode="width"
		:class="{ phone: isPhone, open: isPhone && !isCollapse }"
		:collapsed="iconsOnly"
		:width="224"
		:collapsed-width="64"
		:content-style="{ display: 'flex', flexDirection: 'column', height: '100%' }">
		<router-link class="brand" :class="{ collapse: iconsOnly }" to="/">
			<bt-logo :size="30" />
			<span v-show="!iconsOnly" class="brand-name">Ferropost</span>
		</router-link>

		<nav class="nav" :class="{ collapse: iconsOnly }">
			<div v-for="group in groups" :key="group.titleKey" class="nav-group">
				<div v-if="group.titleKey" class="nav-label">
					<span v-show="!iconsOnly">{{ t(group.titleKey) }}</span>
				</div>
				<router-link
					v-for="item in group.items"
					:key="item.key"
					class="nav-item"
					:class="{ active: item.key === activeKey }"
					:aria-current="item.key === activeKey ? 'page' : undefined"
					:title="iconsOnly ? item.title : undefined"
					:to="{ name: item.name }">
					<i class="nav-icon" :class="navIcons[item.key] || 'i-lucide-square'"></i>
					<span v-show="!iconsOnly" class="nav-text">{{ item.title }}</span>
				</router-link>
			</div>
		</nav>

		<div class="foot" :class="{ collapse: iconsOnly }">
			<a
				v-show="!iconsOnly"
				class="version"
				:href="`${REPOSITORY_URL}/releases`"
				target="_blank"
				rel="noopener">
				{{ version }}
			</a>
			<a
				class="source"
				:href="REPOSITORY_URL"
				target="_blank"
				rel="noopener"
				:aria-label="t('layout.sourceCode')"
				:title="t('layout.sourceCode')">
				<i v-if="iconsOnly" class="i-lucide-code-xml"></i>
				<template v-else>{{ t('layout.sourceCode') }}</template>
			</a>
			<button
				type="button"
				class="collapse-btn"
				:aria-label="t('layout.header.toggleSidebar')"
				:title="t('layout.header.toggleSidebar')"
				@click="globalStore.setCollapse()">
				<i :class="isCollapse ? 'i-lucide-panel-left-open' : 'i-lucide-panel-left-close'"></i>
			</button>
		</div>
	</n-layout-sider>
</template>

<script lang="ts" setup>
import { storeToRefs } from 'pinia'
import { useMenuStore, useGlobalStore, useUserStore } from '@/store'
import { useIsPhone } from '@/hooks/useIsPhone'
import { canOpenSection } from '@/router/access'
import { menuList } from '@/router/router'
import { getVersionInfo } from '@/api/modules/settings'
import { isObject } from '@/utils'
import { REPOSITORY_URL } from '@/config/links'
import { groupMenus, navIcons } from '../navigation'

const { t } = useI18n()

const route = useRoute()

const menuStore = useMenuStore()
const globalStore = useGlobalStore()
const { isCollapse } = storeToRefs(globalStore)
const { account } = storeToRefs(useUserStore())

// A phone shows the whole menu over the page, or none
const isPhone = useIsPhone()
const iconsOnly = computed(() => isCollapse.value && !isPhone.value)

const version = ref('')

const activeKey = computed(() => String(route.meta?.key || ''))

const groups = computed(() => {
	const items = menuStore.menuList
		.filter(menu => menu.meta && !menu.meta.hidden)
		.filter(menu => canOpenSection(account.value?.pages || ['/'], menu.path))
		.map(menu => ({
			key: String(menu.meta?.key || ''),
			name: String(menu.children?.[0]?.name || ''),
			title: menu.meta?.titleKey ? t(String(menu.meta.titleKey)) : String(menu.meta?.title || ''),
		}))
	return groupMenus(items)
})

const getVersion = async () => {
	const res = await getVersionInfo()
	if (isObject<{ version: string }>(res)) {
		version.value = `v${res.version}`
	}
}

onMounted(() => {
	menuStore.setMenuList(menuList)
	getVersion()
})
</script>

<style lang="scss" scoped>
.phone {
	position: fixed;
	inset: 0 auto 0 0;
	z-index: 1002;
	visibility: hidden;
	transform: translateX(-100%);
	transition:
		transform 0.18s,
		visibility 0.18s;

	&.open {
		visibility: visible;
		transform: none;
	}
}

.brand {
	display: flex;
	align-items: center;
	gap: 10px;
	height: var(--header-height);
	padding: 0 18px;
	flex-shrink: 0;

	&.collapse {
		justify-content: center;
		padding: 0;
	}
}

.brand-name {
	font-size: 17px;
	font-weight: 600;
	letter-spacing: -0.01em;
	color: var(--color-nav-active-text);
}

.nav {
	flex: 1;
	overflow: hidden auto;
	padding: 8px 12px 16px;
	scrollbar-color: var(--color-nav-active) transparent;
}

.nav-group + .nav-group {
	margin-top: 20px;
}

.nav-label {
	padding: 0 10px 6px;
	font-size: 12px;
	color: var(--color-nav-label);
	white-space: nowrap;

	.collapse & {
		height: 1px;
		margin: 0 8px 12px;
		padding: 0;
		background: var(--color-nav-border);
	}
}

.nav-item {
	display: flex;
	align-items: center;
	gap: 11px;
	height: 36px;
	padding: 0 10px;
	border-radius: var(--radius);
	color: var(--color-nav-text);
	font-size: 14px;
	white-space: nowrap;
	transition:
		background-color 0.12s,
		color 0.12s;

	& + & {
		margin-top: 2px;
	}

	&:hover {
		background: var(--color-nav-hover);
		color: var(--color-nav-active-text);
	}

	&:focus-visible {
		outline-color: var(--color-nav-text);
		outline-offset: -2px;
	}

	&.active {
		background: var(--color-nav-active);
		color: var(--color-nav-active-text);
		font-weight: 500;

		.nav-icon {
			color: var(--color-brand-1);
		}
	}

	.collapse & {
		justify-content: center;
		padding: 0;
	}
}

.nav-icon {
	flex-shrink: 0;
	font-size: 17px;
}

.nav-text {
	overflow: hidden;
	text-overflow: ellipsis;
}

.foot {
	display: flex;
	align-items: center;
	gap: 12px;
	min-height: 48px;
	padding: 0 12px 0 22px;
	flex-shrink: 0;
	border-top: 1px solid var(--color-nav-border);

	&.collapse {
		flex-direction: column;
		gap: 0;
		padding: 7px 0;
	}
}

.version {
	font-family: var(--font-mono);
	font-size: 12px;
	color: var(--color-nav-label);

	&:hover {
		color: var(--color-nav-active-text);
	}
}

.source {
	font-size: 12px;
	color: var(--color-nav-label);
	white-space: nowrap;

	&:hover {
		color: var(--color-nav-active-text);
	}

	.collapse & {
		display: inline-flex;
		padding: 8px;
		font-size: 17px;
	}
}

.collapse-btn {
	display: inline-flex;
	margin-left: auto;
	padding: 8px;
	border: none;
	border-radius: var(--radius);
	background: none;
	color: var(--color-nav-text);
	font-size: 17px;
	cursor: pointer;

	.collapse & {
		margin-left: 0;
	}

	&:hover {
		background: var(--color-nav-hover);
		color: var(--color-nav-active-text);
	}
}
</style>

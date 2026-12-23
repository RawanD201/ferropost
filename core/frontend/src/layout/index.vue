<template>
	<n-layout class="w-full h-full" has-sider>
		<sidebar></sidebar>
		<div v-if="isPhone && !globalStore.isCollapse" class="mask" @click="globalStore.isCollapse = true"></div>
		<div class="main">
			<app-header></app-header>
			<n-layout class="page">
				<app-main></app-main>
			</n-layout>
		</div>
	</n-layout>
</template>

<script lang="ts" setup>
import { useMediaQuery } from '@vueuse/core'
import { useIsPhone } from '@/hooks/useIsPhone'
import { useGlobalStore } from '@/store'
import { Sidebar, AppHeader, AppMain } from './components'

const globalStore = useGlobalStore()

const isPhone = useIsPhone()

// Narrow windows start with the icons-only sidebar, phones with none
const isNarrow = useMediaQuery('(max-width: 1180px)')
watch(
	isNarrow,
	narrow => {
		globalStore.isCollapse = narrow
	},
	{ immediate: true }
)

// On a phone the menu lies over the page: it goes when a page is chosen
const route = useRoute()
watch(
	() => route.fullPath,
	() => {
		if (isPhone.value) globalStore.isCollapse = true
	}
)
</script>

<style lang="scss" scoped>
.main {
	position: relative;
	flex: 1;
	min-width: 0;
	height: 100%;
	padding-top: var(--header-height);
}

.page {
	height: 100%;
}

.mask {
	position: fixed;
	inset: 0;
	z-index: 1001;
	background: rgb(0 0 0 / 0.4);
}
</style>

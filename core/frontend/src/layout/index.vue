<template>
	<n-layout class="w-full h-full" has-sider>
		<sidebar></sidebar>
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
import { useGlobalStore } from '@/store'
import { Sidebar, AppHeader, AppMain } from './components'

const globalStore = useGlobalStore()

// Narrow windows start with the icons-only sidebar
const isNarrow = useMediaQuery('(max-width: 1180px)')
watch(
	isNarrow,
	narrow => {
		globalStore.isCollapse = narrow
	},
	{ immediate: true }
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
</style>

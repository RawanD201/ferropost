<template>
	<div class="bt-title mb-4px!">{{ title }}</div>
	<n-tabs ref="tabsRef" :value="activeTab" type="line" class="route-tabs" @update:value="handleUpdateTab">
		<!-- Not n-tab-pane: Naive UI drops the label of a pane without content -->
		<n-tab v-for="tab in tabs" :key="tab.name" :name="tab.name" :tab="tab.title"></n-tab>
	</n-tabs>
	<router-view />
</template>

<script lang="ts" setup>
import type { TabsInst } from 'naive-ui'
import type { ComponentPublicInstance } from 'vue'
import { useUserStore } from '@/store'
import { canOpen } from '@/router/access'

const { t } = useI18n()

const route = useRoute()

const router = useRouter()

const userStore = useUserStore()

const tabsRef = useTemplateRef<TabsInst & ComponentPublicInstance>('tabsRef')

const label = (meta?: Record<string, unknown>) => {
	return meta?.titleKey ? t(String(meta.titleKey)) : String(meta?.title || '')
}

const title = computed(() => label(route.matched[0]?.meta))

// The pages next to the open one that this account can use
const tabs = computed(() =>
	(route.matched[1]?.children || [])
		.filter(item => !item.meta?.hidden)
		.filter(item =>
			canOpen(userStore.account?.pages || ['/'], router.resolve({ name: item.name }).path)
		)
		.map(item => ({ name: String(item.name), title: label(item.meta) }))
)

const activeTab = computed(() => String(route.name))

const handleUpdateTab = (name: string) => {
	router.push({ name })
}

// The line under the active tab is measured, so measure again with the web font
onMounted(async () => {
	await document.fonts?.ready
	tabsRef.value?.syncBarPosition()
	// On a phone the open tab can be outside the row
	const row: HTMLElement | undefined = tabsRef.value?.$el
	row
		?.querySelector('.n-tabs-tab--active')
		?.scrollIntoView?.({ block: 'nearest', inline: 'center' })
})
</script>

<style lang="scss" scoped>
.route-tabs {
	margin-bottom: 20px;
	--n-tab-gap: 28px;
	--n-tab-padding: 10px 0 12px;
	--n-tab-border-color: var(--color-border-1);
}
</style>

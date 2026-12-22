<template>
	<div class="config-tabs">
		<n-tabs v-model:value="activeTab" type="line" class="h-full" pane-class="config-pane">
			<n-tab-pane name="config" :tab="$t('template.editor.tabs.block')">
				<content-panel />
			</n-tab-pane>
			<n-tab-pane name="page" :tab="$t('template.editor.tabs.page')">
				<page-panel />
			</n-tab-pane>
		</n-tabs>
	</div>
</template>

<script lang="ts" setup>
import { useConfig } from '../../hooks/useConfig'
import ContentPanel from './Content.vue'
import PagePanel from './Page.vue'

const { selectedBlockKey } = useConfig()

const activeTab = ref('config')

// A click on a block asks for its settings, whatever is open
watch(selectedBlockKey, key => {
	if (key) activeTab.value = 'config'
})
</script>

<style lang="scss" scoped>
.config-tabs {
	flex: none;
	width: 312px;
	height: 100%;
	border-left: 1px solid var(--color-border-1);
	background-color: var(--color-bg-1);
	overflow: hidden;
}

.n-tabs {
	--n-tab-gap: 24px !important;
	--n-tab-padding: 11px 0 !important;
	--n-pane-padding-top: 0 !important;

	:deep(> .n-tabs-nav) {
		padding: 0 16px;
		border-bottom: 1px solid var(--color-border-1);
	}

	:deep(.config-pane) {
		flex: 1;
		overflow: auto;
	}
}
</style>

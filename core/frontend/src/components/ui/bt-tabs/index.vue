<template>
	<n-tabs v-model:value="menu" class="bt-tabs h-full" type="line" placement="top">
		<slot></slot>
	</n-tabs>
</template>

<script lang="ts" setup>
const menu = defineModel<string | number>('value')
</script>

<style lang="scss" scoped>
.bt-tabs {
	--n-tab-gap: 28px;
	--n-tab-padding: 8px 0 10px;
	--n-tab-border-color: var(--color-border-1);
	--n-pane-padding-top: 16px;
	--n-pane-padding-left: 0;
	--n-pane-padding-right: 0;
	--n-pane-padding-bottom: 0;
	:deep(> .n-tab-pane) {
		flex: 1;
		overflow: auto;
	}
}
</style>

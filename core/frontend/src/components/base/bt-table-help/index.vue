<template>
	<div class="empty">
		<i class="i-lucide-mail-open empty-icon"></i>
		<div class="empty-title">{{ title || $t('components.tableHelp.title') }}</div>
		<div v-if="text" class="empty-text">{{ text }}</div>
		<slot></slot>
	</div>
</template>

<script lang="ts" setup>
defineProps({
	/** What is missing, for example "No domains yet" */
	title: {
		type: String,
		default: '',
	},
	/** What to do about it */
	text: {
		type: String,
		default: '',
	},
})
</script>

<style lang="scss" scoped>
.empty {
	display: flex;
	flex-direction: column;
	align-items: center;
	gap: 4px;
	padding: 32px 16px;
	text-align: center;
}

.empty-icon {
	margin-bottom: 8px;
	font-size: 28px;
	color: var(--color-text-3);
}

.empty-title {
	font-size: 14px;
	font-weight: 500;
	color: var(--color-text-1);
}

.empty-text {
	max-width: 420px;
	color: var(--color-text-3);
}
</style>

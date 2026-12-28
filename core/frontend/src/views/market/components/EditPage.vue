<template>
	<div class="edit-page">
		<div class="edit-page-body">
			<page-head :title="title" @back="emit('back')"></page-head>
			<slot></slot>
		</div>
		<div class="edit-page-actions">
			<slot name="actions"></slot>
		</div>
	</div>
</template>

<script lang="ts" setup>
import PageHead from './PageHead.vue'

defineProps<{ title: string }>()

const emit = defineEmits<{ back: [] }>()
</script>

<style lang="scss" scoped>
.edit-page {
	display: flex;
	flex-direction: column;
	height: 100%;
	overflow: hidden;
}

.edit-page-body {
	flex: 1;
	min-height: 0;
	padding: 24px;
	overflow: auto;

	@media (max-width: 760px) {
		padding: 16px;
	}
}

// Stays at the bottom, however long the form is
.edit-page-actions {
	display: flex;
	gap: 8px;
	padding: 12px 24px;
	background: var(--color-bg-1);
	border-top: 1px solid var(--color-border-1);
}
</style>

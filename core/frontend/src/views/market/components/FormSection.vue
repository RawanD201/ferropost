<template>
	<section class="form-section">
		<h2 v-if="title" class="title" :class="{ close }">{{ title }}</h2>
		<slot></slot>
	</section>
</template>

<script lang="ts" setup>
defineProps<{
	title?: string
	/** Less space below the title, for contents that bring their own */
	close?: boolean
}>()
</script>

<style lang="scss" scoped>
.form-section {
	padding: 20px;

	& + & {
		border-top: 1px solid var(--color-border-1);
	}
}

.title {
	margin: 0 0 14px;
	font-size: 14px;
	font-weight: 600;
	color: var(--color-text-1);

	&.close {
		margin-bottom: 4px;
	}
}
</style>

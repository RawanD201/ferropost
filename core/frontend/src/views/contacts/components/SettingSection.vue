<template>
	<section class="setting-section">
		<div>
			<h2 class="section-title">{{ title }}</h2>
			<p v-if="text" class="section-text">{{ text }}</p>
		</div>
		<div class="section-fields">
			<slot></slot>
		</div>
	</section>
</template>

<script lang="ts" setup>
defineProps<{
	title: string
	text?: string
}>()
</script>

<style lang="scss" scoped>
.setting-section {
	display: grid;
	grid-template-columns: minmax(200px, 280px) minmax(0, 720px);
	gap: 48px;
	padding: 28px 0;

	@media (max-width: 760px) {
		grid-template-columns: minmax(0, 1fr);
		gap: 12px;
	}

	& + & {
		border-top: 1px solid var(--color-border-1);
	}

	&:first-child {
		padding-top: 12px;
	}
}

.section-title {
	margin: 0 0 6px;
	font-size: 14px;
	font-weight: 600;
	color: var(--color-text-1);
}

.section-text {
	margin: 0;
	line-height: 20px;
	color: var(--color-text-3);
}

.section-fields {
	min-width: 0;
}
</style>

<template>
	<section class="edit-section">
		<div>
			<h2 class="section-title">{{ title }}</h2>
			<p v-if="text" class="section-text">{{ text }}</p>
			<slot name="side"></slot>
		</div>
		<div class="min-w-0">
			<slot></slot>
		</div>
	</section>
</template>

<script lang="ts" setup>
defineProps({
	title: {
		type: String,
		required: true,
	},
	/** What the fields are for */
	text: {
		type: String,
		default: '',
	},
})
</script>

<style lang="scss" scoped>
.edit-section {
	display: grid;
	grid-template-columns: 260px minmax(0, 560px);
	gap: 56px;
	padding: 28px 0;

	@media (max-width: 760px) {
		grid-template-columns: minmax(0, 1fr);
		gap: 12px;
	}

	& + & {
		border-top: 1px solid var(--color-border-1);
	}
}

.section-title {
	margin: 0;
	font-size: 14px;
	line-height: 20px;
	font-weight: 600;
	color: var(--color-text-1);
}

.section-text {
	margin: 4px 0 0;
	line-height: 20px;
	color: var(--color-text-3);
}
</style>

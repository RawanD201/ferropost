<template>
	<section class="setting-row">
		<div>
			<h2 class="title">{{ title }}</h2>
			<p class="help">
				<slot name="help">{{ help }}</slot>
			</p>
		</div>
		<div class="fields">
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
	/** What the setting does; the `help` slot replaces it */
	help: {
		type: String,
		default: '',
	},
})
</script>

<style lang="scss" scoped>
.setting-row {
	display: grid;
	grid-template-columns: minmax(180px, 2fr) minmax(0, 3fr);
	gap: 40px;
	padding: 24px;

	@media (max-width: 760px) {
		grid-template-columns: minmax(0, 1fr);
		gap: 12px;
		padding: 16px;
	}

	& + & {
		border-top: 1px solid var(--color-border-1);
	}
}

.title {
	margin: 0 0 4px;
	font-size: 14px;
	font-weight: 600;
	line-height: 20px;
}

.help {
	line-height: 19px;
	color: var(--color-text-3);
}

.fields {
	min-width: 0;

	:deep(.hint) {
		margin-top: 6px;
		font-size: 12px;
		color: var(--color-text-3);
	}
}
</style>

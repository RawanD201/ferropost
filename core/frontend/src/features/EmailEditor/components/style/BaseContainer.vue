<template>
	<div class="style-field">
		<div class="style-row">
			<div class="style-label">{{ label }}</div>
			<div class="style-value">
				<slot name="value"></slot>
			</div>
		</div>
		<slot name="options"></slot>
	</div>
</template>

<script lang="ts" setup>
defineProps({
	label: {
		type: String,
		default: '',
	},
})
</script>

<style lang="scss" scoped>
.style-field + .style-field {
	margin-top: 10px;
}

.style-row {
	display: flex;
	align-items: center;
	justify-content: space-between;
	gap: 12px;
	min-height: 32px;
}

.style-label {
	flex: none;
	color: var(--color-text-2);
}

.style-value {
	display: flex;
	align-items: center;
	justify-content: flex-end;
	gap: 8px;
	flex: 1;
	min-width: 0;
}
</style>

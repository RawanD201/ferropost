<template>
	<div class="option">
		<div class="option-body">
			<div class="option-label">{{ label }}</div>
			<div v-if="text" class="option-text">{{ text }}</div>
		</div>
		<n-switch
			v-model:value="value"
			:checked-value="1"
			:unchecked-value="0"
			:aria-label="label">
		</n-switch>
	</div>
</template>

<script lang="ts" setup>
defineProps<{
	label: string
	/** What switching it on does */
	text?: string
}>()

const value = defineModel<number>('value', { default: 0 })
</script>

<style lang="scss" scoped>
.option {
	display: flex;
	align-items: center;
	justify-content: space-between;
	gap: 24px;
	padding: 10px 0;
}

.option-label {
	font-weight: 500;
	color: var(--color-text-1);
}

.option-text {
	margin-top: 2px;
	color: var(--color-text-3);
}
</style>

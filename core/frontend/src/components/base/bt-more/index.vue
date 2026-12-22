<template>
	<button type="button" class="toggle" :aria-expanded="show" @click="show = !show">
		<i class="i-lucide-chevron-right arrow" :class="{ open: show }"></i>
		<slot name="title">{{ title }}</slot>
	</button>
	<n-collapse-transition :show="show">
		<slot></slot>
	</n-collapse-transition>
</template>

<script lang="ts" setup>
defineProps({
	title: {
		type: String,
		default: '',
	},
})

const show = defineModel<boolean>('show', {
	default: false,
})
</script>

<style lang="scss" scoped>
.toggle {
	display: flex;
	align-items: center;
	gap: 6px;
	margin-bottom: 20px;
	padding: 0;
	border: none;
	background: none;
	color: var(--color-primary-1);
	font: inherit;
	font-weight: 500;
	cursor: pointer;

	&:hover {
		color: var(--color-primary-hover-1);
	}
}

.arrow {
	font-size: 16px;
	transition: transform 0.2s;

	&.open {
		transform: rotate(90deg);
	}
}
</style>

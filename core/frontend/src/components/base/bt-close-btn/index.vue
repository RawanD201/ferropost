<template>
	<button
		type="button"
		class="bt-close-btn"
		:aria-label="i18n.global.t('common.actions.close')"
		@click="emit('click', $event)">
		<i class="close-icon i-lucide-x"></i>
	</button>
</template>

<script lang="ts" setup>
// Messages are rendered outside the app, where useI18n and $t do not work
import i18n from '@/i18n'

const emit = defineEmits<{
	click: [value: Event]
}>()
</script>

<style lang="scss" scoped>
.bt-close-btn {
	display: inline-flex;
	flex-shrink: 0;
	padding: 4px;
	border: none;
	border-radius: 4px;
	background: none;
	color: var(--color-text-3);
	font-size: 15px;
	cursor: pointer;

	&:hover {
		background: var(--color-bg-4);
		color: var(--color-text-1);
	}
}
</style>

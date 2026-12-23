<template>
	<div class="page-head">
		<n-button
			quaternary
			class="back"
			:aria-label="$t('common.actions.back')"
			:title="$t('common.actions.back')"
			@click="emit('back')">
			<i class="i-lucide-arrow-left"></i>
		</n-button>
		<h1 class="bt-title title" :title="title">{{ title }}</h1>
		<slot></slot>
	</div>
</template>

<script lang="ts" setup>
defineProps<{ title: string }>()

const emit = defineEmits<{ back: [] }>()
</script>

<style lang="scss" scoped>
.page-head {
	display: flex;
	align-items: center;
	gap: 8px;
	margin-bottom: 20px;

	@media (max-width: 760px) {
		flex-wrap: wrap;
	}
}

.back {
	--n-padding: 0 8px !important;
	margin-left: -8px;
	font-size: 18px;
}

.title {
	flex: 1;
	min-width: 0;
	margin: 0;
	overflow: hidden;
	text-overflow: ellipsis;
	white-space: nowrap;

	@media (max-width: 760px) {
		flex-basis: calc(100% - 60px);
	}
}
</style>

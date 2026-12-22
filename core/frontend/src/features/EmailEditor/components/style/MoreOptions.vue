<template>
	<div v-if="!show" class="flex justify-end">
		<slot name="all"></slot>
	</div>
	<div v-else class="sides">
		<div v-for="side in sides" :key="side.name">
			<base-label>{{ side.label }}</base-label>
			<slot :name="side.name"></slot>
		</div>
	</div>
</template>

<script lang="ts" setup>
import BaseLabel from './BaseLabel.vue'

interface Props {
	show: boolean
	topLabel?: string
	rightLabel?: string
	leftLabel?: string
	bottomLabel?: string
}

const props = withDefaults(defineProps<Props>(), {
	show: false,
	topLabel: '',
	rightLabel: '',
	leftLabel: '',
	bottomLabel: '',
})

const { t } = useI18n()

const sides = computed(() => [
	{ name: 'top', label: props.topLabel || t('template.editor.fields.top') },
	{ name: 'right', label: props.rightLabel || t('template.editor.fields.right') },
	{ name: 'left', label: props.leftLabel || t('template.editor.fields.left') },
	{ name: 'bottom', label: props.bottomLabel || t('template.editor.fields.bottom') },
])
</script>

<style lang="scss" scoped>
.sides {
	display: grid;
	grid-template-columns: repeat(2, 1fr);
	gap: 10px 12px;
	padding-top: 4px;
}
</style>

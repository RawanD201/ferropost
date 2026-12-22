<!-- One border line: width, style and colour. The colour picker is small on purpose. -->
<template>
	<div class="border-line">
		<number-base v-model:value="config.width" />
		<div class="flex gap-6px">
			<n-select v-model:value="config.style" class="w-74px" :options="options" placeholder="">
			</n-select>
			<n-color-picker v-model:value="config.color" class="w-32px" :modes="['hex']">
				<template #label><span></span></template>
			</n-color-picker>
		</div>
	</div>
</template>

<script lang="ts" setup>
import { BorderStyle } from '../../types/base'
import NumberBase from './BaseNumber.vue'

const { t } = useI18n()

const config = defineModel<BorderStyle>('value', {
	default: () => ({
		width: '0',
		style: 'solid',
		color: '',
	}),
})

const options = [
	{ label: t('template.editor.fields.solid'), value: 'solid' },
	{ label: t('template.editor.fields.dotted'), value: 'dotted' },
	{ label: t('template.editor.fields.dashed'), value: 'dashed' },
]
</script>

<style lang="scss" scoped>
.border-line {
	display: flex;
	flex-wrap: wrap;
	gap: 6px;
}
</style>

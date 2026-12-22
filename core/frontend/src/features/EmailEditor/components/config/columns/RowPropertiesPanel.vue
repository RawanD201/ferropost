<template>
	<style-form v-model:value="columnsStyle" />
</template>

<script lang="tsx" setup>
import { useConfig } from '../../../hooks/useConfig'
import { useSetData } from '../../../hooks/useSetData'
import { useNormalForm } from '../../style/useNormalForm'

import Color from '../../style/Color.vue'

const { t } = useI18n()

const { selectedBlockKey, columnsConfigMap } = useConfig()
const { autoSaveFn } = useSetData()

const columnsStyle = computed({
	get() {
		return columnsConfigMap.value[selectedBlockKey.value].style
	},
	set(newVal) {
		columnsConfigMap.value[selectedBlockKey.value].style = newVal
	},
})

const containerStyle = computed({
	get() {
		return columnsConfigMap.value[selectedBlockKey.value].containerStyle
	},
	set(newVal) {
		columnsConfigMap.value[selectedBlockKey.value].containerStyle = newVal
	},
})

watch(
	() => [columnsStyle.value, containerStyle.value],
	() => {
		autoSaveFn()
	},
	{
		deep: true,
	}
)

const [StyleForm] = useNormalForm([
	{
		attrKey: 'backgroundColor',
		label: t('template.editor.fields.contentBackground'),
	},
	{
		attrKey: 'custom',
		render: () => {
			return (
				<Color
					label={t('template.editor.fields.rowBackground')}
					value={containerStyle.value.backgroundColor}
					onUpdate:value={val => {
						containerStyle.value.backgroundColor = val
					}}
				/>
			)
		},
	},
	{
		attrKey: 'padding',
	},
])
</script>

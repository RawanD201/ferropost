<template>
	<Collapse :default-expanded-names="['1', '2', '3']">
		<n-collapse-item :title="$t('template.editor.fields.link')" name="1">
			<ActionForm v-model:value="attr"></ActionForm>
		</n-collapse-item>
		<n-collapse-item :title="$t('template.editor.blocks.button')" name="2">
			<ButtonOptionsForm v-model:value="blockStyle" />
		</n-collapse-item>
		<n-collapse-item :title="$t('template.editor.sections.spacing')" name="3">
			<ContainerForm v-model:value="containerStyle" />
		</n-collapse-item>
	</Collapse>
</template>

<script lang="tsx" setup>
import { useConfig } from '../../hooks/useConfig'
import { useSetData } from '../../hooks/useSetData'
import { useNormalForm } from '../style/useNormalForm'

import Collapse from '../shared/Collapse.vue'
import BtnLink from '../style/Link.vue'

const { t } = useI18n()

const { selectedBlockKey, blockConfigMap } = useConfig()
const { autoSaveFn } = useSetData()

const attr = computed({
	get() {
		return blockConfigMap.value[selectedBlockKey.value].attr
	},
	set(newVal) {
		blockConfigMap.value[selectedBlockKey.value].attr = newVal
	},
})

const blockStyle = computed({
	get() {
		return blockConfigMap.value[selectedBlockKey.value].style
	},
	set(newVal) {
		blockConfigMap.value[selectedBlockKey.value].style = newVal
	},
})

const containerStyle = computed({
	get() {
		return blockConfigMap.value[selectedBlockKey.value].containerStyle
	},
	set(newVal) {
		blockConfigMap.value[selectedBlockKey.value].containerStyle = newVal
	},
})

watch(
	() => [attr.value, blockStyle.value, containerStyle.value],
	() => {
		autoSaveFn()
	},
	{
		deep: true,
	}
)

const [ActionForm] = useNormalForm([
	{
		attrKey: 'custom',
		render: () => <BtnLink v-model:value={attr.value!.href} v-model:target={attr.value!.target} />,
	},
])

const [ButtonOptionsForm] = useNormalForm([
	{
		attrKey: 'backgroundColor',
		label: t('template.editor.fields.background'),
	},
	{
		attrKey: 'color',
		label: t('template.editor.fields.textColor'),
	},
	{
		attrKey: 'widthAuto',
		key: 'width',
	},
	{
		attrKey: 'fontWeight',
	},
	{
		attrKey: 'fontSize',
	},
	{
		attrKey: 'lineHeight',
	},
	{
		attrKey: 'letterSpacing',
	},
	{
		attrKey: 'padding',
	},
	{
		attrKey: 'border',
	},
	{
		attrKey: 'borderRadius',
	},
])

const [ContainerForm] = useNormalForm([
	{
		attrKey: 'textAlign',
	},
	{
		attrKey: 'padding',
	},
])
</script>

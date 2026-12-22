<template>
	<Collapse :default-expanded-names="['1', '2', '3']">
		<n-collapse-item :title="$t('template.editor.sections.menuItems')" name="1">
			<MenuList></MenuList>
		</n-collapse-item>
		<n-collapse-item :title="$t('template.editor.sections.style')" name="2">
			<StyleForm v-model:value="blockStyle" />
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
import MenuList from './menu/List.vue'

const { t } = useI18n()

const { selectedBlockKey, blockConfigMap } = useConfig()
const { autoSaveFn } = useSetData()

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
	() => [blockStyle.value, containerStyle.value],
	() => {
		autoSaveFn()
	},
	{
		deep: true,
	}
)

const [StyleForm] = useNormalForm([
	{
		attrKey: 'fontWeight',
	},
	{
		attrKey: 'fontSize',
	},
	{
		attrKey: 'letterSpacing',
	},
	{
		attrKey: 'color',
		label: t('template.editor.fields.textColor'),
	},
	{
		attrKey: 'layout',
		key: 'display',
	},
	{
		attrKey: 'padding',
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

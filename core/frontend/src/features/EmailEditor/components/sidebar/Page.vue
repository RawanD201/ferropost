<template>
	<div class="p-16px">
		<StyleForm v-model:value="pageStyle" />
	</div>
</template>

<script setup lang="ts">
import { useConfig } from '../../hooks/useConfig'
import { useSetData } from '../../hooks/useSetData'
import { useNormalForm } from '../style/useNormalForm'

const { t } = useI18n()

const { pageConfig } = useConfig()
const { autoSaveFn } = useSetData()

const pageStyle = computed({
	get() {
		return pageConfig.value.style
	},
	set(newVal) {
		pageConfig.value.style = newVal
	},
})

watch(
	() => [pageStyle.value],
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
		label: t('template.editor.fields.background'),
	},
	{
		attrKey: 'widthNumber',
		key: 'width',
	},
])
</script>

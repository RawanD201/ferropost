<template>
	<EditorProvider>
		<div class="email-editor">
			<editor-menu></editor-menu>
			<editor-canvas></editor-canvas>
			<config-tabs></config-tabs>
		</div>
	</EditorProvider>
</template>

<script lang="ts" setup>
import { useHtml } from './hooks/useHtml'
import { useSetData } from './hooks/useSetData'
import { dragData, dragHtml } from './config/addData'

import EditorProvider from './containers/EditorProvider.vue'
import EditorCanvas from './components/layout/Canvas.vue'
import EditorMenu from './components/menu/index.vue'
import ConfigTabs from './components/sidebar/ConfigTabs.vue'

const { t } = useI18n()

const configRef = defineModel<string>('config')

const htmlRef = defineModel<string>('html')

const { setData, getData, resetData, setSaveFn, flush } = useSetData()

const { html, generateHtml } = useHtml()

const save = () => {
	generateHtml()
	htmlRef.value = html.value
	configRef.value = getData()
}

setSaveFn(save)

onMounted(() => {
	if (!configRef.value) {
		// The start of a new mail holds one text: the unsubscribe link
		const link = t('template.editor.fields.unsubscribeText')
		const data = dragData.replace('>Unsubscribe<', `>${link}<`)
		configRef.value = data
		htmlRef.value = dragHtml.replace('>Unsubscribe<', `>${link}<`)
		setData(data)
	} else {
		setData(configRef.value)
	}
})

onBeforeUnmount(() => {
	resetData()
})

defineExpose({
	flush,
	setEmailData: (data: string) => {
		setData(data)
	},
	getEmailData: () => {
		return getData()
	},
	getEmailHTML: () => {
		generateHtml()
		return html.value
	},
})
</script>

<style lang="scss" scoped>
.email-editor {
	display: flex;
	height: 100%;
	border: 1px solid var(--color-border-1);
	border-radius: 8px;
	overflow: hidden;

	@media (max-width: 760px) {
		min-width: 960px;
	}
}
</style>

<template>
	<container :label="$t('template.editor.fields.fontWeight')">
		<template #value>
			<div class="w-112px">
				<n-select v-model:value="value" :options="options"></n-select>
			</div>
		</template>
	</container>
</template>

<script lang="ts" setup>
import Container from './BaseContainer.vue'

const { t } = useI18n()

const value = defineModel<string>('value', {
	default: '',
})

const options = [
	{ label: t('template.editor.fields.normal'), value: 'normal' },
	{ label: t('template.editor.fields.bold'), value: 'bold' },
]

if (!value.value) {
	value.value = options[0].value
}
</script>

<template>
	<container :label="$t('template.editor.fields.direction')">
		<template #value>
			<div class="w-140px">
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
	{ label: t('template.editor.fields.horizontal'), value: 'inline-block' },
	{ label: t('template.editor.fields.vertical'), value: 'block' },
]

if (!value.value) {
	value.value = options[0].value
}
</script>

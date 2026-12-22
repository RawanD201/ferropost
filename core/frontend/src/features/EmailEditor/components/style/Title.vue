<template>
	<container :label="$t('template.editor.fields.altText')">
		<template #options>
			<n-input v-model:value="value" :placeholder="$t('template.editor.fields.altHint')"></n-input>
		</template>
	</container>
</template>

<script lang="ts" setup>
import Container from './BaseContainer.vue'

const value = defineModel<string>('value')
</script>

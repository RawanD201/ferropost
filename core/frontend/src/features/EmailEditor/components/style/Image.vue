<template>
	<container :label="$t('template.editor.fields.imageUrl')">
		<template #options>
			<n-input v-model:value="value" placeholder="https://"></n-input>
		</template>
	</container>
</template>

<script lang="ts" setup>
import Container from './BaseContainer.vue'

const value = defineModel<string>('value')
</script>

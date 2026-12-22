<template>
	<container :label="$t('template.editor.fields.align')">
		<template #value>
			<n-radio-group v-model:value="value">
				<n-radio-button value="left">{{ $t('template.editor.fields.alignLeft') }}</n-radio-button>
				<n-radio-button value="center">{{ $t('template.editor.fields.alignCenter') }}</n-radio-button>
				<n-radio-button value="right">{{ $t('template.editor.fields.alignRight') }}</n-radio-button>
			</n-radio-group>
		</template>
	</container>
</template>

<script lang="ts" setup>
import Container from './BaseContainer.vue'

const value = defineModel<string>('value')
</script>

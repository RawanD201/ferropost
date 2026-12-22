<template>
	<container :label="$t('template.editor.fields.width')">
		<template #value>
			<n-slider v-model:value="width" class="flex-1" :step="1" @update:value="onUpdateWidth" />
			<span class="w-40px text-right whitespace-nowrap tabular-nums">{{ width }}%</span>
		</template>
	</container>
</template>

<script lang="ts" setup>
import Container from './BaseContainer.vue'

const value = defineModel<string>('value', {
	default: '',
})

const width = ref(100)

watch(
	() => value.value,
	val => {
		width.value = Number.parseFloat(val)
	},
	{
		immediate: true,
	}
)

const onUpdateWidth = (val: number) => {
	value.value = `${val}%`
}
</script>

<template>
	<container :label="$t('template.editor.fields.width')">
		<template #value>
			<span class="text-12px text-desc">{{ $t('template.editor.fields.auto') }}</span>
			<n-switch v-model:value="auto" size="small" @update:value="onUpdateAuto"></n-switch>
		</template>
		<template #options>
			<div v-if="!auto" class="flex items-center gap-12px h-32px">
				<n-slider v-model:value="width" :step="1" @update:value="onUpdateWidth" />
				<span class="w-40px text-right whitespace-nowrap tabular-nums">{{ width }}%</span>
			</div>
		</template>
	</container>
</template>

<script lang="ts" setup>
import Container from './BaseContainer.vue'

const value = defineModel<string>('value', {
	default: '',
})

const auto = ref(true)

const width = ref(100)

watch(
	() => value.value,
	val => {
		auto.value = val === 'auto'
		if (!auto.value) width.value = Number.parseFloat(val)
	},
	{
		immediate: true,
	}
)

const onUpdateAuto = (val: boolean) => {
	width.value = 100
	value.value = val ? 'auto' : '100%'
}

const onUpdateWidth = (val: number) => {
	value.value = `${val}%`
}
</script>

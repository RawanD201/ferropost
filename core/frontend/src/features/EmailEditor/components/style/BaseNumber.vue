<template>
	<n-input-number
		v-model:value="number"
		class="w-112px"
		:min="0"
		:step="step"
		placeholder=""
		@update:value="onUpdateNumber">
		<template #suffix>
			<span class="text-desc">{{ unit }}</span>
		</template>
	</n-input-number>
</template>


<script lang="ts" setup>
const { unit } = defineProps({
	unit: {
		type: String,
		default: 'px',
	},
	step: {
		type: Number,
		default: 1,
	},
})

const value = defineModel<string>('value', {
	default: '',
})

const number = ref(0)

watch(
	() => value.value,
	val => {
		number.value = val ? Number.parseFloat(val) : 0
	},
	{
		immediate: true,
	}
)

const onUpdateNumber = (val: number | null) => {
	value.value = `${val || 0}${unit}`
}
</script>

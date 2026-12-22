<template>
	<n-input-group>
		<n-input-number
			v-model:value="amount"
			class="flex-1"
			:min="0"
			:show-button="false"
			@update:value="update">
		</n-input-number>
		<n-select v-model:value="unit" class="w-88px!" :options="unitOptions" @update:value="update">
		</n-select>
	</n-input-group>
</template>

<script lang="ts" setup>
import { fromBytes, quotaUnits, toBytes, type QuotaUnit } from '../quota'

/** The limit in bytes. It only changes when the user edits it, never by rounding. */
const bytes = defineModel<number>('value', { required: true })

const unitOptions = quotaUnits.map(item => ({ label: item, value: item }))

const amount = ref<number | null>(0)

const unit = ref<QuotaUnit>('GB')

const update = () => {
	bytes.value = toBytes(amount.value ?? 0, unit.value)
}

watch(
	bytes,
	val => {
		if (val === toBytes(amount.value ?? 0, unit.value)) return
		const shown = fromBytes(val)
		amount.value = shown.amount
		unit.value = shown.unit
	},
	{ immediate: true }
)
</script>

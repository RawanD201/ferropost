<template>
	<n-select
		v-model:value="value"
		class="w-160px!"
		:options="activeOptions"
		@update:value="handleUpdateValue">
	</n-select>
	<n-select
		v-if="value !== -1"
		v-model:value="time"
		class="w-150px!"
		:options="timeOptions"
		@update:value="emitChange">
	</n-select>
</template>

<script lang="ts" setup>
import { SelectOption } from 'naive-ui'

const emit = defineEmits<{
	change: []
}>()

const { t } = useI18n()

const value = defineModel<number>('value', {
	default: -1,
})

const activeOptions = computed<SelectOption[]>(() => [
	{
		label: t('contacts.subscribers.activeSelect.options.all'),
		value: -1,
	},
	{
		label: t('contacts.subscribers.activeSelect.options.yes'),
		value: 1,
	},
	{
		label: t('contacts.subscribers.activeSelect.options.no'),
		value: 0,
	},
])

const time = defineModel<number>('time')

const timeOptions = computed<SelectOption[]>(() => [
	{
		label: t('contacts.subscribers.activeSelect.timeOptions.past7Days'),
		value: 7,
	},
	{
		label: t('contacts.subscribers.activeSelect.timeOptions.pastMonth'),
		value: 30,
	},
	{
		label: t('contacts.subscribers.activeSelect.timeOptions.past90Days'),
		value: 90,
	},
	{
		label: t('contacts.subscribers.activeSelect.timeOptions.pastHalfYear'),
		value: 180,
	},
	{
		label: t('contacts.subscribers.activeSelect.timeOptions.pastYear'),
		value: 365,
	},
])

// Once both values have reached the parent
const emitChange = async () => {
	await nextTick()
	emit('change')
}

const handleUpdateValue = (val: number) => {
	time.value = val === -1 ? 0 : 365
	emitChange()
}
</script>

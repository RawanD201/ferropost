<template>
	<div v-if="data.length > 0" class="flex items-center gap-8px">
		<div class="flex-center w-40px">
			<n-checkbox v-model:checked="checked" :indeterminate="indeterminate"></n-checkbox>
		</div>
		<n-button
			v-for="item in options"
			:key="item.value"
			:disabled="btnDisabled || item.disabled"
			@click="onClick(item.value as string)">
			{{ item.label }}
		</n-button>
		<span v-if="!btnDisabled" class="ml-4px text-desc">
			{{ $t('common.table.selected', { count: checkedRowKeys.length }) }}
		</span>
	</div>
</template>

<script lang="ts" setup>
import { DataTableCreateRowKey, DataTableRowData, DataTableRowKey, SelectOption } from 'naive-ui'

const { data, checkedRowKeys, rowKey } = defineProps({
	data: {
		type: Array as PropType<DataTableRowData[]>,
		default: () => [],
	},
	rowKey: {
		type: Function as PropType<DataTableCreateRowKey<any>>,
		required: true,
	},
	options: {
		type: Array as PropType<SelectOption[]>,
		default: () => [],
	},
	checkedRowKeys: {
		type: Array as PropType<DataTableRowKey[]>,
		default: () => [],
	},
})

const emit = defineEmits(['updateCheckedRowKeys', 'select'])

const checked = computed({
	get() {
		return checkedRowKeys.length > 0 && checkedRowKeys.length === data.length
	},
	set(val) {
		emit('updateCheckedRowKeys', val ? data.map(item => rowKey(item)) : [])
	},
})

const indeterminate = computed(() => {
	return checkedRowKeys.length > 0 && checkedRowKeys.length < data.length
})

const btnDisabled = computed(() => {
	return checkedRowKeys.length === 0
})

const onClick = (val: string) => {
	emit('select', val, checkedRowKeys)
}
</script>

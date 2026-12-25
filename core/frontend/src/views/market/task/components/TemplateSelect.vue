<template>
	<n-select
		v-model:value="templateId"
		:loading="loading"
		:filterable="true"
		:options="options">
	</n-select>
</template>

<script lang="ts" setup>
import { SelectOption } from 'naive-ui'
import { isArray } from '@/utils'
import { getTemplateAll } from '@/api/modules/market/template'
import { Template } from '@/views/market/template/interface'

const templateId = defineModel<number | null>('value')

const content = defineModel<string>('content')

const loading = ref(false)

const templates = ref<Template[]>([])

const options = computed<SelectOption[]>(() =>
	templates.value.map(item => ({
		label: item.temp_name,
		value: item.id,
	}))
)

// The template can also be set from outside, before or after the list has arrived
watch([templateId, templates], () => {
	const template = templates.value.find(item => item.id === templateId.value)
	if (template) {
		content.value = template.html_content
	}
})

const emits = defineEmits(['listReady'])

const getList = async () => {
	try {
		loading.value = true
		const res = await getTemplateAll()
		// A campaign that arrived just now has its template already
		await nextTick()
		if (isArray<Template>(res)) {
			templates.value = res
			if (!templateId.value && res.length > 0) {
				templateId.value = res[0].id
			}
			emits('listReady', res)
		}
	} finally {
		loading.value = false
	}
}

getList()
</script>

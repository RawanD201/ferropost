<template>
	<modal
		:title="t('series.start.title', { name: series?.name })"
		:width="480"
		:confirm-text="t('series.start.action')">
		<p class="pt-4px pb-12px">{{ t(`series.start.${startsOn}`) }}</p>
		<n-checkbox v-model:checked="existing">{{ t(`series.start.existing.${startsOn}`) }}</n-checkbox>
		<p v-if="existing" class="mt-8px text-warning">{{ t('series.start.existingHint') }}</p>
	</modal>
</template>

<script lang="ts" setup>
import { useModal } from '@/hooks/modal/useModal'
import { setSeriesActive } from '@/api/modules/market/series'
import type { Series } from '../interface'

const { t } = useI18n()

const series = ref<Series>()

const existing = ref(false)

const startsOn = computed(() => series.value?.starts_on || 'joined')

const [Modal, modalApi] = useModal({
	onChangeState: isOpen => {
		if (!isOpen) return
		series.value = modalApi.getState<{ series: Series }>().series
		existing.value = false
	},
	onConfirm: async () => {
		if (!series.value) return
		await setSeriesActive({ id: series.value.id, active: true, existing: existing.value })
		modalApi.getState<{ refresh: () => unknown }>().refresh()
	},
})
</script>

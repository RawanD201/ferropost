<template>
	<n-tag size="small" :bordered="false" :type="type">{{ $t(`series.state.${state}`) }}</n-tag>
</template>

<script lang="ts" setup>
import type { Series } from '../interface'

const { series } = defineProps<{ series: Series }>()

const state = computed(() => {
	if (series.active) return 'active'
	return series.problem ? 'stopped' : 'paused'
})

const type = computed(() => ({ active: 'success', stopped: 'error', paused: 'default' })[state.value] as 'success')
</script>

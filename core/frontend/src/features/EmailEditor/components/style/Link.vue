<template>
	<div>
		<n-input
			v-model:value="value"
			:disabled="isUnsubscribe"
			:placeholder="isUnsubscribe ? '' : 'https://'">
		</n-input>
		<label class="switch">
			<n-switch v-model:value="target" size="small" checked-value="_blank" unchecked-value="_self">
			</n-switch>
			{{ $t('template.editor.fields.newTab') }}
		</label>
		<label class="switch">
			<n-switch v-model:value="isUnsubscribe" size="small"></n-switch>
			{{ $t('template.editor.fields.unsubscribe') }}
		</label>
	</div>
</template>

<script lang="ts" setup>
const UNSUBSCRIBE_URL = '{{ UnsubscribeURL . }}'

const value = defineModel<string>('value')

const target = defineModel<string>('target')

const isUnsubscribe = computed({
	get: () => value.value === UNSUBSCRIBE_URL,
	set: on => {
		value.value = on ? UNSUBSCRIBE_URL : ''
	},
})
</script>

<style lang="scss" scoped>
.switch {
	display: flex;
	align-items: center;
	gap: 8px;
	margin-top: 10px;
}
</style>

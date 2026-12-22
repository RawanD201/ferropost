<template>
	<n-form-item :show-label="false" :validation-status="error ? 'error' : undefined" :feedback="error" :show-feedback="!!error">
		<div class="flex gap-8px w-full">
			<n-input
				v-model:value="value"
				:placeholder="placeholder"
				:input-props="{ 'aria-label': label }"
				@keyup.enter="handleSave">
			</n-input>
			<n-button :type="canSave ? 'primary' : 'default'" :disabled="!canSave" @click="handleSave">
				{{ $t('common.actions.save') }}
			</n-button>
			<slot name="actions"></slot>
		</div>
	</n-form-item>
	<p v-if="hint && !error" class="hint">{{ hint }}</p>
</template>

<script lang="ts" setup>
const props = defineProps({
	label: {
		type: String,
		required: true,
	},
	placeholder: {
		type: String,
		default: '',
	},
	hint: {
		type: String,
		default: '',
	},
	/** Why the value cannot be saved */
	error: {
		type: String,
		default: '',
	},
	changed: {
		type: Boolean,
		default: false,
	},
})

const emit = defineEmits<{
	save: []
}>()

const value = defineModel<string>('value', { default: '' })

const canSave = computed(() => props.changed && !props.error)

const handleSave = () => {
	if (canSave.value) emit('save')
}
</script>

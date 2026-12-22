<template>
	<bt-modal
		v-model:show="show"
		:title="$t('mailbox.form.importTitle')"
		:width="480"
		:confirm-text="$t('common.actions.import')"
		@confirm="onConfirm">
		<div class="py-8px">
			<p class="mb-12px text-default leading-20px">{{ $t('mailbox.form.importHelp') }}</p>
			<bt-file-upload :is-upload="false" :accept="['csv']" @change="handleChangeFile">
			</bt-file-upload>
		</div>
	</bt-modal>
</template>

<script lang="ts" setup>
import { UploadFileInfo } from 'naive-ui'
import { Message } from '@/utils'
import { importMailbox } from '@/api/modules/mailbox'

const emit = defineEmits<{
	refresh: []
}>()

const { t } = useI18n()

const show = ref(false)

const form = reactive({
	file_data: '',
	file_type: '',
})

const handleChangeFile = (file: UploadFileInfo) => {
	const reader = new FileReader()
	reader.onload = e => {
		form.file_type = file.name.substring(file.name.lastIndexOf('.') + 1)
		form.file_data = e.target?.result as string
	}
	if (file.file) {
		reader.readAsText(file.file)
	}
}

const onConfirm = async () => {
	if (!form.file_data || !form.file_type) {
		Message.error(t('mailbox.validation.fileRequired'))
		return false
	}
	try {
		await importMailbox(toRaw(form))
	} finally {
		// An import with errors still adds the valid rows
		emit('refresh')
	}
}

const resetForm = () => {
	form.file_data = ''
	form.file_type = ''
}

const open = () => {
	resetForm()
	show.value = true
}

defineExpose({
	open,
})
</script>

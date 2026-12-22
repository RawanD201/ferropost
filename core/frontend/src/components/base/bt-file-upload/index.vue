<template>
	<n-upload
		:file-list="fileList"
		:accept="uploadAccept"
		:multiple="false"
		:default-upload="false"
		:show-file-list="false"
		@before-upload="onBeforeUpload"
		@change="onUploadChange">
		<template v-if="mode === 'dragger'">
			<n-upload-dragger>
				<div class="flex-center flex-col">
					<template v-if="fileList.length === 0">
						<upload-prompt :suffix="suffix"></upload-prompt>
					</template>
					<template v-else>
						<upload-success :file-name="fileName" />
					</template>
				</div>
			</n-upload-dragger>
		</template>
		<template v-else>
			<n-button :type="buttonType">
				<slot></slot>
			</n-button>
		</template>
	</n-upload>
</template>

<script lang="ts" setup>
import { UploadFileInfo } from 'naive-ui'
import { Message } from '@/utils'

import UploadPrompt from './UploadPrompt.vue'
import UploadSuccess from './UploadSuccess.vue'

const { t } = useI18n()

const { accept, maxSize } = defineProps({
	accept: {
		type: Array as PropType<string[]>,
		default: () => [],
	},
	maxSize: {
		type: Number,
		default: 5, // 5MB
	},
	mode: {
		type: String as PropType<'dragger' | 'button'>,
		default: 'dragger',
	},
	buttonType: {
		type: String as PropType<'default' | 'primary' | 'info' | 'success' | 'warning' | 'error'>,
		default: 'default',
	},
})

const emit = defineEmits<{
	change: [file: UploadFileInfo]
}>()

const fileList = ref<UploadFileInfo[]>([])

const fileName = computed(() => {
	return fileList.value[0]?.name || '--'
})

const uploadAccept = computed(() => {
	return accept.map(item => `.${item}`).join(',')
})

const suffix = computed(() => {
	return accept.map(item => item.toLocaleUpperCase().replace('.', '')).join(', ')
})

const onBeforeUpload = (data: { file: UploadFileInfo }) => {
	const { file } = data
	if ((file.file?.size ?? 0) > maxSize * 1024 * 1024) {
		Message.error(t('components.upload.error.fileSizeExceeded', { fileName: file.name, maxSize }))
		return false
	}

	return true
}

const onUploadChange = ({ file }: { file: UploadFileInfo }) => {
	// The list keeps earlier files; only the last one counts
	fileList.value = [file]

	emit('change', file)
}
</script>

<style lang="scss" scoped>
.n-upload-dragger {
	padding: 28px 16px;

	:deep(.drag-icon) {
		font-size: 24px;
		color: var(--color-text-3);
	}

	:deep(.drag-text) {
		margin-top: 10px;
		font-weight: 500;
	}

	:deep(.drag-suffix) {
		margin-top: 4px;
		font-size: 12px;
		color: var(--color-text-3);
	}
}
</style>

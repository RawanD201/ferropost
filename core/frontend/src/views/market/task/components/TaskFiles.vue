<template>
	<div class="w-full">
		<ul v-if="files.length" class="files">
			<li v-for="(file, index) in files" :key="file.id ?? `${file.filename}-${index}`">
				<i class="i-lucide-paperclip"></i>
				<span class="name">{{ file.filename }}</span>
				<span class="text-desc">{{ getByteUnit(file.size) }}</span>
				<n-button
					text
					:aria-label="$t('market.task.edit.removeFile', { name: file.filename })"
					@click="files = files.filter(f => f !== file)">
					<i class="i-lucide-x"></i>
				</n-button>
			</li>
		</ul>
		<n-button :disabled="files.length >= MAX_FILES" @click="inputRef?.click()">
			{{ $t('market.task.edit.addFiles') }}
		</n-button>
		<input ref="inputRef" type="file" multiple hidden @change="handleChoose" />
		<div class="text-desc mt-4px">
			{{ traffic || $t('market.task.edit.filesTip') }}
		</div>
	</div>
</template>

<script lang="ts" setup>
import { getByteUnit, Message } from '@/utils'
import { MAX_FILES, MAX_FILES_SIZE, addFiles, filesSize, readFile } from '../files'
import type { TaskFile } from '../interface'

const { recipients } = defineProps<{ recipients: number }>()

const files = defineModel<TaskFile[]>('value', { required: true })

const { t } = useI18n()

const inputRef = useTemplateRef<HTMLInputElement>('inputRef')

/** What the files add up to over all recipients */
const traffic = computed(() => {
	const size = filesSize(files.value)
	if (!size || !recipients) return ''
	return t('market.task.edit.filesTraffic', { size: getByteUnit(size * recipients) })
})

const handleChoose = async () => {
	const input = inputRef.value
	if (!input?.files) return
	const chosen = [...input.files]
	// The same file can be chosen again later
	input.value = ''
	// Before reading: a huge file would fill the browser's memory
	if (chosen.reduce((sum, file) => sum + file.size, 0) > MAX_FILES_SIZE) {
		Message.error(t('market.task.edit.validation.filesSize'))
		return
	}
	if (chosen.some(file => file.size === 0)) {
		Message.error(t('market.task.edit.validation.filesEmpty'))
		return
	}
	const next = addFiles(files.value, await Promise.all(chosen.map(readFile)))
	if (next === 'count' || next === 'size') {
		Message.error(
			t(`market.task.edit.validation.${next === 'count' ? 'filesCount' : 'filesSize'}`)
		)
		return
	}
	files.value = next
}
</script>

<style lang="scss" scoped>
.files {
	margin: 0 0 8px;
	padding: 0;
	list-style: none;

	li {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 4px 0;
	}
}

.name {
	min-width: 0;
	overflow: hidden;
	text-overflow: ellipsis;
	white-space: nowrap;
	color: var(--color-text-1);
}
</style>

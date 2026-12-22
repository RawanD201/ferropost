<template>
	<div>
		<div class="logo-title">{{ title }}</div>
		<div class="logo-help">{{ help }}</div>
		<button type="button" class="logo-area" :aria-label="title" @click="inputRef?.click()">
			<n-image v-if="src" :key="src" :src="src" object-fit="contain" preview-disabled>
				<template #error>
					<span class="logo-empty">
						<i class="i-lucide-image-off"></i>
						{{ $t('domain.edit.projectDetails.loadingFailed') }}
					</span>
				</template>
			</n-image>
			<span v-else class="logo-empty">
				<i class="i-lucide-upload"></i>
				{{ $t('domain.edit.projectDetails.upload') }}
			</span>
		</button>
		<input ref="inputRef" hidden type="file" accept="image/*" @change="onChange" />
	</div>
</template>

<script lang="ts" setup>
defineProps<{
	title: string
	help: string
	src: string
}>()

const emit = defineEmits<{
	select: [file: File]
}>()

const inputRef = useTemplateRef('inputRef')

const onChange = (event: Event) => {
	const input = event.target as HTMLInputElement
	const file = input.files?.[0]
	if (file) emit('select', file)
	// The same file can be chosen again
	input.value = ''
}
</script>

<style lang="scss" scoped>
.logo-title {
	font-weight: 500;
	color: var(--color-text-1);
}

.logo-help {
	margin: 2px 0 8px;
	font-size: 12px;
	color: var(--color-text-3);
}

.logo-area {
	display: flex;
	align-items: center;
	justify-content: center;
	width: 100%;
	height: 112px;
	padding: 12px;
	background: var(--color-bg-1);
	border: 1px dashed var(--color-border-2);
	border-radius: 8px;
	color: var(--color-text-2);
	font: inherit;
	cursor: pointer;

	&:hover {
		border-color: var(--color-primary-1);
		color: var(--color-primary-1);
	}

	:deep(img) {
		width: 100%;
		height: 86px;
	}
}

.logo-empty {
	display: flex;
	flex-direction: column;
	align-items: center;
	gap: 6px;

	i {
		font-size: 18px;
	}
}
</style>

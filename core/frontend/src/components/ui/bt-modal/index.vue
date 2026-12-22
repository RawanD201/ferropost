<template>
	<n-modal
		v-model:show="show"
		preset="dialog"
		:z-index="zIndex"
		:draggable="true"
		:auto-focus="false"
		:show-icon="false"
		:mask-closable="false"
		:internal-appear="true"
		:internal-dialog="true"
		:transform-origin="transformOrigin"
		:style="{ width: formatLength(width) }"
		@after-leave="onAfterLeave">
		<template #header>{{ title }}</template>
		<div :style="{ maxHeight: maxScrollHeight, overflow: 'auto' }">
			<slot></slot>
		</div>
		<template v-if="footer" #action>
			<div class="flex justify-between flex-1">
				<div>
					<slot name="footer-left"></slot>
				</div>
				<div class="flex gap-12px">
					<n-button @click="onCancel">
						{{ $t('common.actions.cancel') }}
					</n-button>
					<n-button :type="confirmType" :loading="confirming" @click="onConfirm">
						{{ confirmText || $t('common.actions.confirm') }}
					</n-button>
				</div>
			</div>
		</template>
	</n-modal>
</template>

<script lang="ts" setup>
import { useWindowSize } from '@vueuse/core'
import { formatLength } from 'naive-ui/es/_utils'
import type { ButtonProps } from 'naive-ui'

const props = defineProps({
	zIndex: Number,
	onAfterLeave: Function as PropType<() => void>,
	title: {
		type: String,
		default: '',
	},
	width: {
		type: [String, Number],
		default: 'auto',
	},
	minHeight: {
		type: [Number, String],
		default: 'auto',
	},
	footer: {
		type: Boolean,
		default: true,
	},
	transformOrigin: {
		type: String as PropType<'mouse' | 'center'>,
		default: 'center',
	},
	confirmText: {
		type: String,
		default: '',
	},
	confirmType: {
		type: String as PropType<ButtonProps['type']>,
		default: 'primary',
	},
	onCancel: {
		type: Function as PropType<() => unknown>,
		default: () => true,
	},
	onConfirm: {
		type: Function as PropType<() => void | boolean | Promise<unknown>>,
		default: () => true,
	},
})

const show = defineModel<boolean>('show')

// Window height
const { height } = useWindowSize()

// The content scrolls; title and buttons (about 160px) stay in view
const maxScrollHeight = computed(() => {
	if (height.value) return `${height.value - 160 - 32}px`
	return 'auto'
})

const closeModal = () => {
	show.value = false
}

const onCancel = () => {
	const result = props.onCancel()
	if (result === false) return
	closeModal()
}

const confirming = ref(false)

const onConfirm = async () => {
	if (confirming.value) return
	confirming.value = true
	try {
		const value = await props.onConfirm()
		if (value !== false) closeModal()
	} catch (error) {
		// Form checks and refused requests have shown their message; the dialog stays open
		if (error instanceof Error) console.error(error)
	} finally {
		confirming.value = false
	}
}

const onAfterLeave = () => {
	props.onAfterLeave?.()
}
</script>

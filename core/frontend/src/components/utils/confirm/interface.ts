import { VNodeChild } from 'vue'
import type { ButtonProps } from 'naive-ui'

export interface ConfirmOptions {
	title?: string
	width?: number | string
	content?: string | (() => VNodeChild)
	confirmText?: string
	confirmType?: ButtonProps['type']
	onCancel?: () => unknown
	onConfirm?: () => void | boolean | Promise<unknown>
}

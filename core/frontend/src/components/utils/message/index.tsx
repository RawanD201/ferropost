import { formatLength, render } from 'naive-ui/es/_utils'
import type { MessageType, RenderContent } from './interface'
import styles from './index.module.scss'

import BtCloseBtn from '../../base/bt-close-btn/index.vue'

const icons: Record<MessageType, string> = {
	success: 'i-lucide-circle-check text-success',
	error: 'i-lucide-circle-x text-error',
	warning: 'i-lucide-triangle-alert text-warning',
	info: 'i-lucide-info text-primary',
	loading: 'i-lucide-loader-circle text-primary animate-spin',
}

export default defineComponent({
	name: 'BtMessage',
	props: {
		type: {
			type: String as PropType<MessageType>,
			default: 'info',
		},
		content: {
			type: [String, Function] as PropType<RenderContent>,
			default: '',
		},
		duration: {
			type: Number,
			default: 2500,
		},
		close: {
			type: Boolean,
			default: false,
		},
		maxWidth: {
			type: [String, Number],
			default: 420,
		},
	},
	emits: ['close'],
	setup(props, { emit }) {
		let timer = 0

		onMounted(() => {
			if (props.duration > 0) {
				timer = window.setTimeout(() => emit('close'), props.duration)
			}
		})

		onBeforeUnmount(() => {
			window.clearTimeout(timer)
		})
	},
	render() {
		return (
			<div
				class={styles.message}
				style={{ maxWidth: formatLength(this.maxWidth) }}
				role={this.type === 'error' ? 'alert' : 'status'}>
				<span class={styles.icon}>
					<i class={icons[this.type]}></i>
				</span>
				<div class={styles.content}>{render(this.content)}</div>
				{this.close && <BtCloseBtn onClick={() => this.$emit('close')} />}
			</div>
		)
	},
})

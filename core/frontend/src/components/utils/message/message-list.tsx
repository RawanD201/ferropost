import { TransitionGroup } from 'vue'
import type { MessageItem } from './interface'
import styles from './index.module.scss'

import Message from './index'
import './animation.scss'

export default defineComponent({
	name: 'MessageList',
	props: {
		messages: {
			type: Array as PropType<MessageItem[]>,
			default: () => [],
		},
	},
	emits: ['close', 'afterClose'],
	render() {
		return (
			<>
				{this.messages.some(item => item.mask) && <div class={styles.mask}></div>}
				<div class={styles.list}>
					<TransitionGroup
						name="bt-message"
						onAfterLeave={() => {
							this.$emit('afterClose')
						}}>
						{this.messages.map(item => (
							<Message
								key={item.id}
								type={item.type}
								close={item.close}
								content={item.content}
								duration={item.duration}
								maxWidth={item.maxWidth}
								onClose={() => {
									this.$emit('close', item.id)
								}}
							/>
						))}
					</TransitionGroup>
				</div>
			</>
		)
	},
})

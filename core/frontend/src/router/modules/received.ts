import { RouteRecordRaw } from 'vue-router'
import { Layout } from '@/router/constant'

const route: RouteRecordRaw = {
	path: '/received',
	component: Layout,
	meta: {
		sort: 7,
		key: 'received',
		title: 'Received mail',
		titleKey: 'layout.menu.received',
	},
	children: [
		{
			path: '/received',
			name: 'ReceivedMail',
			component: () => import('@/views/received/index.vue'),
		},
	],
}

export default route

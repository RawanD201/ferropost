import { RouteRecordRaw } from 'vue-router'
import { Layout } from '@/router/constant'

const route: RouteRecordRaw = {
	path: '/market',
	redirect: '/market/task',
	name: 'MarketLayout',
	component: Layout,
	meta: {
		key: 'market',
		title: 'Email Marketing',
		titleKey: 'layout.menu.market',
	},
	children: [
		{
			path: '/market',
			redirect: '/market/task',
			name: 'Market',
			component: () => import('@/views/market/index.vue'),
			children: [
				{
					path: 'task',
					name: 'MarketTask',
					component: () => import('@/views/market/task/index.vue'),
				},
			],
		},
		{
			path: 'task/edit',
			name: 'MarketTaskEdit',
			meta: { title: 'Campaign', hidden: true, titleKey: 'market.task.title' },
			component: () => import('@/views/market/task/edit.vue'),
		},
		{
			path: 'task/analytics/:id',
			name: 'MarketTaskAnalytics',
			meta: { title: 'Analytics', hidden: true, titleKey: 'market.task.actions.analytics' },
			component: () => import('@/views/market/task/analytics.vue'),
		},
	],
}

export default route

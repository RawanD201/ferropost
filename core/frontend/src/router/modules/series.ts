import { RouteRecordRaw } from 'vue-router'
import { Layout } from '@/router/constant'

const route: RouteRecordRaw = {
	path: '/series',
	component: Layout,
	meta: {
		key: 'series',
		title: 'Email series',
		titleKey: 'layout.menu.series',
	},
	children: [
		{
			path: '/series',
			name: 'Series',
			component: () => import('@/views/series/index.vue'),
		},
		{
			path: 'edit',
			name: 'SeriesEdit',
			meta: { title: 'Email series', hidden: true, titleKey: 'layout.menu.series' },
			component: () => import('@/views/series/edit.vue'),
		},
		{
			path: ':id(\\d+)',
			name: 'SeriesResults',
			meta: { title: 'Email series', hidden: true, titleKey: 'layout.menu.series' },
			component: () => import('@/views/series/results.vue'),
		},
	],
}

export default route

import { describe, it, expect, vi } from 'vitest'
import { mount } from '@vue/test-utils'
import { NTabs, NTab } from 'naive-ui'
import { createRouter, createMemoryHistory } from 'vue-router'
import { createI18n } from 'vue-i18n'
import BtRouteTabs from './index.vue'

vi.mock('@/store', () => ({ useUserStore: () => ({ account: null }) }))

const page = { template: '<div />' }

describe('BtRouteTabs', () => {
	it('shows a label for every tab that is not hidden', async () => {
		const router = createRouter({
			history: createMemoryHistory(),
			routes: [
				{
					path: '/',
					component: { template: '<router-view />' },
					children: [
						{
							path: '/',
							component: BtRouteTabs,
							children: [
								{ path: 'one', name: 'One', meta: { title: 'First' }, component: page },
								{ path: 'two', name: 'Two', meta: { title: 'Second' }, component: page },
								{ path: 'x', name: 'X', meta: { title: 'Hidden', hidden: true }, component: page },
							],
						},
					],
				},
			],
		})
		await router.push('/one')
		const i18n = createI18n({ legacy: false, locale: 'en', missingWarn: false, fallbackWarn: false })
		const app = mount(
			{ template: '<router-view />' },
			{ global: { plugins: [router, i18n], components: { NTabs, NTab } } }
		)
		expect(app.findAll('.n-tabs-tab').map(tab => tab.text())).toEqual(['First', 'Second'])
	})
})

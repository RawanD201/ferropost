import { describe, it, expect } from 'vitest'
import { groupMenus, navGroups, navIcons } from './navigation'

describe('groupMenus', () => {
	it('keeps the order of the groups, not of the input', () => {
		const groups = groupMenus([{ key: 'settings' }, { key: 'contacts' }, { key: 'market' }])
		expect(groups.map(group => group.items.map(item => item.key))).toEqual([
			['market', 'contacts'],
			['settings'],
		])
	})

	it('puts an unknown page in the last group', () => {
		const groups = groupMenus([{ key: 'overview' }, { key: 'new-page' }])
		expect(groups[groups.length - 1].items).toEqual([{ key: 'new-page' }])
	})

	it('has an icon for every page', () => {
		for (const key of navGroups.flatMap(group => group.keys)) {
			expect(navIcons[key]).toBeTruthy()
		}
	})
})

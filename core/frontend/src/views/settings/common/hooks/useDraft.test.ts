import { describe, it, expect } from 'vitest'
import { nextTick, ref } from 'vue'
import { useDraft } from './useDraft'

describe('useDraft', () => {
	it('starts with the saved value and has nothing to save', () => {
		const { draft, changed } = useDraft(() => 'admin')
		expect(draft.value).toBe('admin')
		expect(changed.value).toBe(false)
	})

	it('ignores empty values and spaces around the saved one', () => {
		const { draft, changed } = useDraft(() => 'admin')
		draft.value = '  '
		expect(changed.value).toBe(false)
		draft.value = ' admin '
		expect(changed.value).toBe(false)
		draft.value = 'other'
		expect(changed.value).toBe(true)
	})

	it('follows the saved value', async () => {
		const saved = ref('admin')
		const { draft, changed } = useDraft(() => saved.value)
		draft.value = 'other'
		saved.value = 'other'
		await nextTick()
		expect(draft.value).toBe('other')
		expect(changed.value).toBe(false)
	})
})

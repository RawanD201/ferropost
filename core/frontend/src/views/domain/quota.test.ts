import { describe, it, expect } from 'vitest'
import { fromBytes, toBytes } from './quota'

describe('quota', () => {
	it('shows bytes in the largest unit that fits', () => {
		expect(fromBytes(5 * 1024 ** 3)).toEqual({ amount: 5, unit: 'GB' })
		expect(fromBytes(1.5 * 1024 ** 4)).toEqual({ amount: 1.5, unit: 'TB' })
		expect(fromBytes(512 * 1024 ** 2)).toEqual({ amount: 512, unit: 'MB' })
		expect(fromBytes(0)).toEqual({ amount: 0, unit: 'MB' })
	})

	it('turns every unit back into bytes', () => {
		expect(toBytes(1, 'TB')).toBe(1024 ** 4)
		expect(toBytes(2.5, 'GB')).toBe(2.5 * 1024 ** 3)
		expect(toBytes(1, 'MB')).toBe(1024 ** 2)
	})
})

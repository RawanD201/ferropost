import { describe, it, expect } from 'vitest'
import { countMissingRecords, isRecordValid, neededRecords } from './dns'

const record = (valid: boolean) => ({ type: 'TXT', host: '@', value: 'x', valid })

describe('dns', () => {
	it('accepts DKIM with either key size', () => {
		expect(isRecordValid({ dkim: record(false), dkim_short: record(true) }, 'dkim')).toBe(true)
		expect(isRecordValid({ dkim: record(false), dkim_short: record(false) }, 'dkim')).toBe(false)
	})

	it('counts DKIM once and absent records as missing', () => {
		expect(countMissingRecords({})).toBe(6)
		expect(countMissingRecords({ a: record(true), dkim: record(true) })).toBe(4)
	})

	it('asks for no MX record when the domain only sends', () => {
		expect(neededRecords({}, false)).not.toContain('mx')
		expect(countMissingRecords({}, false)).toBe(5)
	})
})

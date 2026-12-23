import { describe, expect, it } from 'vitest'
import { maxWait, moveStep, newStep, splitWait, stepProblem, toForm, toParams } from './steps'
import type { SeriesStep } from './interface'

const step = (patch: Partial<SeriesStep>): SeriesStep => ({
	id: 1,
	wait_minutes: 0,
	only_if: 'everyone',
	about_step: 0,
	about_tag: 0,
	task_id: 1,
	template_id: 5,
	template_name: '',
	subject: 'Hi',
	sent: 0,
	bounced: 0,
	opened: 0,
	clicked: 0,
	waiting: 0,
	...patch,
})

describe('steps of a series', () => {
	it('shows a wait in the largest unit that fits', () => {
		expect(splitWait(0)).toEqual({ amount: 0, unit: 'days' })
		expect(splitWait(4320)).toEqual({ amount: 3, unit: 'days' })
		expect(splitWait(180)).toEqual({ amount: 3, unit: 'hours' })
		expect(splitWait(90)).toEqual({ amount: 90, unit: 'minutes' })
		expect(maxWait('days')).toBe(366)
	})

	it('comes back from the form unchanged', () => {
		const steps = toForm([
			step({ id: 1 }),
			step({ id: 2, wait_minutes: 120, only_if: 'not_opened', about_step: 1 }),
			step({ id: 3, only_if: 'tagged', about_tag: 9 }),
		])
		expect(steps.map(item => stepProblem(steps, item))).toEqual([null, null, null])
		const params = toParams(steps)
		expect(params.map(item => item.id)).toEqual([1, 2, 3])
		expect(params[1]).toMatchObject({ wait_minutes: 120, only_if: 'not_opened', about_step: 1 })
		expect(params[2]).toMatchObject({ about_step: 0, about_tag: 9 })
	})

	it('follows a mail that is moved, and notices when it comes too late', () => {
		const steps = toForm([step({ id: 1 }), step({ id: 2 }), step({ id: 3, only_if: 'opened', about_step: 1 })])
		const swapped = moveStep(steps, 0, 1)
		expect(toParams(swapped).map(item => item.id)).toEqual([2, 1, 3])
		expect(toParams(swapped)[2].about_step).toBe(2)
		const late = moveStep(swapped, 1, 1)
		expect(stepProblem(late, late[1])).toBe('about')
	})

	it('says what a new mail still needs', () => {
		const form = newStep()
		expect(stepProblem([form], form)).toBe('subject')
		form.subject = 'Hi'
		expect(stepProblem([form], form)).toBe('template')
	})
})

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { fromTask, mailParams, newTask, taskParams } from './taskForm'
import type { Task } from './interface'

const now = new Date(2040, 0, 1).getTime()

beforeEach(() => vi.useFakeTimers({ now }))
afterEach(() => vi.useRealTimers())

const task = (values: Partial<Task>) =>
	({ start_time: 0, tag_ids: [], attachments: [], more_senders: [], ...values }) as Task

describe('a campaign in the form', () => {
	it('keeps a time to come, but not in a copy', () => {
		const planned = task({ start_time: now / 1000 + 60 })
		expect(fromTask(planned, false)).toMatchObject({ later: true, start_time: now + 60_000 })
		expect(fromTask(planned, true)).toMatchObject({ later: false, start_time: null })
	})

	it('that is due is sent at once', () => {
		const due = task({ start_time: now / 1000 - 60 })
		expect(fromTask(due, false)).toMatchObject({ later: false, start_time: null })
	})
})

describe('what the server gets', () => {
	it('is sent now unless a time is set', () => {
		expect(taskParams(newTask()).start_time).toBe(now / 1000)
		const form = { ...newTask(), later: true, start_time: now + 5000 }
		expect(taskParams(form).start_time).toBe(now / 1000 + 5)
		// The time stays in the field when "Now" is chosen after all
		expect(taskParams({ ...form, later: false }).start_time).toBe(now / 1000)
	})

	it('names no sender twice', () => {
		const form = { ...newTask(), addresser: 'a@x.test', more_senders: ['a@x.test', 'b@x.test'] }
		expect(taskParams(form).more_senders).toEqual(['b@x.test'])
	})

	it('has 0 for a number that was cleared', () => {
		const form = { ...newTask(), threads: null, emails_per_hour: null }
		expect(taskParams(form)).toMatchObject({ threads: 0, emails_per_hour: 0 })
	})

	it('has only what a test mail needs', () => {
		expect(mailParams({ ...newTask(), subject: 'Sale', reply_to: ' me@x.test ' })).toEqual({
			addresser: '',
			subject: 'Sale',
			template_id: 0,
			reply_to: 'me@x.test',
			attachments: [],
		})
	})
})

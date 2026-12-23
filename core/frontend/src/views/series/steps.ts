import type { OnlyIf, SeriesStep, StepParams } from './interface'

export type WaitUnit = 'minutes' | 'hours' | 'days'

const minutesOf: Record<WaitUnit, number> = { minutes: 1, hours: 60, days: 24 * 60 }

/** The longest wait the server takes */
export const maxWait = (unit: WaitUnit) => Math.floor((366 * 24 * 60) / minutesOf[unit])

/** A wait in the largest unit that fits; none is 0 days */
export const splitWait = (minutes: number): { amount: number; unit: WaitUnit } => {
	const unit = (['days', 'hours'] as const).find(name => minutes % minutesOf[name] === 0) || 'minutes'
	return { amount: minutes / minutesOf[unit], unit }
}

/** A mail of a series in the form */
export interface StepForm {
	/** Names the step while it has no ID yet, and wherever it is moved */
	key: number
	id: number
	amount: number | null
	unit: WaitUnit
	only_if: OnlyIf
	/** Key of the step whose mail `only_if` is about */
	about: number | null
	tag: number | null
	template_id: number | null
	subject: string
}

let lastKey = 0

export const newStep = (): StepForm => ({
	key: ++lastKey,
	id: 0,
	amount: 0,
	unit: 'days',
	only_if: 'everyone',
	about: null,
	tag: null,
	template_id: null,
	subject: '',
})

export const toForm = (steps: SeriesStep[]): StepForm[] => {
	const forms = steps.map(step => ({
		...newStep(),
		...splitWait(step.wait_minutes),
		id: step.id,
		only_if: step.only_if,
		tag: step.about_tag || null,
		template_id: step.template_id,
		subject: step.subject,
	}))
	return forms.map((form, index) => ({
		...form,
		about: forms[steps[index].about_step - 1]?.key ?? null,
	}))
}

export const asksMail = (only: OnlyIf) => /opened|clicked/.test(only)

export const asksTag = (only: OnlyIf) => /tagged/.test(only)

/** Steps whose mail a step can ask about: those before it */
export const earlier = (steps: StepForm[], step: StepForm) => steps.slice(0, steps.indexOf(step))

export type StepProblem = 'subject' | 'template' | 'about' | 'tag'

export const stepProblem = (steps: StepForm[], step: StepForm): StepProblem | null => {
	if (!step.subject.trim()) return 'subject'
	if (!step.template_id) return 'template'
	// Also after moving one of the two, or removing the earlier
	if (asksMail(step.only_if) && !earlier(steps, step).some(item => item.key === step.about)) {
		return 'about'
	}
	if (asksTag(step.only_if) && !step.tag) return 'tag'
	return null
}

export const toParams = (steps: StepForm[]): StepParams[] =>
	steps.map(step => ({
		id: step.id,
		wait_minutes: Math.round((step.amount || 0) * minutesOf[step.unit]),
		only_if: step.only_if,
		about_step: asksMail(step.only_if) ? steps.findIndex(item => item.key === step.about) + 1 : 0,
		about_tag: asksTag(step.only_if) ? step.tag || 0 : 0,
		template_id: step.template_id || 0,
		subject: step.subject.trim(),
	}))

/** The list with one step moved up (-1) or down (1) */
export const moveStep = (steps: StepForm[], index: number, by: number) => {
	const moved = [...steps]
	const [step] = moved.splice(index, 1)
	moved.splice(index + by, 0, step)
	return moved
}

import type { FormItemRule, FormRules } from 'naive-ui'
import { isObject } from '@/utils'
import { useLatestRequest } from '@/hooks/useLatestRequest'
import { getContactTagCount } from '@/api/modules/contacts/group'
import { addTask, getTaskDetails, updateTask } from '@/api/modules/market/task'
import type { Task } from './interface'
import { fromTask, newTask, taskParams, type TaskForm } from './taskForm'

/** What has to be filled in, and how */
const useRules = (form: Ref<TaskForm>): FormRules => {
	const { t } = useI18n()

	const must = (
		isRight: (form: TaskForm) => unknown,
		message: string,
		trigger?: FormItemRule['trigger']
	): FormItemRule => ({
		trigger,
		validator: () => (isRight(form.value) ? true : new Error(message)),
	})

	const typed = ['blur', 'input']
	const problem = 'market.task.edit.validation'
	return {
		full_name: must(form => form.full_name, t(`${problem}.displayNameRequired`), typed),
		reply_to: must(
			({ reply_to }) => !reply_to || /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(reply_to.trim()),
			t(`${problem}.replyToInvalid`),
			'blur'
		),
		subject: must(form => form.subject, t(`${problem}.subjectRequired`), typed),
		group_id: must(form => form.group_id, t(`${problem}.recipientsRequired`), 'change'),
		template_id: must(form => form.template_id !== null, t(`${problem}.templateRequired`), 'change'),
		start_time: must(
			form => !form.later || form.start_time !== null,
			t(`${problem}.sendTimeRequired`)
		),
	}
}

/** How many contacts the chosen group and tags have */
const useRecipients = (form: Ref<TaskForm>) => {
	const recipients = ref(0)
	const startRequest = useLatestRequest()

	watch(
		() => [form.value.group_id, form.value.tag_ids, form.value.tag_logic],
		async () => {
			const { group_id, tag_ids, tag_logic } = form.value
			const isLatest = startRequest()
			if (!group_id) {
				recipients.value = 0
				return
			}
			const res = await getContactTagCount({ group_id, tag_ids, tag_logic })
			if (isLatest() && isObject<{ total: number }>(res)) {
				recipients.value = res.total
			}
		}
	)
	return recipients
}

/**
 * @description The campaign the page's address names: a planned one to change
 * (`type=edit`), one to copy, or a new one.
 */
export const useTaskForm = () => {
	const { task_id, type } = useRoute().query

	const id = Number(task_id) || 0

	const isEdit = type === 'edit'

	const form = ref(newTask())

	const load = async () => {
		if (!id) return
		const res = await getTaskDetails({ id })
		if (isObject<Task>(res)) {
			form.value = fromTask(res, !isEdit)
		}
	}

	const save = async () => {
		if (isEdit) {
			await updateTask({ task_id: id, ...taskParams(form.value) })
		} else {
			await addTask(taskParams(form.value))
		}
	}

	load()

	return { form, isEdit, rules: useRules(form), recipients: useRecipients(form), save }
}

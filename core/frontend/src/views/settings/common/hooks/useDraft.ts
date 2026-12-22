/**
 * An input that starts with the saved value and follows it after a save.
 * `changed` tells whether there is something new to save.
 */
export const useDraft = (saved: () => string) => {
	const draft = ref(saved())

	watch(saved, value => {
		draft.value = value
	})

	const changed = computed(() => {
		const value = draft.value.trim()
		return value !== '' && value !== saved()
	})

	return { draft, changed }
}

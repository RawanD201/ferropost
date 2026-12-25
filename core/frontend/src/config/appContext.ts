import type { AppContext } from 'vue'

let context: AppContext | null = null

/** Dialogs opened from code stand outside the page, but use its texts and stores */
export const setAppContext = (value: AppContext) => {
	context = value
}

export const getAppContext = () => context

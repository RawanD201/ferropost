import { createSharedComposable, useMediaQuery } from '@vueuse/core'

/** The width up to which the console shows its phone layout; the same number is in `styles/phone.scss` */
export const PHONE_WIDTH = 760

/** Whether the window is as narrow as a phone */
export const useIsPhone = createSharedComposable(() =>
	useMediaQuery(`(max-width: ${PHONE_WIDTH}px)`)
)

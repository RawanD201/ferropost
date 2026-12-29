/// <reference types="@rsbuild/core/types" />

declare module '*.vue' {
	import type { DefineComponent } from 'vue'
	const component: DefineComponent<object, object, unknown>
	export default component
}

import { SlateDescendant } from '@wangeditor/editor'

declare module '@wangeditor/editor' {
	interface SlateText {
		text: string
	}

	interface SlateElement {
		type: string
		children: SlateDescendant[]
	}
}

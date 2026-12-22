import 'vue'

// Vue passes these on to a component's root element; TSX must accept them too.
declare module 'vue' {
	interface AllowedComponentProps {
		title?: string
	}
}

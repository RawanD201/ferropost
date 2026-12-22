import { useEmailEditorStore } from '../store'

export interface EditorContext {
	store: ReturnType<typeof useEmailEditorStore>
}

const contextKey = Symbol('EmailEditorContext')

export function createContext(instance: EditorContext) {
	provide(contextKey, instance)
}

export function useContext(): EditorContext {
	return inject(contextKey) as EditorContext
}

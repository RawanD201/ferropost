<template>
	<dnd-provider :backend="HTML5Backend">
		<slot></slot>
	</dnd-provider>
</template>

<script lang="ts" setup>
import { DndProvider } from 'vue3-dnd'
import { HTML5Backend } from 'react-dnd-html5-backend'
import { useEmailEditorStore } from '../store'
import { createContext } from '../hooks/useContext'

const store = useEmailEditorStore()

createContext({
	store,
})
</script>

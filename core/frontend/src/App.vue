<template>
	<bt-config-provider>
		<router-view></router-view>
	</bt-config-provider>
</template>

<script lang="ts" setup>
import { useThemeStore } from './store'
import { useSession } from './hooks/useSession'

const themeStore = useThemeStore()

useSession()

watch(
	() => themeStore.theme,
	() => {
		themeStore.changeTheme()
	},
	{
		immediate: true,
	}
)
</script>

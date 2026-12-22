<template>
	<n-config-provider
		abstract
		inline-theme-disabled
		:theme="themeRef"
		:locale="locale"
		:date-locale="dateLocale"
		:theme-overrides="themeOverrides">
		<slot></slot>
	</n-config-provider>
</template>

<script lang="ts" setup>
import { storeToRefs } from 'pinia'
import { enUS, zhCN, jaJP, dateEnUS, dateZhCN, dateJaJP, darkTheme } from 'naive-ui'
import { useGlobalStore, useThemeStore } from '@/store'

const globalStore = useGlobalStore()
const { lang } = storeToRefs(globalStore)

const themeStore = useThemeStore()
const { theme, themeOverrides } = storeToRefs(themeStore)

const langMap = {
	zh: {
		locale: zhCN,
		dateLocale: dateZhCN,
	},
	en: {
		locale: enUS,
		dateLocale: dateEnUS,
	},
	ja: {
		locale: jaJP,
		dateLocale: dateJaJP,
	},
}

const themeRef = computed(() => {
	if (theme.value === 'dark') {
		return darkTheme
	}
	return null
})

// This component holds the whole console: an unknown language must not stop it
const messages = computed(() => langMap[lang.value as keyof typeof langMap] ?? langMap.en)

const locale = computed(() => messages.value.locale)

const dateLocale = computed(() => messages.value.dateLocale)
</script>

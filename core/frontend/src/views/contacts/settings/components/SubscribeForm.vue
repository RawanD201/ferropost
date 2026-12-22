<template>
	<setting-section
		:title="$t('contacts.settings.subscribeForm.separateSubscriptionPage.title')"
		:text="$t('contacts.settings.subscribeForm.separateSubscriptionPage.description')">
		<form-code :value="subscriptionUrl"></form-code>
	</setting-section>
	<setting-section
		:title="$t('contacts.settings.subscribeForm.embeddableForm.title')"
		:text="$t('contacts.settings.subscribeForm.embeddableForm.description')">
		<form-code :value="embedCode"></form-code>
	</setting-section>
</template>

<script lang="ts" setup>
import { useContext } from '../hooks/useContext'
import SettingSection from '../../components/SettingSection.vue'
import FormCode from './Code.vue'

const { groupInfo } = useContext()

const subscriptionUrl = computed(() => groupInfo.value?.subscribe_link || '')

// HTML to paste into another website
const embedCode = computed(() => groupInfo.value?.subscribe_form || '')
</script>
